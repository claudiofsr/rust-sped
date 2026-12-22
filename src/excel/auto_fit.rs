//! # Ajuste automático de largura de colunas (`auto_fit`)
//!
//! Módulo independente de domínio: mede a largura real de exibição no Excel via
//! métricas do `rust_xlsxwriter` (`cell_autofit_width`) utilizando serialização
//! Serde sem alocações no heap e redução paralela com Rayon.

use std::sync::LazyLock;

use rayon::prelude::*;
use rust_xlsxwriter::{Worksheet, XlsxError, cell_autofit_width};
use serde::ser::{self, SerializeSeq, SerializeStruct, Serializer};
use serde::{Deserialize, Serialize};

pub const WIDTH_MIN: f64 = 10.0;
pub const WIDTH_MAX: f64 = 180.0;
pub const FONTE_PADRAO: f64 = 11.0;
pub const PIXELS_DO_DIGITO_PADRAO: f64 = 6.8;
pub const MARGEM: f64 = 3.0;
pub const LARGURA_DATE: f64 = 10.0;
pub const COLUNAS_MAX_EXCEL: usize = 16_384;
const LINHAS_DO_CABECALHO: f64 = 4.0;

/// Formato visual da coluna, para fins de largura de exibição e bloqueio de transbordamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColumnFormat {
    Text,
    Number { casas: u32, milhar: bool },
    Date,
}

impl ColumnFormat {
    /// Deriva a geometria de uma máscara numérica do Excel.
    /// `"#,##0.00"` -> 2 casas com milhar; `"0.0000"` -> 4 casas sem milhar.
    pub fn from_num_format(num_format: &str) -> Option<Self> {
        let (inteira, decimais) = num_format.split_once('.')?;
        let casas = decimais.chars().filter(|c| matches!(c, '0' | '#')).count() as u32;
        (casas > 0).then_some(Self::Number {
            casas,
            milhar: inteira.contains(','),
        })
    }

    pub const fn geometria(self) -> Option<(u32, bool)> {
        match self {
            Self::Number { casas, milhar } => Some((casas, milhar)),
            _ => None,
        }
    }
}

#[inline]
pub fn validar_num_colunas(num_cols: usize) -> Result<u16, XlsxError> {
    if num_cols > COLUNAS_MAX_EXCEL {
        return Err(XlsxError::ParameterError(format!(
            "auto_fit: {num_cols} colunas excedem o limite de {COLUNAS_MAX_EXCEL} do Excel."
        )));
    }
    Ok(num_cols as u16)
}

/// Ajusta todas as colunas ao conteúdo que será exibido no Excel.
/// Deve anteceder a gravação das linhas (exigência do modo `ConstantMemory`).
pub fn auto_fit<T>(
    worksheet: &mut Worksheet,
    lines: &[T],
    headers: &[&str],
    formats: &[ColumnFormat],
    font_data: f64,
    font_header: f64,
) -> Result<(), XlsxError>
where
    T: Serialize + Sync,
{
    let larguras = medir_larguras(lines, headers, formats, font_data, font_header)?;

    for (indice, largura) in larguras.into_iter().enumerate() {
        worksheet.set_column_width(indice as u16, largura)?;
    }
    Ok(())
}

/// Mede todas as linhas em paralelo e combina os máximos de cada coluna.
pub fn medir_larguras<T>(
    lines: &[T],
    headers: &[&str],
    formats: &[ColumnFormat],
    font_data: f64,
    font_header: f64,
) -> Result<Vec<f64>, XlsxError>
where
    T: Serialize + Sync,
{
    let num_cols = usize::from(validar_num_colunas(headers.len())?);
    if formats.len() != num_cols {
        return Err(XlsxError::ParameterError(
            "auto_fit: cada cabeçalho deve ter exatamente um formato, na mesma ordem.".into(),
        ));
    }

    let teto_dados = teto_largura_dados(font_data);
    let maximos = lines
        .par_iter()
        .enumerate()
        .try_fold(
            || vec![0.0_f64; num_cols],
            |mut maximos, (indice, line)| -> Result<Vec<f64>, usize> {
                line.serialize(LarguraLinha {
                    headers,
                    formats,
                    maximos: &mut maximos,
                    teto_dados,
                    col: 0,
                })
                .map_err(|_| indice + 1)?;
                Ok(maximos)
            },
        )
        .try_reduce(
            || vec![0.0_f64; num_cols],
            |mut total, parcial| -> Result<Vec<f64>, usize> {
                for (atual, valor) in total.iter_mut().zip(parcial) {
                    *atual = atual.max(valor);
                }
                Ok(total)
            },
        )
        .map_err(|linha| {
            XlsxError::ParameterError(format!(
                "auto_fit: falha ao medir a linha de dados {linha}; a estrutura Serde não corresponde aos cabeçalhos ou contém um tipo não suportado."
            ))
        })?;

    Ok(headers
        .iter()
        .zip(maximos)
        .map(|(nome, dados)| largura_da_coluna(dados, nome, font_data, font_header))
        .collect())
}

