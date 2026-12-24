use compact_str::CompactString;
use rayon::prelude::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use serde::{Deserialize, Serialize, Serializer};

use std::{
    collections::HashMap,
    hash::Hash,
    ops::{Add, AddAssign, Mul},
};

use tabled::{
    Table, Tabled,
    settings::{
        Alignment, Modify, Style,
        object::{Columns, Rows, Segment},
    },
};

use crate::{
    AppConfig, CSTOption, CodigoDoCredito, CodigoSituacaoTributaria, DECIMAL_ALIQ, DecimalExt,
    Despise, DocsFiscais, EFDResult, ExcelExtension, MesesDoAno, NatBCOption, NaturezaBaseCalculo,
    RowStyle, TipoDeCredito, TipoDeOperacao, TipoDeRateio, Tributo, apurar_receita_bruta,
    cnpjs_com_periodo_multiplo, consolidar_registros, display_cst, display_decimal, display_mes,
    display_value, realizar_somas_trimestrais_por_cnpj, serialize_cst, serialize_natureza_opt,
    serialize_option_decimal, somar_opt,
};

use CodigoSituacaoTributaria::*;
use NaturezaBaseCalculo::*;

use claudiofsr_lib::CFOP_DE_EXPORTACAO;

#[derive(Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Clone, Serialize, Deserialize)]
pub struct Chaves {
    // CNPJ Base tem 8 chars. Cabe inteiramente na Stack, zero alocação de Heap.
    //pub path: CompactString,
    pub cnpj_base: CompactString,
    pub ano: Option<i32>,
    pub trimestre: Option<u32>,
    pub mes: Option<MesesDoAno>,
    pub tipo_de_operacao: Option<TipoDeOperacao>,
    pub tipo_de_credito: Option<TipoDeCredito>,
    pub cst: Option<CodigoSituacaoTributaria>,
    pub cfop: Option<u16>,
    pub aliq_pis: Option<Decimal>,
    pub aliq_cofins: Option<Decimal>,
    pub natureza_bc: Option<NaturezaBaseCalculo>,
}

impl Chaves {
    /**
    Checks if the CFOP corresponds to an export operation.

    CFOP de Exportacao:

    . Grupo 7:
        valores entre 7000 e 7999;

    . Fim específico de exportação.


    The `CFOP_DE_EXPORTACAO` constant array is assumed to be sorted
    for efficient binary search.
    */
    pub fn cfop_de_exportacao_restritivo(&self) -> bool {
        self.cfop
            .is_some_and(|cfop_value| CFOP_DE_EXPORTACAO.binary_search(&cfop_value).is_ok())
    }

    pub fn cfop_de_exportacao_expansivo(&self) -> bool {
        self.cfop
            .is_none_or(|cfop_value| CFOP_DE_EXPORTACAO.binary_search(&cfop_value).is_ok())
    }
}

#[derive(Debug, Default, PartialEq, PartialOrd, Copy, Clone, Serialize, Deserialize)]
pub struct Valores {
    pub valor_item: Option<Decimal>,
    pub valor_bc: Option<Decimal>,
    pub valor_rbnc_trib: Option<Decimal>,
    pub valor_rbnc_ntrib: Option<Decimal>,
    pub valor_rbnc_exp: Option<Decimal>,
    pub valor_rb_cum: Option<Decimal>,
}

impl Add for Valores {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self {
            valor_item: somar_opt(self.valor_item, other.valor_item),
            valor_bc: somar_opt(self.valor_bc, other.valor_bc),
            valor_rbnc_trib: somar_opt(self.valor_rbnc_trib, other.valor_rbnc_trib),
            valor_rbnc_ntrib: somar_opt(self.valor_rbnc_ntrib, other.valor_rbnc_ntrib),
            valor_rbnc_exp: somar_opt(self.valor_rbnc_exp, other.valor_rbnc_exp),
            valor_rb_cum: somar_opt(self.valor_rb_cum, other.valor_rb_cum),
        }
    }
}

// https://doc.rust-lang.org/std/ops/trait.AddAssign.html
/// Executa a operação +=
impl AddAssign for Valores {
    fn add_assign(&mut self, other: Self) {
        *self = *self + other;
    }
}

// Multiplying Struct (Valores) by scalars (Decimal) as in linear algebra
impl Mul<Decimal> for Valores {
    type Output = Self;
    fn mul(self, value: Decimal) -> Self {
        Self {
            valor_item: self.valor_item.map(|v| v * value),
            valor_bc: self.valor_bc.map(|v| v * value),
            valor_rbnc_trib: self.valor_rbnc_trib.map(|v| v * value),
            valor_rbnc_ntrib: self.valor_rbnc_ntrib.map(|v| v * value),
            valor_rbnc_exp: self.valor_rbnc_exp.map(|v| v * value),
            valor_rb_cum: self.valor_rb_cum.map(|v| v * value),
        }
    }
}

