use compact_str::CompactString;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize, Serializer};

use std::{
    collections::HashMap,
    hash::Hash,
    //cmp::Reverse,
    ops::{Add, AddAssign},
};

use tabled::{
    Table, Tabled,
    settings::{
        Alignment, Modify, Style,
        object::{Columns, Rows, Segment},
    },
};

use crate::{
    CSTOption, CodigoSituacaoTributaria, Despise, DocsFiscais, EFDResult, ExcelExtension,
    MesesDoAno, RowStyle, cnpjs_com_periodo_multiplo, consolidar_registros, display_decimal,
    display_mes, display_value, realizar_somas_trimestrais_por_cnpj, serialize_option_decimal,
    somar_opt,
};

// ==============================================================================
// Estruturas de Chaves e Valores (Agregação Intermediária)
// ==============================================================================

#[derive(Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Clone, Serialize, Deserialize)]
pub struct Keys {
    //pub path: CompactString,
    pub cnpj_base: CompactString,
    pub ano: Option<i32>,
    pub trimestre: Option<u32>,
    pub mes: Option<MesesDoAno>,
    pub ordem: Option<u16>,
    pub cst: Option<CodigoSituacaoTributaria>,
}

impl From<&DocsFiscais> for Keys {
    fn from(linha: &DocsFiscais) -> Self {
        Self {
            //path: linha.arquivo_efd.to_compact_string(),
            cnpj_base: linha.get_cnpj_base(),
            ano: linha.ano,
            trimestre: linha.trimestre,
            mes: linha.mes,
            ordem: linha.cst.map(|c| c.get_ordem()),
            cst: linha.cst,
        }
    }
}

impl Keys {
    /// Identifica se a chave atual pertence a um grupo que requer totalização
    /// (Total Receitas/Saídas) ou (Total Aquisições).
    /// Retorna uma nova Key configurada para o totalizador ou None.
    pub fn get_total_category(&self) -> Option<Self> {
        let code = self.cst.code()?;

        let (novo_cst, nova_ordem) = match code {
            1..=49 => (CodigoSituacaoTributaria::TotalReceitasSaidas, 2),
            50..=98 => (CodigoSituacaoTributaria::TotalAquisicoes, 4),
            _ => return None,
        };

        let mut nova_chave = self.clone();
        nova_chave.ordem = Some(nova_ordem);
        nova_chave.cst = Some(novo_cst);

        Some(nova_chave)
    }
}

/// Estrutura intermediária para acumulação.
#[derive(Debug, Default, PartialEq, PartialOrd, Copy, Clone, Serialize, Deserialize)]
pub struct Values {
    // `None`: nenhuma linha consolidada informa o campo.
    valor_item: Option<Decimal>,
    valor_bc: Option<Decimal>,
    valor_pis: Option<Decimal>,
    valor_cofins: Option<Decimal>,
}

impl From<&DocsFiscais> for Values {
    fn from(linha: &DocsFiscais) -> Self {
        Self {
            valor_item: linha.valor_item,
            valor_bc: linha.valor_bc,
            valor_pis: linha.valor_pis,
            valor_cofins: linha.valor_cofins,
        }
    }
}

impl Add for Values {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            valor_item: somar_opt(self.valor_item, other.valor_item),
            valor_bc: somar_opt(self.valor_bc, other.valor_bc),
            valor_pis: somar_opt(self.valor_pis, other.valor_pis),
            valor_cofins: somar_opt(self.valor_cofins, other.valor_cofins),
        }
    }
}

/// Executar a operação +=
impl AddAssign for Values {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

// ==============================================================================
// Estrutura Final (Saída/Exibição)
// ==============================================================================

/// Consolidação CST
#[derive(Debug, Default, Clone, PartialEq, PartialOrd, Serialize, Deserialize, Tabled)]
pub struct ConsolidacaoCST {
    //#[serde(rename = "Arquivo da EFD Contribuições")] // skip
    //#[tabled(rename = "Arquivo da EFD Contribuições", skip)]
    //pub path: CompactString,
    #[serde(rename = "CNPJ Base")]
    #[tabled(rename = "CNPJ Base")]
    pub cnpj_base: CompactString,

