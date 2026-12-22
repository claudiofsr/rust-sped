use chrono::{Datelike, NaiveDate};
use claudiofsr_lib::{CFOP_VENDA_DE_IMOBILIZADO, OUTRAS_RECEITAS_REGEX};
use compact_str::CompactString;
use csv::StringRecord;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use rust_decimal_macros::dec;
use rust_xlsxwriter::{ExcelDateTime, Worksheet, serialize_option_datetime_to_excel};
use serde::{Deserialize, Serialize, Serializer};
use std::{fmt::Write, sync::Arc};
use struct_iterable::Iterable;

use crate::{
    Chave, Cnpj, CodigoDoCredito, CodigoSituacaoTributaria, ColumnFormat, Cpf, EFDError, EFDResult,
    ExcelExtension, FieldKind, IndicadorDeOrigem, MesesDoAno, ModeloDoc, NaturezaBaseCalculo, Ncm,
    OverflowGuard, TipoDeCredito, TipoDeOperacao, TipoDoItem,
};

#[derive(Debug, Clone)]
pub struct Informacoes {
    pub cnpj_base: Arc<str>,
    pub periodo_de_apuracao: NaiveDate,
    pub messages: String,
    pub all_docs: Vec<DocsFiscais>,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Clone, Iterable)]
pub struct DocsFiscais {
    #[serde(rename = "Linhas")]
    pub linhas: usize,

    #[serde(rename = "Arquivo da EFD Contribuições")]
    pub arquivo_efd: Arc<str>,