impl Valores {
    /// Cria uma nova instância de Valores.
    ///
    /// Argumentos `None` permanecem ausentes, assim como os campos de rateio.
    pub fn new(valor_item: Option<Decimal>, valor_bc: Option<Decimal>) -> Self {
        Self {
            valor_item,
            valor_bc,
            ..Self::default()
        }
    }

    /// Calcula a Receita Bruta Não Cumulativa (soma das parcelas)
    #[inline]
    pub fn rec_bruta_nao_cumulativa(&self) -> Option<Decimal> {
        somar_opt(
            somar_opt(self.valor_rbnc_trib, self.valor_rbnc_ntrib),
            self.valor_rbnc_exp,
        )
    }

    /// Calcula Receita Bruta Cumulativa por diferença.
    ///
    /// Receita Bruta Total = Receita Bruta Cumulativa + Receita Bruta Não Cumulativa ->
    /// Receita Bruta Cumulativa = Receita Bruta Total - Receita Bruta Não Cumulativa
    ///
    /// Fórmula: RB Cumulativa = Valor BC (Total) - RB Não Cumulativa Total
    /// Retorna `None` sem base de cálculo ou se não houver parcela cumulativa
    /// (diferença negativa ou menor que a tolerância de erro).
    pub fn calcular_rb_cumulativa(&self) -> Option<Decimal> {
        let cumulativa = self.valor_bc? - self.rec_bruta_nao_cumulativa().unwrap_or_default();

        (cumulativa >= dec!(0.10)).then_some(cumulativa)
    }

    /// Auxiliar para retornar todos os campos como um array.
    /// Útil para operações em lote (somas, comparações, etc) sem alocar memória no Heap.
    #[inline]
    pub fn as_array(&self) -> [Option<Decimal>; 6] {
        [
            self.valor_item,
            self.valor_bc,
            self.valor_rbnc_trib,
            self.valor_rbnc_ntrib,
            self.valor_rbnc_exp,
            self.valor_rb_cum,
        ]
    }

    /// Compara se todos os campos são aproximadamente iguais a outro objeto.
    ///
    /// Comparação otimizada sem alocação de Vec.
    ///
    /// # Parameters
    /// - `other`: o outro objeto do qual você está comparando
    /// - `delta`: a tolerância de erro permitida
    ///
    /// # Returns
    /// `true` se os valores forem aproximadamente iguais, `false` caso contrário
    pub fn aproximadamente_iguais(&self, other: &Self, delta: Decimal) -> bool {
        self.as_array()
            .iter()
            .zip(other.as_array())
            // Uso de all: O método all do iterador é "curto-circuito".
            // Se o primeiro campo já for diferente além do delta, ele para a execução ali mesmo, sendo muito eficiente.
            .all(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => (a - b).abs() <= delta,
                (a, b) => a == &b,
            })
    }

    /// Retorna uma referência mutável para o campo correspondente ao tipo de rateio.
    pub fn obter_campo_de_rateio_mut(&mut self, rateio: TipoDeRateio) -> &mut Option<Decimal> {
        match rateio {
            TipoDeRateio::RecBrutaNCumTribMercInterno => &mut self.valor_rbnc_trib,
            TipoDeRateio::RecBrutaNCumNTribMercInterno => &mut self.valor_rbnc_ntrib,
            TipoDeRateio::RecBrutaNCumDeExportacao => &mut self.valor_rbnc_exp,
            TipoDeRateio::RecBrutaCumulativa => &mut self.valor_rb_cum,
        }
    }

    /// Distribui os valores de acordo com o rateio usando CodigoDoCredito
    pub fn distribuir_conforme_rateio(
        &mut self,
        cod: Option<CodigoDoCredito>,
        valor_opt: Option<Decimal>,
    ) {
        if let (Some(codigo_do_credito), Some(valor)) = (cod, valor_opt) {
            *self.obter_campo_de_rateio_mut(codigo_do_credito.rateio) = Some(valor);
        }
    }
}

