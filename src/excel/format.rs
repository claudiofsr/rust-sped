use std::collections::HashMap;
use std::sync::LazyLock;

use csv::StringRecord;
use rust_xlsxwriter::{Color, DocProperties, ExcelDateTime, Format, FormatAlign, Worksheet};
use serde::{Deserialize, Serialize};
use serde_aux::prelude::serde_introspect;

use super::auto_fit::ColumnFormat;
use crate::{EFDResult, FORMAT_REGEX_SET};

/// Constantes estéticas e de particionamento para o Excel.
pub const FONT_SIZE: f64 = 14.0;
pub const HEADER_FONT_SIZE: f64 = 12.0;
pub const MAX_NUMBER_OF_ROWS: usize = 1_000_000;

/// Cores de fundo para identificação visual de tipos de linha.
pub const COLOR_SOMA: Color = Color::RGB(0xBFBFBF);
pub const COLOR_DESCONTO: Color = Color::RGB(0xCCC0DA);
pub const COLOR_SALDO: Color = Color::RGB(0xE6B8B7);

/// Extensão para gerar arquivos Excel.
pub trait ExcelExtension {
    /// Obtém metadados de cabeçalhos via Serde Introspection.
    fn get_headers<'de>() -> &'static [&'static str]
    where
        Self: Serialize + Deserialize<'de>,
    {
        serde_introspect::<Self>()
    }

    /// Cabeçalho como registro CSV, derivado de [`Self::get_headers`] (fonte única dos nomes).
    fn header_record<'de>() -> StringRecord
    where
        Self: Serialize + Deserialize<'de>,
    {
        Self::get_headers().iter().copied().collect()
    }

    /// Estilo visual da linha (cores de realce).
    fn row_style(&self) -> RowStyle {
        RowStyle::Default
    }

    /// Escrita direta por coluna na planilha, evitando lookups de cabeçalho no Serde.
    /// Retorna `Ok(true)` quando escrita diretamente, ou `Ok(false)` para usar `worksheet.serialize`.
    fn escrever_linha_excel(
        &self,
        _worksheet: &mut Worksheet,
        _row: u32,
        _kinds: &[ColumnFormat],
        _buf: &mut String,
    ) -> EFDResult<bool> {
        Ok(false)
    }
}

/// Representa as diferentes abas (worksheets) geradas no arquivo Excel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetType {
    ItensDocsFiscais,
    ConsolidacaoCST,
    AnaliseCreditos,
}

impl SheetType {
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::ItensDocsFiscais => "Itens de Docs Fiscais",
            Self::ConsolidacaoCST => "Consolidação CST",
            Self::AnaliseCreditos => "Análise dos Créditos",
        }
    }

    pub const fn is_itens(&self) -> bool {
        matches!(self, Self::ItensDocsFiscais)
    }
}

impl std::fmt::Display for SheetType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Identificadores para tipos de formatação de coluna.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FormatKey {
    Default,
    Center,
    Value,
    Aliquota,
    Date,
}

/// Regras de exibição de cada chave: alinhamento e máscara do Excel.
/// Fonte única: [`ColumnFormat`] é derivado destas mesmas strings.
const REGRAS: [(FormatKey, FormatAlign, Option<&'static str>); 5] = [
    (FormatKey::Default, FormatAlign::Left, None),
    (FormatKey::Center, FormatAlign::Center, None),
    (FormatKey::Value, FormatAlign::Right, Some("#,##0.00")),
    (FormatKey::Aliquota, FormatAlign::Center, Some("0.0000")),
    (FormatKey::Date, FormatAlign::Center, Some("dd/mm/yyyy")),
];

/// Geometrias de largura por chave, derivadas uma única vez das máscaras de [`REGRAS`].
static FORMATOS: LazyLock<HashMap<FormatKey, ColumnFormat>> = LazyLock::new(|| {
    REGRAS
        .iter()
        .map(|&(chave, _, num_fmt)| {
            let formato = match (chave, num_fmt) {
                (FormatKey::Date, _) => ColumnFormat::Date,
                (_, Some(mascara)) => {
                    ColumnFormat::from_num_format(mascara).unwrap_or(ColumnFormat::Text)
                }
                _ => ColumnFormat::Text,
            };
            (chave, formato)
        })
        .collect()
});

impl FormatKey {
    pub const fn regras() -> &'static [(FormatKey, FormatAlign, Option<&'static str>)] {
        &REGRAS
    }

    #[inline]
    pub fn coluna_format(self) -> ColumnFormat {
        FORMATOS[&self]
    }
}