#[inline]
fn escala_da_fonte(tamanho: f64) -> f64 {
    (PIXELS_DO_DIGITO_PADRAO * tamanho / FONTE_PADRAO).round() / PIXELS_DO_DIGITO_PADRAO
}

#[inline]
fn teto_largura_dados(font_data: f64) -> f64 {
    (WIDTH_MAX - MARGEM) / escala_da_fonte(font_data) + 1.0
}

static PIXELS_POR_DIGITO_CALIBRI_11: LazyLock<f64> = LazyLock::new(|| {
    f64::from(cell_autofit_width("0").saturating_sub(cell_autofit_width(""))).max(1.0)
});

static LARGURAS_ASCII: LazyLock<[f64; 128]> = LazyLock::new(|| {
    let padding = cell_autofit_width("");
    std::array::from_fn(|indice| {
        let caractere = char::from(indice as u8);
        f64::from(cell_autofit_width(&caractere.to_string()).saturating_sub(padding))
            / *PIXELS_POR_DIGITO_CALIBRI_11
    })
});

static LARGURA_UNICODE: LazyLock<f64> = LazyLock::new(|| {
    f64::from(cell_autofit_width("é").saturating_sub(cell_autofit_width("")))
        / *PIXELS_POR_DIGITO_CALIBRI_11
});

#[inline]
fn largura_caractere(c: char) -> f64 {
    if c.is_ascii() {
        LARGURAS_ASCII[c as usize]
    } else {
        *LARGURA_UNICODE
    }
}

fn largura_texto(texto: &str) -> f64 {
    texto
        .lines()
        .map(|linha| linha.chars().map(largura_caractere).sum::<f64>())
        .fold(0.0, f64::max)
}

#[inline]
fn digitos_inteiros(valor: f64) -> usize {
    let inteiro = valor.abs().trunc();
    if !inteiro.is_finite() || inteiro < 1.0 {
        return 1;
    }

    let mut digitos = inteiro.log10().floor() as usize + 1;
    if inteiro < 10_f64.powi((digitos - 1) as i32) {
        digitos -= 1;
    } else if digitos < 309 && inteiro >= 10_f64.powi(digitos as i32) {
        digitos += 1;
    }
    digitos
}

fn largura_numero(valor: f64, fmt: ColumnFormat) -> f64 {
    if !valor.is_finite() {
        return largura_texto(&valor.to_string());
    }
    let Some((casas, milhar)) = fmt.geometria() else {
        return largura_texto(&valor.to_string());
    };
    let meio_ulp = 0.5 / 10_f64.powi(casas as i32);
    let digitos = digitos_inteiros(valor.abs() + meio_ulp);
    let w_digito = largura_caractere('0');
    let w_virgula = largura_caractere(',');
    let w_milhar = if milhar {
        ((digitos - 1) / 3) as f64 * largura_caractere('.')
    } else {
        0.0
    };
    let sinal = if valor < 0.0 {
        largura_caractere('-')
    } else {
        0.0
    };

    sinal + digitos as f64 * w_digito + w_milhar + w_virgula + casas as f64 * w_digito
}

fn largura_inteiro(valor: i128, fmt: ColumnFormat) -> f64 {
    if fmt.geometria().is_some() {
        return largura_numero(valor as f64, fmt);
    }
    let inteiro = valor.unsigned_abs();
    let digitos = if inteiro == 0 {
        1
    } else {
        inteiro.ilog10() as usize + 1
    };
    let sinal = if valor < 0 {
        largura_caractere('-')
    } else {
        0.0
    };
    sinal + digitos as f64 * largura_caractere('0')
}