/// Análise dos Créditos
#[derive(Debug, Default, PartialEq, PartialOrd, Clone, Serialize, Deserialize, Tabled)]
pub struct AnaliseDosCreditos {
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
        rename = "Tipo de Operação",
        serialize_with = "TipoDeOperacao::serialize_agrupado"
    )]
    #[tabled(rename = "Tipo de Operação", display = "display_value")]
    pub tipo_de_operacao: Option<TipoDeOperacao>,

    #[serde(
        rename = "Tipo de Crédito",
        serialize_with = "serialize_tipo_de_credito"
    )]
    #[tabled(rename = "Tipo de Crédito", display = "display_value")]
    pub tipo_de_credito: Option<TipoDeCredito>,

    #[serde(rename = "CST", serialize_with = "serialize_cst")]
    #[tabled(rename = "CST", display = "display_cst")]
    pub cst: Option<CodigoSituacaoTributaria>,

    #[serde(
        rename = "Alíquota de PIS/PASEP",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "Alíquota PIS/PASEP", display = "display_aliquota")]
    pub aliq_pis: Option<Decimal>,

    #[serde(
        rename = "Alíquota de COFINS",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "Alíquota COFINS", display = "display_aliquota")]
    pub aliq_cofins: Option<Decimal>,

    #[serde(
        rename = "Natureza da Base de Cálculo dos Créditos",
        serialize_with = "serialize_natureza_opt"
    )]
    #[tabled(
        rename = "Natureza da Base de Cálculo dos Créditos",
        display = "display_natureza"
    )]
    pub natureza_bc: Option<NaturezaBaseCalculo>,

    #[serde(
        rename = "Base de Cálculo",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "Base de Cálculo", display = "display_decimal")]
    pub valor_bc: Option<Decimal>,

    #[serde(
        rename = "Crédito vinculado à Receita Bruta Não Cumulativa: Tributada",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "RBNC_Trib", display = "display_decimal")]
    pub valor_rbnc_trib: Option<Decimal>,

    #[serde(
        rename = "Crédito vinculado à Receita Bruta Não Cumulativa: Não Tributada",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "RBNC_NTrib", display = "display_decimal")]
    pub valor_rbnc_ntrib: Option<Decimal>,

    #[serde(
        rename = "Crédito vinculado à Receita Bruta Não Cumulativa: de Exportação",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "RBNC_Exp", display = "display_decimal")]
    pub valor_rbnc_exp: Option<Decimal>,

    #[serde(
        rename = "Crédito vinculado à Receita Bruta Cumulativa",
        serialize_with = "serialize_option_decimal"
    )]
    #[tabled(rename = "RB_Cum", display = "display_decimal")]
    pub valor_rb_cum: Option<Decimal>,
}

impl ExcelExtension for AnaliseDosCreditos {
    fn row_style(&self) -> RowStyle {
        match self.natureza_bc {
            // "Soma" - Intervalo 101 a 199 ou 300
            // Utiliza o método auxiliar para o range 101..=199 e verifica o 300 explicitamente
            Some(n) if (n.eh_soma_de_bc() || n == BaseSomaValorTotal) => RowStyle::Soma,

            // "Crédito Disponível após Descontos" (221 | 225)
            Some(CreditoAposDescontosPis | CreditoAposDescontosCofins) => RowStyle::Desconto,

            // "Saldo de Crédito Passível de Desconto ou Ressarcimento" (301 | 305)
            Some(SaldoDisponivelPis | SaldoDisponivelCofins) => RowStyle::Saldo,

            // Caso padrão (Naturezas de operação 01..18, ajustes, outros ou None)
            _ => RowStyle::Default,
        }
    }
}

fn serialize_tipo_de_credito<S>(
    tipo_opt: &Option<TipoDeCredito>,
    serializer: S,
) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    tipo_opt
        .filter(|tipo| (1..100).contains(&tipo.code())) // Filtra apenas códigos válidos (01-99)
        //.map(|tipo| tipo.descricao_com_codigo()) // Transforma em String formatada
        .serialize(serializer) // Serializa o Option resultante (Some ou None)
}

pub fn display_natureza(nat_opt: &Option<NaturezaBaseCalculo>) -> String {
    nat_opt
        .map(|n| n.descricao_com_codigo())
        .unwrap_or_default()
}

pub fn display_aliquota(valor: &Option<Decimal>) -> String {
    match valor {
        Some(val) => format!("{}%", val.to_formatted_string(DECIMAL_ALIQ)),
        None => String::new(),
    }
}

// ==============================================================================
// Lógica Principal
// ==============================================================================

/// Rateio de créditos (registros "Detalhamento"): ATRIBUIÇÃO, não soma.
/// Na ordem global dos arquivos, o último valor atribuído a cada campo vence.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rateio {
    pub trib: Option<Decimal>,
    pub ntrib: Option<Decimal>,
    pub exp: Option<Decimal>,
    pub cum: Option<Decimal>,
}

impl Rateio {
    pub fn atribuir(&mut self, tipo: TipoDeRateio, valor: Decimal) {
        let campo = match tipo {
            TipoDeRateio::RecBrutaNCumTribMercInterno => &mut self.trib,
            TipoDeRateio::RecBrutaNCumNTribMercInterno => &mut self.ntrib,
            TipoDeRateio::RecBrutaNCumDeExportacao => &mut self.exp,
            TipoDeRateio::RecBrutaCumulativa => &mut self.cum,
        };
        *campo = Some(valor);
    }

    /// `outro` é POSTERIOR: seus campos atribuídos prevalecem.
    pub fn sobrepor(&mut self, outro: Rateio) {
        if outro.trib.is_some() {
            self.trib = outro.trib;
        }
        if outro.ntrib.is_some() {
            self.ntrib = outro.ntrib;
        }
        if outro.exp.is_some() {
            self.exp = outro.exp;
        }
        if outro.cum.is_some() {
            self.cum = outro.cum;
        }
    }

    pub fn aplicar(&self, valores: &mut Valores) {
        valores.valor_rbnc_trib = self.trib.or(valores.valor_rbnc_trib);
        valores.valor_rbnc_ntrib = self.ntrib.or(valores.valor_rbnc_ntrib);
        valores.valor_rbnc_exp = self.exp.or(valores.valor_rbnc_exp);
        valores.valor_rb_cum = self.cum.or(valores.valor_rb_cum);
    }
}