    #[serde(
        rename = "Nº da Linha da EFD",
        deserialize_with = "csv::invalid_option"
    )]
    pub num_linha_efd: Option<usize>,

    #[serde(
        rename = "CNPJ dos Estabelecimentos do Contribuinte",
        serialize_with = "serialize_cnpj"
    )]
    pub estabelecimento_cnpj: Arc<str>,

    #[serde(rename = "Nome do Contribuinte")]
    pub estabelecimento_nome: Option<Arc<str>>,

    #[serde(
        rename = "Período de Apuração",
        serialize_with = "serialize_option_datetime_to_excel"
    )]
    pub periodo_de_apuracao: Option<NaiveDate>,

    #[serde(
        rename = "Ano do Período de Apuração",
        deserialize_with = "csv::invalid_option"
    )]
    pub ano: Option<i32>,

    #[serde(
        rename = "Trimestre do Período de Apuração",
        deserialize_with = "csv::invalid_option"
    )]
    pub trimestre: Option<u32>,

    #[serde(rename = "Mês do Período de Apuração")]
    pub mes: Option<MesesDoAno>,

    #[serde(
        rename = "Tipo de Operação",
        serialize_with = "TipoDeOperacao::serialize_agrupado"
    )]
    pub tipo_de_operacao: Option<TipoDeOperacao>,

    #[serde(rename = "Indicador de Origem")]
    pub indicador_de_origem: Option<IndicadorDeOrigem>,

    #[serde(
        rename = "Código do Tipo de Crédito",
        serialize_with = "serialize_cod_credito_opt",
        deserialize_with = "csv::invalid_option"
    )]
    pub cod_credito: Option<CodigoDoCredito>,

    #[serde(
        rename = "Tipo de Crédito",
        serialize_with = "serialize_tipo_de_credito"
    )]
    pub tipo_de_credito: Option<TipoDeCredito>,

    #[serde(rename = "Registro")]
    pub registro: Arc<str>,

    #[serde(
        rename = "Código de Situação Tributária (CST)",
        serialize_with = "serialize_cst_opt"
    )]
    pub cst: Option<CodigoSituacaoTributaria>,

    #[serde(
        rename = "Código Fiscal de Operações e Prestações (CFOP)",
        deserialize_with = "csv::invalid_option"
    )]
    pub cfop: Option<u16>,

    #[serde(
        rename = "Natureza da Base de Cálculo dos Créditos",
        serialize_with = "serialize_natureza_opt"
    )]
    pub natureza_bc: Option<NaturezaBaseCalculo>,

    #[serde(rename = "CNPJ do Participante", serialize_with = "serialize_cnpj_opt")]
    pub participante_cnpj: Option<Arc<str>>,

    #[serde(rename = "CPF do Participante", serialize_with = "serialize_cpf_opt")]
    pub participante_cpf: Option<Arc<str>>,

    #[serde(rename = "Nome do Participante")]
    pub participante_nome: Option<Arc<str>>,

    #[serde(
        rename = "Nº do Documento Fiscal",
        deserialize_with = "csv::invalid_option"
    )]
    pub num_doc: Option<usize>,

    #[serde(rename = "Chave do Documento", serialize_with = "serialize_chave_opt")]
    pub chave_doc: Option<Arc<str>>,

    #[serde(
        rename = "Modelo do Documento Fiscal",
        serialize_with = "serialize_modelo_opt"
    )]
    pub modelo_doc_fiscal: Option<Arc<str>>,

    #[serde(
        rename = "Nº do Item do Documento Fiscal",
        deserialize_with = "csv::invalid_option"
    )]
    pub num_item: Option<u16>,

    #[serde(rename = "Tipo do Item")]
    pub tipo_item: Option<TipoDoItem>,

    #[serde(rename = "Descrição do Item")]
    pub descr_item: Option<Arc<str>>,

    #[serde(rename = "Código NCM", serialize_with = "serialize_ncm_opt")]
    pub cod_ncm: Option<Arc<str>>,

    #[serde(rename = "Natureza da Operação/Prestação")]
    pub nat_operacao: Option<Arc<str>>,

    #[serde(rename = "Informação Complementar do Documento Fiscal")]
    pub complementar: Option<Arc<str>>,

    #[serde(rename = "Escrituração Contábil: Nome da Conta")]
    pub nome_da_conta: Option<Arc<str>>,

    #[serde(
        rename = "Data da Emissão do Documento Fiscal",
        serialize_with = "serialize_option_datetime_to_excel"
    )]
    pub data_emissao: Option<NaiveDate>,

    #[serde(
        rename = "Data da Entrada / Aquisição / Execução ou da Saída / Prestação / Conclusão",
        serialize_with = "serialize_option_datetime_to_excel"
    )]
    pub data_entrada: Option<NaiveDate>,

    #[serde(
        rename = "Valor Total do Item",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_item: Option<Decimal>,

    #[serde(
        rename = "Valor da Base de Cálculo das Contribuições",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_bc: Option<Decimal>,
    #[serde(
        rename = "Alíquota de PIS/PASEP (em percentual)",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub aliq_pis: Option<Decimal>,

    #[serde(
        rename = "Alíquota de COFINS (em percentual)",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub aliq_cofins: Option<Decimal>,

    #[serde(
        rename = "Valor de PIS/PASEP",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_pis: Option<Decimal>,

    #[serde(
        rename = "Valor de COFINS",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_cofins: Option<Decimal>,

    #[serde(
        rename = "Valor de ISS",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_iss: Option<Decimal>,

    #[serde(
        rename = "Valor da Base de Cálculo de ICMS",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_bc_icms: Option<Decimal>,

    #[serde(
        rename = "Alíquota de ICMS (em percentual)",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub aliq_icms: Option<Decimal>,

    #[serde(
        rename = "Valor de ICMS",
        serialize_with = "serialize_option_decimal",
        deserialize_with = "csv::invalid_option"
    )]
    pub valor_icms: Option<Decimal>,
}

impl ExcelExtension for DocsFiscais {
    fn escrever_linha_excel(
        &self,
        worksheet: &mut Worksheet,
        row: u32,
        kinds: &[ColumnFormat],
        buf: &mut String,
    ) -> EFDResult<bool> {
        self.escrever_linha_excel_direta(worksheet, row, kinds, buf)?;
        Ok(true)
    }
}

/// Helper function to serialize Option<Decimal> as f64 (Excel Number)
pub fn serialize_option_decimal<S>(
    value: &Option<Decimal>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match value {
        Some(d) => {
            let float_val = d.to_f64().ok_or_else(|| {
                <S::Error as serde::ser::Error>::custom(
                    "Decimal fora do intervalo numérico do Excel",
                )
            })?;
            serializer.serialize_f64(float_val)
        }
        None => serializer.serialize_none(),
    }
}