fn largura_da_coluna(dados: f64, nome: &str, font_data: f64, font_header: f64) -> f64 {
    let palavra_mais_larga = nome
        .split_whitespace()
        .map(largura_texto)
        .fold(0.0, f64::max);
    let maior_linha = largura_texto(nome) / LINHAS_DO_CABECALHO;
    let cabecalho = palavra_mais_larga.max(maior_linha) * escala_da_fonte(font_header);

    ((dados * escala_da_fonte(font_data)).max(cabecalho) + MARGEM)
        .ceil()
        .clamp(WIDTH_MIN, WIDTH_MAX)
}

#[derive(Debug)]
struct ErroMedicao;

impl std::fmt::Display for ErroMedicao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("erro ao medir largura de célula")
    }
}

impl std::error::Error for ErroMedicao {}

impl ser::Error for ErroMedicao {
    fn custom<T: std::fmt::Display>(_msg: T) -> Self {
        Self
    }
}

struct LarguraLinha<'a, 'header> {
    headers: &'a [&'header str],
    formats: &'a [ColumnFormat],
    maximos: &'a mut [f64],
    teto_dados: f64,
    col: usize,
}

impl SerializeStruct for LarguraLinha<'_, '_> {
    type Ok = ();
    type Error = ErroMedicao;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), ErroMedicao> {
        let Some(nome_esperado) = self.headers.get(self.col).copied() else {
            return Err(ErroMedicao);
        };
        let Some(&formato) = self.formats.get(self.col) else {
            return Err(ErroMedicao);
        };
        let Some(maximo) = self.maximos.get_mut(self.col) else {
            return Err(ErroMedicao);
        };

        if nome_esperado != key {
            return Err(ErroMedicao);
        }

        if *maximo < self.teto_dados {
            let largura = value.serialize(LarguraCampo(formato))?;
            if !largura.is_finite() || largura < 0.0 {
                return Err(ErroMedicao);
            }
            *maximo = (*maximo).max(largura);
        }

        self.col += 1;
        Ok(())
    }

    fn end(self) -> Result<(), ErroMedicao> {
        if self.col == self.headers.len()
            && self.col == self.formats.len()
            && self.col == self.maximos.len()
        {
            Ok(())
        } else {
            Err(ErroMedicao)
        }
    }
}

impl Serializer for LarguraLinha<'_, '_> {
    type Ok = ();
    type Error = ErroMedicao;
    type SerializeSeq = ser::Impossible<(), ErroMedicao>;
    type SerializeTuple = ser::Impossible<(), ErroMedicao>;
    type SerializeTupleStruct = ser::Impossible<(), ErroMedicao>;
    type SerializeTupleVariant = ser::Impossible<(), ErroMedicao>;
    type SerializeMap = ser::Impossible<(), ErroMedicao>;
    type SerializeStruct = Self;
    type SerializeStructVariant = ser::Impossible<(), ErroMedicao>;

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Ok(self)
    }

    fn serialize_some<T: ?Sized + Serialize>(self, _: &T) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_bool(self, _: bool) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_i8(self, _: i8) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_i16(self, _: i16) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_i32(self, _: i32) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_i64(self, _: i64) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_u8(self, _: u8) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_u16(self, _: u16) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_u32(self, _: u32) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_u64(self, _: u64) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_f32(self, _: f32) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_f64(self, _: f64) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_char(self, _: char) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_str(self, _: &str) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_none(self) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_unit(self) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, ErroMedicao> {
        Err(ErroMedicao)
    }
}

struct LarguraCampo(ColumnFormat);

struct LarguraSeq {
    largura: f64,
    primeiro: bool,
    formato: ColumnFormat,
}

impl SerializeSeq for LarguraSeq {
    type Ok = f64;
    type Error = ErroMedicao;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), ErroMedicao> {
        let item = value.serialize(LarguraCampo(self.formato))?;
        if !self.primeiro {
            self.largura += largura_texto(", ");
        }
        self.largura += item;
        self.primeiro = false;
        Ok(())
    }

    fn end(self) -> Result<f64, ErroMedicao> {
        Ok(self.largura)
    }
}