/// Contribuição de um conjunto de linhas (ex.: um arquivo EFD) para a
/// consolidação da Natureza da Base de Cálculo. Tudo é ADITIVO, exceto
/// `rateio` (último vence): veja `mesclar`.
#[derive(Debug, Default, Clone)]
pub struct AcumuladoNatureza {
    pub base: HashMap<Chaves, Valores>,
    pub rateio: HashMap<Chaves, Rateio>,
    pub ajustes: HashMap<Chaves, Valores>,
    pub descontos: HashMap<Chaves, Valores>,
}

impl AcumuladoNatureza {
    /// Funde `outro`, que deve ser POSTERIOR na ordem global dos arquivos
    /// (cnpj, ano, mês, ordem de descoberta).
    pub fn mesclar(&mut self, outro: AcumuladoNatureza) {
        for (k, v) in outro.base {
            *self.base.entry(k).or_default() += v;
        }
        for (k, r) in outro.rateio {
            self.rateio.entry(k).or_default().sobrepor(r);
        }
        for (k, v) in outro.ajustes {
            *self.ajustes.entry(k).or_default() += v;
        }
        for (k, v) in outro.descontos {
            *self.descontos.entry(k).or_default() += v;
        }
    }
}

fn acumular_rateio(linhas: &[DocsFiscais]) -> HashMap<Chaves, Rateio> {
    let mut mapa: HashMap<Chaves, Rateio> = HashMap::new();

    for linha in linhas
        .iter()
        .filter(|&linha| linha.tipo_de_operacao == Some(TipoDeOperacao::Detalhamento))
    {
        let chaves = Chaves {
            cnpj_base: linha.get_cnpj_base(),
            ano: linha.ano,
            trimestre: linha.trimestre,
            mes: linha.mes,
            tipo_de_operacao: Some(TipoDeOperacao::Entrada), // atualizar valor: Entrada
            tipo_de_credito: linha.tipo_de_credito,
            cst: linha.cst,
            cfop: linha.cfop, // None
            aliq_pis: linha.aliq_pis,
            aliq_cofins: linha.aliq_cofins,
            natureza_bc: linha.natureza_bc,
        };

        if let (Some(codigo_do_credito), Some(valor)) = (linha.cod_credito, linha.valor_bc) {
            mapa.entry(chaves)
                .or_default()
                .atribuir(codigo_do_credito.rateio, valor);
        }
    }

    mapa
}

/// Parcela por arquivo da consolidação (somas por chave; ver `AcumuladoNatureza`).
pub fn acumular_natureza(linhas: &[DocsFiscais]) -> AcumuladoNatureza {
    AcumuladoNatureza {
        base: consolidar_registros(
            linhas,
            |line| line.entrada_de_credito() || line.saida_de_receita_bruta(),
            obter_chaves_valores,
        ),
        rateio: acumular_rateio(linhas),
        ajustes: distribuir_ajustes_rateados(linhas),
        descontos: distribuir_descontos_rateados(linhas),
    }
}

pub fn consolidar_natureza_da_base_de_calculo(
    config: &AppConfig,
    linhas: &[DocsFiscais],
) -> EFDResult<(Option<String>, Option<String>, Vec<AnaliseDosCreditos>)> {
    finalizar_natureza(config, acumular_natureza(linhas))
}

/// Etapas derivadas (rateio, créditos apurados, somas, saldos, tabelas)
/// a partir do acumulador (de um arquivo ou fundido de vários).
pub fn finalizar_natureza(
    config: &AppConfig,
    acumulado: AcumuladoNatureza,
) -> EFDResult<(Option<String>, Option<String>, Vec<AnaliseDosCreditos>)> {
    let AcumuladoNatureza {
        base: chaves_consolidadas,
        rateio,
        ajustes,
        descontos,
    } = acumulado;

    // Pré-alocação heurística: nenhum grupo terá mais de ~60% dos dados.
    let capacity = chaves_consolidadas.len() / 2 + 1;

    let mut receita_bruta = HashMap::with_capacity(capacity); //  1 <= CST <= 49
    let mut base_creditos = HashMap::with_capacity(capacity); // 50 <= CST <= 66

    // Separação de categorias (move as chaves, sem clonar).
    for (k, v) in chaves_consolidadas {
        if k.cst.eh_receita_bruta(config.excluir_cst_49) {
            receita_bruta.insert(k, v);
        } else if k.cst.eh_base_de_credito() {
            base_creditos.insert(k, v);
        }
    }

    // Rateio dos créditos: só atinge chaves já existentes em base_creditos.
    for (chaves, r) in &rateio {
        if let Some(valores) = base_creditos.get_mut(chaves) {
            r.aplicar(valores);
        }
    }

    let informacoes_de_receita_bruta = apurar_receita_bruta(&receita_bruta)?;
    let tabela_da_receita_bruta = gerar_tabela_rec(&informacoes_de_receita_bruta);

    let bcparcial = somar_base_de_calculo_valor_parcial(&base_creditos);
    base_creditos.extend(bcparcial);
    base_creditos.extend(ajustes);
    base_creditos.extend(descontos);

    // Cálculos em cadeia
    base_creditos.extend(apurar_credito_das_contribuicoes(&base_creditos));
    base_creditos.extend(calcular_credito_apos_ajustes(&base_creditos));
    base_creditos.extend(calcular_credito_apos_descontos(&base_creditos));
    base_creditos.extend(somar_base_de_calculo_valor_total(&base_creditos));
    base_creditos.extend(calcular_saldo_de_credito_passivel_de_ressarcimento(
        &base_creditos,
    ));

    // Somas trimestrais apenas para os CNPJs com múltiplos períodos
    let cnpjs_multiplos = cnpjs_com_periodo_multiplo(&base_creditos);
    if !cnpjs_multiplos.is_empty() {
        realizar_somas_trimestrais_por_cnpj(&mut base_creditos, &cnpjs_multiplos);
    }

    let base_creditos_ordenado: Vec<(Chaves, Valores)> = ordenar(base_creditos);
    let base_creditos_estruturado: Vec<AnaliseDosCreditos> = get_analises(&base_creditos_ordenado);
    let tabela_de_base_creditos = gerar_tabela_nat(&base_creditos_estruturado);

    Ok((
        tabela_de_base_creditos,
        tabela_da_receita_bruta,
        base_creditos_estruturado,
    ))
}