pub fn serialize_natureza_opt<S>(
    nat_opt: &Option<NaturezaBaseCalculo>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match nat_opt {
        Some(nat) => {
            struct Wrapper(NaturezaBaseCalculo);
            impl std::fmt::Display for Wrapper {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    self.0.write_descricao_com_codigo(f)
                }
            }
            serializer.collect_str(&Wrapper(*nat))
        }
        None => serializer.serialize_none(),
    }
}

/// Helper para serializar CodigoDoCredito como um número u16 simples para o Excel
pub fn serialize_cod_credito_opt<S>(
    val: &Option<CodigoDoCredito>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    val.map(|v| v.to_u16()).serialize(serializer)
}

pub fn serialize_cst_opt<S>(
    cst_opt: &Option<CodigoSituacaoTributaria>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match cst_opt.filter(|cst| (1..100).contains(&cst.code())) {
        Some(cst) => {
            struct Wrapper(CodigoSituacaoTributaria);
            impl std::fmt::Display for Wrapper {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    self.0.write_descricao_com_codigo(f)
                }
            }
            serializer.collect_str(&Wrapper(cst))
        }
        None => serializer.serialize_none(),
    }
}

fn serialize_tipo_de_credito<S>(
    tipo_opt: &Option<TipoDeCredito>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    match tipo_opt {
        Some(tipo) => {
            struct Wrapper(TipoDeCredito);
            impl std::fmt::Display for Wrapper {
                fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                    self.0.write_descricao_com_codigo(f)
                }
            }
            serializer.collect_str(&Wrapper(*tipo))
        }
        None => serializer.serialize_none(),
    }
}

/// Formata `Decimal` preservando zero (`0.0`) e toda a precisão decimal no CSV.
fn formatar_decimal_csv(decimal: Decimal, buf: &mut String) {
    buf.clear();
    let _ = write!(buf, "{}", decimal.normalize());
    if !buf.contains('.') {
        buf.push_str(".0");
    }
}

fn serialize_com_formatter<S, F>(valor: &str, serializer: S, escrever: F) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    F: Fn(&str, &mut std::fmt::Formatter<'_>) -> std::fmt::Result,
{
    struct Wrapper<'a, F>(&'a str, F);
    impl<F> std::fmt::Display for Wrapper<'_, F>
    where
        F: Fn(&str, &mut std::fmt::Formatter<'_>) -> std::fmt::Result,
    {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            (self.1)(self.0, f)
        }
    }
    serializer.collect_str(&Wrapper(valor, escrever))
}

fn serialize_com_formatter_opt<S, F>(
    valor: &Option<Arc<str>>,
    serializer: S,
    escrever: F,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
    F: Fn(&str, &mut std::fmt::Formatter<'_>) -> std::fmt::Result,
{
    match valor.as_deref() {
        Some(s) if !s.is_empty() => serialize_com_formatter(s, serializer, escrever),
        _ => serializer.serialize_none(),
    }
}

/// Serializa CNPJ formatado para exibição (CSV/XLSX/auto_fit) sem alocação intermediária.
fn serialize_cnpj<S: Serializer>(valor: &Arc<str>, serializer: S) -> Result<S::Ok, S::Error> {
    serialize_com_formatter(valor, serializer, |v, f| Cnpj::write_formatted(v, f))
}

fn serialize_cnpj_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| Cnpj::write_formatted(v, f))
}

fn serialize_cpf_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| Cpf::write_formatted(v, f))
}

fn serialize_ncm_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| Ncm::write_formatted(v, f))
}

fn serialize_chave_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| Chave::write_formatted(v, f))
}

fn serialize_modelo_opt<S: Serializer>(
    valor: &Option<Arc<str>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serialize_com_formatter_opt(valor, serializer, |v, f| ModeloDoc::write_formatted(v, f))
}