struct LarguraStruct(f64);

impl SerializeStruct for LarguraStruct {
    type Ok = f64;
    type Error = ErroMedicao;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        _: &'static str,
        _: &T,
    ) -> Result<(), ErroMedicao> {
        Ok(())
    }
    fn end(self) -> Result<f64, ErroMedicao> {
        Ok(self.0)
    }
}

impl Serializer for LarguraCampo {
    type Ok = f64;
    type Error = ErroMedicao;
    type SerializeSeq = LarguraSeq;
    type SerializeTuple = ser::Impossible<f64, ErroMedicao>;
    type SerializeTupleStruct = ser::Impossible<f64, ErroMedicao>;
    type SerializeTupleVariant = ser::Impossible<f64, ErroMedicao>;
    type SerializeMap = ser::Impossible<f64, ErroMedicao>;
    type SerializeStruct = LarguraStruct;
    type SerializeStructVariant = ser::Impossible<f64, ErroMedicao>;

    fn serialize_bool(self, v: bool) -> Result<f64, ErroMedicao> {
        Ok(largura_texto(if v { "TRUE" } else { "FALSE" }))
    }
    fn serialize_i8(self, v: i8) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_i16(self, v: i16) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_i32(self, v: i32) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_i64(self, v: i64) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_u8(self, v: u8) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_u16(self, v: u16) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_u32(self, v: u32) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_u64(self, v: u64) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_f32(self, v: f32) -> Result<f64, ErroMedicao> {
        self.serialize_f64(f64::from(v))
    }
    fn serialize_f64(self, v: f64) -> Result<f64, ErroMedicao> {
        if self.0 == ColumnFormat::Date {
            return Ok(LARGURA_DATE);
        }
        Ok(largura_numero(v, self.0))
    }
    fn serialize_char(self, v: char) -> Result<f64, ErroMedicao> {
        Ok(largura_caractere(v))
    }
    fn serialize_str(self, v: &str) -> Result<f64, ErroMedicao> {
        if self.0 == ColumnFormat::Date {
            return Ok(LARGURA_DATE);
        }
        Ok(largura_texto(v))
    }
    fn serialize_bytes(self, _v: &[u8]) -> Result<f64, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_none(self) -> Result<f64, ErroMedicao> {
        Ok(0.0)
    }
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<f64, ErroMedicao> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<f64, ErroMedicao> {
        Ok(0.0)
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<f64, ErroMedicao> {
        Ok(0.0)
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<f64, ErroMedicao> {
        Ok(largura_texto(variant))
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<f64, ErroMedicao> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        value: &T,
    ) -> Result<f64, ErroMedicao> {
        value.serialize(self)
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, ErroMedicao> {
        Ok(LarguraSeq {
            largura: 0.0,
            primeiro: true,
            formato: self.0,
        })
    }
    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, ErroMedicao> {
        if self.0 == ColumnFormat::Date {
            Ok(LarguraStruct(LARGURA_DATE))
        } else {
            Err(ErroMedicao)
        }
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn collect_str<T: ?Sized + std::fmt::Display>(self, value: &T) -> Result<f64, ErroMedicao> {
        if self.0 == ColumnFormat::Date {
            return Ok(LARGURA_DATE);
        }
        struct WidthWriter {
            atual: f64,
            maximo: f64,
        }
        impl std::fmt::Write for WidthWriter {
            #[inline]
            fn write_str(&mut self, s: &str) -> std::fmt::Result {
                for c in s.chars() {
                    match c {
                        '\n' => {
                            self.maximo = self.maximo.max(self.atual);
                            self.atual = 0.0;
                        }
                        '\r' => {}
                        _ => self.atual += largura_caractere(c),
                    }
                }
                Ok(())
            }
        }
        let mut writer = WidthWriter {
            atual: 0.0,
            maximo: 0.0,
        };
        let _ = std::fmt::Write::write_fmt(&mut writer, format_args!("{value}"));
        Ok(writer.maximo.max(writer.atual))
    }
}

#[cfg(test)]
#[path = "../tests/excel_worksheets_tests.rs"]
mod excel_worksheets_tests;

#[cfg(test)]
#[path = "../tests/largura_serde_tests.rs"]
mod largura_serde_tests;