// Funções de geração de tabela
fn gerar_tabela_rec<T>(lines: &[T]) -> Option<String>
where
    T: Tabled,
{
    if lines.is_empty() {
        return None;
    }

    // O limit define até qual coluna aplicaremos o alinhamento central
    let limit = 4;

    Some(
        Table::new(lines)
            .with(Modify::new(Columns::new(..limit)).with(Alignment::center()))
            .with(Modify::new(Columns::one(limit)).with(Alignment::left()))
            .with(Modify::new(Columns::new(limit + 1..)).with(Alignment::right()))
            .with(Modify::new(Rows::first()).with(Alignment::center()))
            .with(Style::rounded())
            .to_string(),
    )
}

fn gerar_tabela_nat<T>(lines: &[T]) -> Option<String>
where
    T: Tabled,
{
    if lines.is_empty() {
        return None;
    }

    // O limit define qual coluna aplicaremos o alinhamento à esquerda
    let limit = 9;

    Some(
        Table::new(lines)
            .with(Modify::new(Segment::all()).with(Alignment::center()))
            .with(Modify::new(Columns::one(limit)).with(Alignment::left()))
            .with(Modify::new(Columns::new(limit + 1..)).with(Alignment::right()))
            .with(Modify::new(Rows::first()).with(Alignment::center()))
            .with(Style::rounded())
            //.with(Modify::new(Rows::one(0)).with(Format::new(|s| s.blue().to_string())))
            //.with(Modify::new(Rows::new(..)).with(Format::new(|s| s.blue().to_string())))
            .to_string(),
    )
}

pub fn obter_chaves_valores(linha: &DocsFiscais) -> (Chaves, Valores) {
    // Informações de CFOP serão utilizadas na segregação da Receita Bruta.
    // Informações de CFOP não serão utilizadas na discriminação da
    // Natureza da Base de Cálculo dos Créditos.
    let cfop = if linha.cst_de_credito() {
        None // Remover informações de CFOP
    } else {
        linha.cfop
    };

    let chaves = Chaves {
        //path: linha.arquivo_efd.to_compact_string(),
        cnpj_base: linha.get_cnpj_base(),
        ano: linha.ano,
        trimestre: linha.trimestre,
        mes: linha.mes,
        tipo_de_operacao: linha.tipo_de_operacao,
        tipo_de_credito: linha.tipo_de_credito,
        cst: linha.cst,
        cfop,
        aliq_pis: linha.aliq_pis,
        aliq_cofins: linha.aliq_cofins,
        natureza_bc: linha.natureza_bc,
    };

    let valores = Valores::new(linha.valor_item, linha.valor_bc);

    (chaves, valores)
}