/// Estados de estilo para uma linha inteira.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RowStyle {
    Default,
    Soma,
    Desconto,
    Saldo,
}

impl RowStyle {
    pub fn new() -> [(RowStyle, Option<Color>); 4] {
        [
            (RowStyle::Default, None),
            (RowStyle::Soma, Some(COLOR_SOMA)),
            (RowStyle::Desconto, Some(COLOR_DESCONTO)),
            (RowStyle::Saldo, Some(COLOR_SALDO)),
        ]
    }
}

/// Gerenciador central de formatos que mapeia (Tipo de Coluna x Estilo de Linha).
#[derive(Debug, Default)]
pub struct FormatRegistry {
    matrix: HashMap<(FormatKey, RowStyle), Format>,
}

impl FormatRegistry {
    pub fn new() -> Self {
        let mut matrix = HashMap::new();
        let styles = RowStyle::new();

        for &(f_key, align, num_fmt) in FormatKey::regras() {
            for (r_style, color) in styles {
                let mut f = Format::new()
                    .set_align(align)
                    .set_align(FormatAlign::VerticalCenter)
                    .set_font_size(FONT_SIZE);

                if let Some(fmt) = num_fmt {
                    f = f.set_num_format(fmt);
                }
                if let Some(c) = color {
                    f = f.set_background_color(c);
                }

                matrix.insert((f_key, r_style), f);
            }
        }
        Self { matrix }
    }

    #[inline]
    pub fn get_format(&self, f_key: FormatKey, r_style: RowStyle) -> Option<&Format> {
        self.matrix.get(&(f_key, r_style))
    }

    pub fn header() -> Format {
        Format::new()
            .set_text_wrap()
            .set_align(FormatAlign::Center)
            .set_align(FormatAlign::VerticalCenter)
            .set_font_size(HEADER_FONT_SIZE)
    }
}

/// Propriedades padrão do documento Excel.
pub fn get_properties() -> EFDResult<DocProperties> {
    let date = ExcelDateTime::from_ymd(2026, 1, 1)?.and_hms(0, 0, 0)?;

    let properties = DocProperties::new()
        .set_title("SPED EFD Contribuições em Excel")
        .set_subject("Informações extraídas de arquivos de SPED EFD Contribuições")
        .set_author("Claudio FSR (https://github.com/claudiofsr/rust-sped)")
        .set_keywords("SPED EFD Contribuições, Rust, Excel")
        .set_comment("Created with Rust and rust_xlsxwriter")
        .set_hyperlink_base("https://github.com/claudiofsr/rust-sped")
        .set_creation_datetime(&date);

    Ok(properties)
}

/// Identifica a chave de formatação baseada no nome da coluna (Regex).
pub fn get_format_key(col_name: &str, sheet_type: SheetType) -> FormatKey {
    if col_name.starts_with("Código de Situação Tributária")
        || col_name.starts_with("Tipo de Crédito")
    {
        return if sheet_type.is_itens() {
            FormatKey::Default
        } else {
            FormatKey::Center
        };
    }

    FORMAT_REGEX_SET
        .matches(col_name)
        .into_iter()
        .next()
        .map(|index| match index {
            0 => FormatKey::Value,
            1 => FormatKey::Aliquota,
            2 => FormatKey::Date,
            3 => FormatKey::Center,
            _ => FormatKey::Default,
        })
        .unwrap_or(FormatKey::Default)
}

#[cfg(test)]
#[path = "../tests/excel_format_tests.rs"]
mod excel_format_tests;