/// Preenche um campo CSV com o valor formatado, reutilizando `buf`.
#[inline]
fn push_formatado(
    record: &mut StringRecord,
    buf: &mut String,
    valor: &str,
    formatar: fn(&str, &mut String),
) {
    formatar(valor, buf);
    record.push_field(buf.as_str());
}

#[inline]
fn push_formatado_opt(
    record: &mut StringRecord,
    buf: &mut String,
    valor: Option<&str>,
    formatar: fn(&str, &mut String),
) {
    match valor {
        Some(v) => push_formatado(record, buf, v, formatar),
        None => record.push_field(""),
    }
}

/// Escritor direto para `DocsFiscais` com bloqueio de transbordamento em passagem única.
struct DiretaWriter<'a> {
    worksheet: &'a mut Worksheet,
    row: u32,
    col: u16,
    guard: OverflowGuard,
    kinds: &'a [ColumnFormat],
}

impl<'a> DiretaWriter<'a> {
    fn new(worksheet: &'a mut Worksheet, row: u32, kinds: &'a [ColumnFormat]) -> Self {
        Self {
            worksheet,
            row,
            col: 0,
            guard: OverflowGuard::new(),
            kinds,
        }
    }

    #[inline]
    fn esquerda_texto(&self) -> bool {
        self.col > 0 && self.kinds.get(usize::from(self.col - 1)) == Some(&ColumnFormat::Text)
    }

    fn write_str(&mut self, s: &str) -> EFDResult<()> {
        let kind = FieldKind::from_str_value(s);
        if self.guard.bloquear(self.esquerda_texto(), kind) {
            self.worksheet.write_string(self.row, self.col, " ")?;
        } else if !s.is_empty() {
            self.worksheet.write_string(self.row, self.col, s)?;
        }
        self.col += 1;
        Ok(())
    }

    fn write_str_opt(&mut self, s_opt: Option<&str>) -> EFDResult<()> {
        match s_opt {
            Some(s) => self.write_str(s),
            None => self.write_str(""),
        }
    }

    fn write_formatado(
        &mut self,
        valor: &str,
        buf: &mut String,
        formatar: fn(&str, &mut String),
    ) -> EFDResult<()> {
        formatar(valor, buf);
        self.write_str(buf.as_str())
    }

    fn write_formatado_opt(
        &mut self,
        valor: Option<&str>,
        buf: &mut String,
        formatar: fn(&str, &mut String),
    ) -> EFDResult<()> {
        match valor {
            Some(v) => self.write_formatado(v, buf, formatar),
            None => self.write_str(""),
        }
    }

    fn write_fmt_opt<T, F>(&mut self, opt: Option<T>, buf: &mut String, fill: F) -> EFDResult<()>
    where
        F: FnOnce(T, &mut String),
    {
        match opt {
            Some(v) => {
                buf.clear();
                fill(v, buf);
                self.write_str(buf.as_str())
            }
            None => self.write_str(""),
        }
    }

    fn write_number_opt(&mut self, val_opt: Option<f64>) -> EFDResult<()> {
        let kind = if val_opt.is_some() {
            FieldKind::Other
        } else {
            FieldKind::Empty
        };
        if self.guard.bloquear(self.esquerda_texto(), kind) {
            self.worksheet.write_string(self.row, self.col, " ")?;
        } else if let Some(v) = val_opt {
            self.worksheet.write_number(self.row, self.col, v)?;
        }
        self.col += 1;
        Ok(())
    }

    fn write_decimal_opt(&mut self, val_opt: Option<Decimal>) -> EFDResult<()> {
        let float_opt = match val_opt {
            Some(d) => Some(d.to_f64().ok_or_else(|| {
                EFDError::Other("Decimal fora do intervalo numérico do Excel".into())
            })?),
            None => None,
        };
        self.write_number_opt(float_opt)
    }