/// Distribuir valores de Ajustes rateados nas colunas correspondentes: Trib, NTrib e Exportação.
fn distribuir_ajustes_rateados(linhas: &[DocsFiscais]) -> HashMap<Chaves, Valores> {
    consolidar_registros(
        linhas,
        |linha| linha.tipo_de_operacao.is_some_and(|t| t.is_ajuste()),
        |linha| {
            // Tipo de Operação, 3: "Ajuste de Acréscimo", 4: "Ajuste de Redução"
            let tributo = Tributo::from_registro(&linha.registro).or_else(|| {
                match (linha.aliq_pis.is_some(), linha.aliq_cofins.is_some()) {
                    (true, false) => Some(Tributo::Pis),
                    (false, true) => Some(Tributo::Cofins),
                    _ => {
                        log::warn!(
                            "Tributo indefinido para ajuste no registro {:?} (linha EFD {:?}).",
                            linha.registro,
                            linha.num_linha_efd
                        );
                        None
                    }
                }
            });

            // Obtém a NaturezaBaseCalculo
            let natureza_bc = linha
                .tipo_de_operacao
                .zip(tributo)
                .and_then(|(tipo, trib)| NaturezaBaseCalculo::from_ajustes(tipo, trib));

            let chaves = Chaves {
                //path: linha.arquivo_efd.to_compact_string(),
                cnpj_base: linha.get_cnpj_base(),
                ano: linha.ano,
                trimestre: linha.trimestre,
                mes: linha.mes,
                tipo_de_operacao: linha.tipo_de_operacao,
                tipo_de_credito: linha.tipo_de_credito,
                cst: linha.cst,
                cfop: linha.cfop,
                aliq_pis: linha.aliq_pis,
                aliq_cofins: linha.aliq_cofins,
                natureza_bc,
            };

            let mut valores = Valores::new(linha.valor_item, linha.valor_item);
            valores.distribuir_conforme_rateio(linha.cod_credito, linha.valor_item);

            (chaves, valores)
        },
    )
}

/// Distribuir valores de Descontos rateados nas colunas correspondentes: Trib, NTrib e Exportação.
/// Transmitir cod_credito (crédito com informação de rateio) para base_creditos.
///
/// 5: "Desconto da Contribuição Apurada no Próprio Período"
///
/// 6: "Desconto Efetuado em Período Posterior"
fn distribuir_descontos_rateados(linhas: &[DocsFiscais]) -> HashMap<Chaves, Valores> {
    consolidar_registros(
        linhas,
        |linha| linha.tipo_de_operacao.is_some_and(|t| t.is_desconto()),
        |linha| {
            // Tenta obter a natureza correta. Se o registro for inválido,
            // a linha será ignorada na consolidação (via filter_map implícito ou tratamento de Option).
            let natureza_bc = linha
                .tipo_de_operacao
                .and_then(|tipo| NaturezaBaseCalculo::from_tipo_de_operacao(tipo, &linha.registro));

            let chaves = Chaves {
                //path: linha.arquivo_efd.to_compact_string(),
                cnpj_base: linha.get_cnpj_base(),
                ano: linha.ano,
                trimestre: linha.trimestre,
                mes: linha.mes,
                tipo_de_operacao: linha.tipo_de_operacao,
                tipo_de_credito: linha.tipo_de_credito,
                cst: linha.cst,
                cfop: linha.cfop,
                aliq_pis: linha.aliq_pis,
                aliq_cofins: linha.aliq_cofins,
                natureza_bc,
            };

            let mut valores = Valores::new(linha.valor_item, linha.valor_item);
            valores.distribuir_conforme_rateio(linha.cod_credito, linha.valor_item);

            (chaves, valores)
        },
    )
}

fn somar_base_de_calculo_valor_parcial(
    base_creditos: &HashMap<Chaves, Valores>,
) -> HashMap<Chaves, Valores> {
    base_creditos
        .iter()
        .filter_map(|(chaves, &valores)| {
            // Mapeamento direto via método do Enum
            let natureza_soma = chaves.tipo_de_credito?.para_natureza_soma()?;

            let mut chaves_bc = chaves.clone();
            chaves_bc.cst = Some(SomaParcialDaBaseCalculo);
            chaves_bc.natureza_bc = Some(natureza_soma);

            let mut valores_soma = valores;
            valores_soma.valor_bc = valores.rec_bruta_nao_cumulativa();

            Some((chaves_bc, valores_soma))
        })
        .fold(HashMap::new(), somar_valores_por_chave)
}

/// Acumulador para `fold`: soma os `Valores` de chaves iguais.
fn somar_valores_por_chave(
    mut acc: HashMap<Chaves, Valores>,
    (chaves, valores): (Chaves, Valores),
) -> HashMap<Chaves, Valores> {
    *acc.entry(chaves).or_default() += valores;
    acc
}