    #[serde(rename = "Ano do Período de Apuração")]
    #[tabled(rename = "Ano", display = "display_value")]
    pub ano: Option<i32>,

    #[serde(rename = "Trimestre do Período de Apuração")]
    #[tabled(rename = "Trim", display = "display_value")]
    pub trimestre: Option<u32>,

    #[serde(rename = "Mês do Período de Apuração")]
    #[tabled(rename = "Mês", display = "display_mes")]
    pub mes: Option<MesesDoAno>,

    #[serde(
        rename = "Código de Situação Tributária (CST)",
        serialize_with = "serialize_cst"
    )]
    #[tabled(rename = "CST", display = "display_cst")]
    pub cst: Option<CodigoSituacaoTributaria>,

    // ==========================================================================
    // Valores opcionais: ausente na EFD = célula vazia
    // ==========================================================================
    #[serde(
        rename = "Valor Total do Item",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "Valor Total do Item", display = "display_decimal")]
    pub valor_item: Option<Decimal>,

    #[serde(
        rename = "Base de Cálculo",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "Base de Cálculo", display = "display_decimal")]
    pub valor_bc: Option<Decimal>,

    #[serde(
        rename = "Valor de PIS/PASEP",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "Valor de PIS/PASEP", display = "display_decimal")]
    pub valor_pis: Option<Decimal>,

    #[serde(
        rename = "Valor de COFINS",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "Valor de COFINS", display = "display_decimal")]
    pub valor_cofins: Option<Decimal>,
}

impl ExcelExtension for ConsolidacaoCST {
    fn row_style(&self) -> RowStyle {
        match self.cst {
            Some(CodigoSituacaoTributaria::TotalReceitasSaidas)
            | Some(CodigoSituacaoTributaria::TotalAquisicoes) => RowStyle::Soma,

            _ => RowStyle::Default,
        }
    }
}

// Converte a agregação intermediária (Keys, Values) para a estrutura final
impl From<(Keys, Values)> for ConsolidacaoCST {
    fn from((key, val): (Keys, Values)) -> Self {
        let mut line = Self {
            // keys
            //path: key.path,
            cnpj_base: key.cnpj_base,
            ano: key.ano,
            trimestre: key.trimestre,
            mes: key.mes,
            cst: key.cst,
            // Values
            valor_item: val.valor_item,
            valor_bc: val.valor_bc,
            valor_pis: val.valor_pis,
            valor_cofins: val.valor_cofins,
        };

        // Aplica regra de negócio para zerar/remover valores insignificantes
        line.despise_small_values();
        line
    }
}

// ==============================================================================
// Serializers e Display
// ==============================================================================

pub fn display_cst(cst_opt: &Option<CodigoSituacaoTributaria>) -> String {
    match cst_opt.code() {
        Some(490) => "Total Receitas/Saídas".to_string(),
        Some(980) => "Total Aquisições/Custos/Despesas".to_string(),
        Some(cst) => format!("{cst:02}"),
        None => String::new(),
    }
}

pub fn serialize_cst<S>(
    cst_opt: &Option<CodigoSituacaoTributaria>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let string = display_cst(cst_opt);
    serializer.serialize_str(&string)
}

// ==============================================================================
// Lógica Principal de Processamento
// ==============================================================================

pub type AcumuladoCST = HashMap<Keys, Values>;

/// Funde `origem` em `destino` somando os valores por chave.
pub fn mesclar_cst(destino: &mut AcumuladoCST, origem: AcumuladoCST) {
    for (chave, valor) in origem {
        *destino.entry(chave).or_default() += valor;
    }
}

/// Parcela ADITIVA da consolidação por CST (somas por chave).
/// Acumuladores de arquivos diferentes podem ser fundidos com `+=` por chave.
pub fn acumular_cst(linhas: &[DocsFiscais]) -> AcumuladoCST {
    consolidar_registros(
        linhas,
        |linha| linha.operacoes_de_entrada_ou_saida(),
        |linha| (Keys::from(linha), Values::from(linha)),
    )
}