    fn write_date_opt(&mut self, data_opt: Option<NaiveDate>) -> EFDResult<()> {
        let kind = if data_opt.is_some() {
            FieldKind::Other
        } else {
            FieldKind::Empty
        };
        if self.guard.bloquear(self.esquerda_texto(), kind) {
            self.worksheet.write_string(self.row, self.col, " ")?;
        } else if let Some(d) = data_opt {
            let ano = u16::try_from(d.year()).map_err(|_| {
                EFDError::Other(format!("Ano fora do intervalo do Excel: {}", d.year()))
            })?;
            let dt = ExcelDateTime::from_ymd(ano, d.month() as u8, d.day() as u8)?;
            self.worksheet.write_datetime(self.row, self.col, &dt)?;
        }
        self.col += 1;
        Ok(())
    }
}

impl DocsFiscais {
    pub fn bloco(&self) -> char {
        self.registro.chars().next().unwrap_or('?')
    }

    /// Preenche `record` com os 42 campos CSV de `DocsFiscais` reutilizando `buf`,
    /// eliminando reflection (`Iterable`) e centenas de milhões de alocações no heap.
    pub fn preencher_registro_csv(&self, record: &mut StringRecord, buf: &mut String) {
        record.clear();

        #[inline]
        fn push_display<T: std::fmt::Display>(
            record: &mut StringRecord,
            buf: &mut String,
            opt: Option<T>,
        ) {
            match opt {
                Some(v) => {
                    buf.clear();
                    let _ = write!(buf, "{v}");
                    record.push_field(buf.as_str());
                }
                None => record.push_field(""),
            }
        }

        #[inline]
        fn push_decimal(record: &mut StringRecord, buf: &mut String, opt: Option<Decimal>) {
            match opt {
                Some(decimal) => {
                    formatar_decimal_csv(decimal, buf);
                    record.push_field(buf.as_str());
                }
                None => record.push_field(""),
            }
        }

        push_display(record, buf, Some(self.linhas));
        record.push_field(&self.arquivo_efd);
        push_display(record, buf, self.num_linha_efd);
        push_formatado(record, buf, &self.estabelecimento_cnpj, Cnpj::format);
        record.push_field(self.estabelecimento_nome.as_deref().unwrap_or_default());
        push_display(record, buf, self.periodo_de_apuracao);
        push_display(record, buf, self.ano);
        push_display(record, buf, self.trimestre);
        push_display(record, buf, self.mes.map(|m| m as u8));
        push_display(record, buf, self.tipo_de_operacao.map(|t| t as u8));
        push_display(record, buf, self.indicador_de_origem.map(|i| i as u8));
        push_display(record, buf, self.cod_credito.map(|c| c.to_u16()));
        push_display(record, buf, self.tipo_de_credito.map(|t| t as u8));
        record.push_field(&self.registro);
        push_display(record, buf, self.cst.map(|c| c as u16));
        push_display(record, buf, self.cfop);
        push_display(record, buf, self.natureza_bc.map(|n| n as u16));
        push_formatado_opt(record, buf, self.participante_cnpj.as_deref(), Cnpj::format);
        push_formatado_opt(record, buf, self.participante_cpf.as_deref(), Cpf::format);
        record.push_field(self.participante_nome.as_deref().unwrap_or_default());
        push_display(record, buf, self.num_doc);
        push_formatado_opt(record, buf, self.chave_doc.as_deref(), Chave::format);
        push_formatado_opt(
            record,
            buf,
            self.modelo_doc_fiscal.as_deref(),
            ModeloDoc::format,
        );
        push_display(record, buf, self.num_item);
        match self.tipo_item {
            Some(tipo) => {
                buf.clear();
                let _ = write!(buf, "{:02} - {}", tipo as u8, tipo);
                record.push_field(buf.as_str());
            }
            None => record.push_field(""),
        }
        record.push_field(self.descr_item.as_deref().unwrap_or_default());
        push_formatado_opt(record, buf, self.cod_ncm.as_deref(), Ncm::format);
        record.push_field(self.nat_operacao.as_deref().unwrap_or_default());
        record.push_field(self.complementar.as_deref().unwrap_or_default());
        record.push_field(self.nome_da_conta.as_deref().unwrap_or_default());
        push_display(record, buf, self.data_emissao);
        push_display(record, buf, self.data_entrada);
        push_decimal(record, buf, self.valor_item);
        push_decimal(record, buf, self.valor_bc);
        push_decimal(record, buf, self.aliq_pis);
        push_decimal(record, buf, self.aliq_cofins);
        push_decimal(record, buf, self.valor_pis);
        push_decimal(record, buf, self.valor_cofins);
        push_decimal(record, buf, self.valor_iss);
        push_decimal(record, buf, self.valor_bc_icms);
        push_decimal(record, buf, self.aliq_icms);
        push_decimal(record, buf, self.valor_icms);
    }