// Assinatura alterada para retornar novo HashMap (Functional Style)
fn apurar_credito_das_contribuicoes(
    base_creditos: &HashMap<Chaves, Valores>,
) -> HashMap<Chaves, Valores> {
    base_creditos
        .iter()
        .filter(|(chaves, _)| {
            // Filtrar 'Base de Cálculo dos Créditos', valores entre 101 e 199.
            chaves.natureza_bc.eh_soma_de_bc()
        })
        .flat_map(|(chaves, &valores)| {
            // Configuração das regras para cada tributo (Tributo, Alíquota, NatBC, CST)
            let regras = [
                (
                    Tributo::Pis,
                    chaves.aliq_pis,
                    NaturezaBaseCalculo::CreditoApuradoPis,
                    CodigoSituacaoTributaria::CSTApuradoPIS,
                ),
                (
                    Tributo::Cofins,
                    chaves.aliq_cofins,
                    NaturezaBaseCalculo::CreditoApuradoCofins,
                    CodigoSituacaoTributaria::CSTApuradoCofins,
                ),
            ];

            regras
                .into_iter()
                .filter_map(move |(tributo, aliq_opt, nova_nat, novo_cst)| {
                    // Se a alíquota for None, o filter_map descarta esta iteração automaticamente
                    let aliquota = aliq_opt?;

                    // Lógica de construção da nova chave
                    let mut nova_chave = chaves.clone();
                    nova_chave.natureza_bc = Some(nova_nat);
                    nova_chave.cst = Some(novo_cst);

                    match tributo {
                        Tributo::Pis => nova_chave.aliq_cofins = None,
                        Tributo::Cofins => nova_chave.aliq_pis = None,
                    }

                    // Crédito Apurado no Período (PIS/PASEP)
                    // Crédito Apurado no Período (COFINS)
                    // Foi implementada a função de multiplicação (mul) entre Valores e Decimal.
                    let valor_apurado = valores * (aliquota / dec!(100.0));
                    Some((nova_chave, valor_apurado))
                })
        })
        .fold(HashMap::new(), somar_valores_por_chave)
}

fn calcular_credito_apos_ajustes(
    base_creditos: &HashMap<Chaves, Valores>,
) -> HashMap<Chaves, Valores> {
    base_creditos
        .iter()
        .filter_map(|(chaves, &valores)| {
            // Obtemos a natureza. Se for None, filtramos para fora.
            let natureza = chaves.natureza_bc?;

            // Usamos pattern matching para identificar se é PIS ou COFINS
            // e já definir os novos valores de CST e Natureza.
            let (novo_cst, nova_natureza) = if natureza.eh_ajuste_de_pis() {
                (CSTApuradoPIS, CreditoAposAjustesPis)
            } else if natureza.eh_ajuste_de_cofins() {
                (CSTApuradoCofins, CreditoAposAjustesCofins)
            } else {
                return None;
            };

            let chaves_bc = Chaves {
                aliq_pis: None,
                aliq_cofins: None,
                // Para fins de acumulação e ordenação foi escolhido TipoDeOperacao::AjusteReducao
                tipo_de_operacao: Some(TipoDeOperacao::AjusteReducao),
                cst: Some(novo_cst),
                natureza_bc: Some(nova_natureza),
                ..chaves.clone()
            };

            Some((chaves_bc, valores))
        })
        // Agrupamento (fold) permanece funcional e eficiente
        .fold(HashMap::new(), somar_valores_por_chave)
}

fn calcular_credito_apos_descontos(
    base_creditos: &HashMap<Chaves, Valores>,
) -> HashMap<Chaves, Valores> {
    base_creditos
        .iter()
        .filter_map(|(chaves, &valores)| {
            // 1. Extrai a natureza ou interrompe o fluxo
            let natureza = chaves.natureza_bc?;

            // 2. Mapeia a Natureza de origem para o par (CST, Nova Natureza)
            // Agrupamos aqui as regras de PIS (211, 51, 61) e COFINS (215, 55, 65)
            let (novo_cst, nova_natureza) = if natureza.eh_desconto_de_pis() {
                (CSTApuradoPIS, CreditoAposDescontosPis)
            } else if natureza.eh_desconto_de_cofins() {
                (CSTApuradoCofins, CreditoAposDescontosCofins)
            } else {
                return None;
            };

            // 3. Criação da nova chave usando a sintaxe de atualização de struct
            let nova_chave = Chaves {
                aliq_pis: None,
                aliq_cofins: None,
                // Para fins de acumulação e ordenação foi escolhido TipoDeOperacao::DescontoPosterior
                tipo_de_operacao: Some(TipoDeOperacao::DescontoPosterior),
                cst: Some(novo_cst),
                natureza_bc: Some(nova_natureza),
                ..chaves.clone()
            };

            Some((nova_chave, valores))
        })
        // 4. Agrega os resultados somando os valores para chaves idênticas
        .fold(HashMap::new(), somar_valores_por_chave)
}

fn somar_base_de_calculo_valor_total(
    base_creditos: &HashMap<Chaves, Valores>,
) -> HashMap<Chaves, Valores> {
    base_creditos
        .iter()
        .filter(|(chaves, _)| chaves.natureza_bc.eh_soma_de_bc())
        .map(|(chaves, &valores)| {
            let bc_soma = Chaves {
                tipo_de_operacao: None,
                tipo_de_credito: None,
                aliq_pis: None,
                aliq_cofins: None,
                natureza_bc: Some(NaturezaBaseCalculo::BaseSomaValorTotal),
                ..chaves.clone()
            };

            (bc_soma, valores)
        })
        .fold(HashMap::new(), somar_valores_por_chave)
}