pub fn consolidar_operacoes_por_cst(
    linhas: &[DocsFiscais],
) -> EFDResult<(Option<String>, Vec<ConsolidacaoCST>)> {
    finalizar_cst(acumular_cst(linhas))
}

/// Etapas derivadas (totais, somas trimestrais, ordenação e tabela) a partir
/// do acumulador (de um arquivo ou fundido de vários).
pub fn finalizar_cst(
    mut resultado: AcumuladoCST,
) -> EFDResult<(Option<String>, Vec<ConsolidacaoCST>)> {
    // 2. Somas Parciais (Totais por grupo)
    realizar_soma_parcial(&mut resultado);

    // 3. Somas Trimestrais apenas para os CNPJs com múltiplos períodos
    let cnpjs_multiplos = cnpjs_com_periodo_multiplo(&resultado);
    if !cnpjs_multiplos.is_empty() {
        realizar_somas_trimestrais_por_cnpj(&mut resultado, &cnpjs_multiplos);
    }

    // 4. Ordenação
    let resultado_ordenado = ordenar_cst(resultado);

    // 5. Transformação final para estrutura de saída
    let resultado_estruturado: Vec<ConsolidacaoCST> = resultado_ordenado
        .into_iter()
        .map(ConsolidacaoCST::from)
        .collect();

    // 6. Geração da Tabela Visual
    let tabela_de_resultado = gerar_tabela_cst(&resultado_estruturado);

    Ok((tabela_de_resultado, resultado_estruturado))
}

fn realizar_soma_parcial(resultado: &mut HashMap<Keys, Values>) {
    let mut soma_parcial: HashMap<Keys, Values> = HashMap::new();

    for (keys, &values) in resultado.iter() {
        if let Some(chave_total) = keys.get_total_category() {
            *soma_parcial.entry(chave_total).or_default() += values;
        }
    }

    // Merge two HashMaps in Rust
    resultado.extend(soma_parcial);
}

fn ordenar_cst(hmap: HashMap<Keys, Values>) -> Vec<(Keys, Values)> {
    // transform hashmap to vec
    let mut vec_from_hash: Vec<(Keys, Values)> = hmap.into_iter().collect();

    vec_from_hash.sort_unstable_by_key(|(chaves, _valores)| {
        (
            //chaves.path.clone(),
            chaves.cnpj_base.clone(),
            chaves.ano,
            chaves.trimestre,
            // CRITÉRIO DE OURO:
            // 1. mes.is_none() -> false (0) para meses reais, true (1) para o total.
            // Isso garante que o None (total) fique no final do trimestre.
            chaves.mes.is_none(),
            chaves.mes, // Ordenação secundária entre os meses (Jan, Fev...)
            chaves.ordem,
            chaves.cst,
        )
    });

    vec_from_hash
}

fn gerar_tabela_cst<T>(lines: &[T]) -> Option<String>
where
    T: Tabled,
{
    if lines.is_empty() {
        return None;
    }

    // O limit define até qual coluna aplicaremos o alinhamento central
    let limit = 5;

    Some(
        Table::new(lines)
            .with(Modify::new(Segment::all()).with(Alignment::right()))
            // Aplica centro para as colunas de identificação (CNPJ, Ano, Trim, Mes, CST)
            .with(Modify::new(Columns::new(0..limit)).with(Alignment::center()))
            // Aplica centro para o cabeçalho (primeira linha)
            .with(Modify::new(Rows::first()).with(Alignment::center()))
            //.with(Modify::new(Rows::one(0)).with(Format::new(|s| s.blue().to_string())))
            //.with(Modify::new(Rows::new(..)).with(Format::new(|s| s.blue().to_string())))
            .with(Style::rounded())
            .to_string(),
    )
}

#[cfg(test)]
#[path = "../tests/consolidacao_cst_tests.rs"]
mod consolidacao_cst_tests;