    /// Escreve os 42 campos diretamente na planilha por índice de coluna (sem Serde HashMap).
    pub fn escrever_linha_excel_direta(
        &self,
        worksheet: &mut Worksheet,
        row: u32,
        kinds: &[ColumnFormat],
        buf: &mut String,
    ) -> EFDResult<()> {
        let mut w = DiretaWriter::new(worksheet, row, kinds);

        w.write_number_opt(Some(self.linhas as f64))?;
        w.write_str(&self.arquivo_efd)?;
        w.write_number_opt(self.num_linha_efd.map(|v| v as f64))?;
        w.write_formatado(&self.estabelecimento_cnpj, buf, Cnpj::format)?;
        w.write_str_opt(self.estabelecimento_nome.as_deref())?;
        w.write_date_opt(self.periodo_de_apuracao)?;
        w.write_number_opt(self.ano.map(f64::from))?;
        w.write_number_opt(self.trimestre.map(f64::from))?;
        w.write_str_opt(self.mes.map(MesesDoAno::as_str))?;
        w.write_str_opt(self.tipo_de_operacao.as_ref().map(TipoDeOperacao::as_str))?;
        w.write_str_opt(self.indicador_de_origem.map(IndicadorDeOrigem::as_str))?;
        w.write_number_opt(self.cod_credito.map(|c| f64::from(c.to_u16())))?;
        w.write_fmt_opt(self.tipo_de_credito, buf, |t, b| {
            let _ = t.write_descricao_com_codigo(b);
        })?;
        w.write_str(&self.registro)?;
        w.write_fmt_opt(
            self.cst.filter(|c| (1..100).contains(&c.code())),
            buf,
            |cst, b| {
                let _ = cst.write_descricao_com_codigo(b);
            },
        )?;
        w.write_number_opt(self.cfop.map(f64::from))?;
        w.write_fmt_opt(self.natureza_bc, buf, |nat, b| {
            let _ = nat.write_descricao_com_codigo(b);
        })?;
        w.write_formatado_opt(self.participante_cnpj.as_deref(), buf, Cnpj::format)?;
        w.write_formatado_opt(self.participante_cpf.as_deref(), buf, Cpf::format)?;
        w.write_str_opt(self.participante_nome.as_deref())?;
        w.write_number_opt(self.num_doc.map(|v| v as f64))?;
        w.write_formatado_opt(self.chave_doc.as_deref(), buf, Chave::format)?;
        w.write_formatado_opt(self.modelo_doc_fiscal.as_deref(), buf, ModeloDoc::format)?;
        w.write_number_opt(self.num_item.map(f64::from))?;
        w.write_str_opt(self.tipo_item.map(TipoDoItem::as_str))?;
        w.write_str_opt(self.descr_item.as_deref())?;
        w.write_formatado_opt(self.cod_ncm.as_deref(), buf, Ncm::format)?;
        w.write_str_opt(self.nat_operacao.as_deref())?;
        w.write_str_opt(self.complementar.as_deref())?;
        w.write_str_opt(self.nome_da_conta.as_deref())?;
        w.write_date_opt(self.data_emissao)?;
        w.write_date_opt(self.data_entrada)?;
        w.write_decimal_opt(self.valor_item)?;
        w.write_decimal_opt(self.valor_bc)?;
        w.write_decimal_opt(self.aliq_pis)?;
        w.write_decimal_opt(self.aliq_cofins)?;
        w.write_decimal_opt(self.valor_pis)?;
        w.write_decimal_opt(self.valor_cofins)?;
        w.write_decimal_opt(self.valor_iss)?;
        w.write_decimal_opt(self.valor_bc_icms)?;
        w.write_decimal_opt(self.aliq_icms)?;
        w.write_decimal_opt(self.valor_icms)?;
        Ok(())
    }