fn calcular_saldo_de_credito_passivel_de_ressarcimento(
    base_creditos: &HashMap<Chaves, Valores>,
) -> HashMap<Chaves, Valores> {
    base_creditos
        .iter()
        .filter_map(|(chaves, &valores)| match chaves.natureza_bc {
            Some(NaturezaBaseCalculo::CreditoAposDescontosPis) => {
                let k = Chaves {
                    tipo_de_operacao: None,
                    tipo_de_credito: None,
                    aliq_pis: None,
                    aliq_cofins: None,
                    natureza_bc: Some(NaturezaBaseCalculo::SaldoDisponivelPis),
                    ..chaves.clone()
                };
                Some((k, valores))
            }
            Some(NaturezaBaseCalculo::CreditoAposDescontosCofins) => {
                let k = Chaves {
                    tipo_de_operacao: None,
                    tipo_de_credito: None,
                    aliq_pis: None,
                    aliq_cofins: None,
                    natureza_bc: Some(NaturezaBaseCalculo::SaldoDisponivelCofins),
                    ..chaves.clone()
                };
                Some((k, valores))
            }
            _ => None,
        })
        .fold(HashMap::new(), somar_valores_por_chave)
}

// Em TipoDeCredito desejo que None (representa soma de valores totais) fique por último na ordenacao.
// O tipo Option implementa Ord de forma que None é sempre o menor valor (None < Some).
// Na função ordenar, alteramos a chave de ordenação para que o None (totais) seja tratado
// como o maior valor possível, forçando-o a ir para o final.
// Assim, desejo "empurrar" None para o final da ordenação.
fn ordenar(hmap: HashMap<Chaves, Valores>) -> Vec<(Chaves, Valores)> {
    // transform hashmap to vec
    let mut vec_from_hash: Vec<(Chaves, Valores)> = hmap.into_iter().collect();

    // Tuplas implementam Ord até 12 elementos: o CFOP entra como segundo nível,
    // preservando a ordem lexicográfica do desempate.
    vec_from_hash.sort_unstable_by_key(|(chaves, _valores)| {
        (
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
                // LÓGICA DE ORDENAÇÃO CUSTOMIZADA:
                // 1. O booleano .is_none() retorna 'false' para Some e 'true' para None.
                // 2. No Sort, 'false' (0) vem antes de 'true' (1).
                // 3. Isso joga todos os None (totais) para baixo dos itens preenchidos.
                // Idiomático: Some primeiro, None por último
                chaves.tipo_de_credito.is_none(),
                chaves.tipo_de_credito, // Ordenação secundária pelo código (1, 2, 8...)
                // chaves.tipo_de_credito.map(|tipo| tipo.code()).unwrap_or(u16::MAX), // None vai para o final na ordenação
                chaves.tipo_de_operacao,
                // Prioriza a ordem lógica (Saídas -> Total Saídas -> Créditos -> Total Créditos)
                // chaves.cst.map(|c| c.get_ordem()),
                chaves.cst,
                //(chaves.cst.is_none(), 100),
                //(chaves.cst.is_some(), Reverse(chaves.cst)),
                //(Reverse(chaves.cst), chaves.natureza_bc <= Some(18)),
                chaves.natureza_bc,
                chaves.aliq_pis,
                chaves.aliq_cofins,
            ),
            chaves.cfop,
        )
    });

    // Remove CSTs fictícios (usando o Enum e Ord)
    vec_from_hash.par_iter_mut().for_each(|(chaves, _valores)| {
        // Estes CSTs fictícios foram adicionados com a finalidade de ordenação.
        // Ao final, remover valores temporários de CST.
        if let Some(cst) = chaves.cst
            && cst.deve_limpar_cst()
        {
            chaves.cst = None;
        }
    });

    vec_from_hash
}

fn get_analises(info_ordenada: &[(Chaves, Valores)]) -> Vec<AnaliseDosCreditos> {
    let mut lines: Vec<AnaliseDosCreditos> = Vec::with_capacity(info_ordenada.len());

    for (chaves, valores) in info_ordenada {
        let receita_bruta_cumulativa = valores.calcular_rb_cumulativa();

        let mut line = AnaliseDosCreditos {
            //path: chaves.path.clone(),
            cnpj_base: chaves.cnpj_base.clone(),
            ano: chaves.ano,
            trimestre: chaves.trimestre,
            mes: chaves.mes,
            tipo_de_operacao: chaves.tipo_de_operacao,
            tipo_de_credito: chaves.tipo_de_credito,
            cst: chaves.cst,
            aliq_pis: chaves.aliq_pis,
            aliq_cofins: chaves.aliq_cofins,
            natureza_bc: chaves.natureza_bc,
            valor_bc: valores.valor_bc,
            valor_rbnc_trib: valores.valor_rbnc_trib,
            valor_rbnc_ntrib: valores.valor_rbnc_ntrib,
            valor_rbnc_exp: valores.valor_rbnc_exp,
            valor_rb_cum: receita_bruta_cumulativa,
        };

        line.despise_small_values();

        lines.push(line);
    }

    lines
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//
//
// cargo test -- --help
// cargo test -- --nocapture
// cargo test -- --show-output

/// Run tests with:
/// cargo test -- --show-output analise_dos_creditos_tests
#[cfg(test)]
#[path = "../tests/analise_dos_creditos_tests.rs"]
mod analise_dos_creditos_tests;