    pub fn get_values(&self) -> Vec<String> {
        let mut record = StringRecord::new();
        let mut buf = String::with_capacity(64);
        self.preencher_registro_csv(&mut record, &mut buf);
        record.iter().map(str::to_string).collect()
    }

    /// Retorna o CNPJ Base formatado (`XX.XXX.XXX`) a partir do valor cru.
    ///
    /// Independente de ordem: não fatia um campo já formatado.
    pub fn get_cnpj_base(&self) -> CompactString {
        let mut base = CompactString::new("");
        let _ = Cnpj::format_base(&self.estabelecimento_cnpj, &mut base);
        base
    }

    /// Verifica se o campo CST está preenchido (se é um Enum válido).
    pub fn cst_valido(&self) -> bool {
        // Se foi possível fazer o parse para o Enum, ele é semanticamente válido por definição.
        self.cst.is_some()
    }

    /// Verifica se o CST é de Crédito (50-56, 60-66).
    pub fn cst_de_credito(&self) -> bool {
        // Usa o as_ref() para não consumir o valor (Copy) e aplica a lógica
        self.cst.is_some_and(|cst| cst.eh_base_de_credito())
    }

    /// Verifica se o CST é de Receita Bruta (01-09, 49).
    pub fn cst_de_receita_bruta(&self) -> bool {
        self.cst.is_some_and(|cst| cst.eh_receita_bruta(false))
    }

    pub fn natureza_da_base_de_calculo(&self) -> bool {
        self.natureza_bc.is_some_and(|n| n.eh_geradora_de_credito())
    }

    pub fn aliquota_de_receita_financeira(&self) -> bool {
        self.aliq_pis == Some(dec!(0.65)) && self.aliq_cofins == Some(dec!(4.00))
    }

    pub fn aliquota_de_receita_cumulativa(&self) -> bool {
        self.aliq_pis == Some(dec!(0.65)) && self.aliq_cofins == Some(dec!(3.00))
    }

    pub fn cfop_de_venda_de_imobilizado(&self) -> bool {
        self.cfop
            .is_some_and(|value| CFOP_VENDA_DE_IMOBILIZADO.binary_search(&value).is_ok())
    }

    pub fn entrada_de_credito(&self) -> bool {
        self.cst_de_credito()
            && self.natureza_da_base_de_calculo()
            && self.tipo_de_operacao == Some(TipoDeOperacao::Entrada)
            && self.tipo_de_credito.is_some()
    }

    pub fn operacoes_de_entrada_ou_saida(&self) -> bool {
        self.tipo_de_operacao
            .is_some_and(|t| t.is_entrada_ou_saida())
    }

    /*
    .flatten() descarta os valores None,

    .any(...) interrompe a execução logo na primeira correspondência do regex.
    */
    pub fn descricao_de_outras_receitas(&self) -> bool {
        [
            self.descr_item.as_deref(),
            self.nome_da_conta.as_deref(),
            self.complementar.as_deref(),
        ]
        .into_iter()
        .flatten()
        .any(|texto| OUTRAS_RECEITAS_REGEX.is_match(texto))
    }

    pub fn saida_de_receita_bruta(&self) -> bool {
        self.tipo_de_operacao == Some(TipoDeOperacao::Saida)
            && self.cst_de_receita_bruta()
            && !self.cfop_de_venda_de_imobilizado()
            && !self.aliquota_de_receita_financeira()
            && !self.descricao_de_outras_receitas()
    }
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//
//
// cargo test -- --help
// cargo test -- --nocapture
// cargo test -- --show-output

/// Run tests with:
/// cargo test -- --show-output docs_fiscais_new_tests
#[cfg(test)]
#[path = "../tests/docs_fiscais_new_tests.rs"]
mod docs_fiscais_new_tests;

#[cfg(test)]
#[path = "../tests/csv_safety_tests.rs"]
mod csv_safety_tests;

#[cfg(test)]
#[path = "../tests/csv_literal_tests.rs"]
mod csv_literal_tests;
