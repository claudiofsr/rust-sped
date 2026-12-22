use super::*; // Importa itens de info_new.rs / analyze_one_new.rs
use crate::{
    // Importa as definições do crate raiz necessárias
    RegistroFilho,
    RegistroPai,
    SpedContext,
    TipoDeCredito,
    impl_reg_methods,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::sync::Arc;

// ========================================================================
// MOCKS (Simulação de Registros)
// ========================================================================

// Mock do Contexto para evitar instanciar a estrutura pesada inteira
fn create_mock_context() -> SpedContext {
    SpedContext {
        arquivo_efd: Arc::from("teste.txt"),
        matriz_estabelecimento_cnpj: Arc::from("00000000000191"),
        matriz_estabelecimento_nome: Some(Arc::from("EMPRESA TESTE")),
        periodo_de_apuracao: NaiveDate::from_ymd_opt(2023, 1, 1),
        ..Default::default()
    }
}

// ------------------------------------------------------------------------
// MOCK PAI (Ex: Simula um Registro C100)
// ------------------------------------------------------------------------
#[derive(Debug)]
struct RegMockPai {
    /// Nível hierárquico
    pub nivel: u16,

    /// Organização do Arquivo da EFD Contribuições - Blocos e Registros
    pub bloco: char,

    /// Código de 4 caracteres do Registro
    pub registro: String,

    /// Número da linha do arquivo Sped EFD Contribuições
    pub line_number: usize,

    dt_doc: Option<NaiveDate>,
    cod_part: Option<String>,
    vl_icms: Option<Decimal>,
}

// Requisito do model.rs: Para ser um Registro, tem que ser SpedRecordTrait
impl_reg_methods!(RegMockPai);

// Implementa a interface de Pai usada pelo DocsBuilder
impl RegistroPai for RegMockPai {
    fn get_dt_emissao(&self) -> Option<NaiveDate> {
        self.dt_doc
    }
    fn get_cod_part(&self) -> Option<&str> {
        self.cod_part.as_deref()
    }
    fn get_valor_icms(&self) -> Option<Decimal> {
        self.vl_icms
    }
}

// ------------------------------------------------------------------------
// MOCK FILHO (Ex: Simula um Registro C170)
// ------------------------------------------------------------------------
#[derive(Debug)]
struct RegMockFilho {
    /// Nível hierárquico
    pub nivel: u16,

    /// Organização do Arquivo da EFD Contribuições - Blocos e Registros
    pub bloco: char,

    /// Código de 4 caracteres do Registro
    pub registro: String,

    /// Número da linha do arquivo Sped EFD Contribuições
    pub line_number: usize,

    num_item: Option<u16>,
    vl_item: Option<Decimal>,
    cst_pis: Option<CodigoSituacaoTributaria>,
    aliq_pis: Option<Decimal>,
    vl_pis: Option<Decimal>,
    // Campos para override (sobrescrever dados do pai)
    dt_emissao_override: Option<NaiveDate>,
    cod_part_override: Option<String>,
}

impl_reg_methods!(RegMockFilho);

// Implementa a interface de Filho usada pelo DocsBuilder
impl RegistroFilho for RegMockFilho {
    fn get_num_item(&self) -> Option<u16> {
        self.num_item
    }
    fn get_valor_item(&self) -> Option<Decimal> {
        self.vl_item
    }
    fn get_cst_pis(&self) -> Option<CodigoSituacaoTributaria> {
        self.cst_pis
    }
    fn get_aliq_pis(&self) -> Option<Decimal> {
        self.aliq_pis
    }
    fn get_valor_pis(&self) -> Option<Decimal> {
        self.vl_pis
    }

    // Teste de override/prevalência
    fn get_dt_emissao(&self) -> Option<NaiveDate> {
        self.dt_emissao_override
    }
    fn get_part_override(&self) -> Option<&str> {
        self.cod_part_override.as_deref()
    }
}

// ========================================================================
// TESTES: CorrelationManager
// ========================================================================

#[test]
fn test_correlation_manager_storage_and_retrieval() {
    let mut mgr = CorrelationManager::default();

    let cst = Some(CodigoSituacaoTributaria::CredVincExclRecTribMI);
    let vl_item = dec!(1000.00);
    let cfop = Some(1102);
    let nat_bc_cred = Some(8);
    let part = Some("PART_01");
    let cod_cta = Some("codigo123");
    let aliq_pis = Some(dec!(1.65));
    let val_pis = Some(dec!(16.50));
    let val_bc_pis = Some(dec!(800.2));

    let key = CorrelationKey { cst, vl_item };

    let corr_ctx = CorrelationCriteria {
        cod_item: None,
        cfop,
        nat_bc_cred,
        part,
        cod_cta,
        vl_bc: val_bc_pis,
    };

    // 1. Armazenar
    mgr.store(key, corr_ctx, aliq_pis, val_pis);

    let corr_ctx = CorrelationCriteria {
        cod_item: None,
        cfop: Some(1102),
        nat_bc_cred: Some(8),
        part: Some("PART_01"),
        cod_cta: Some("codigo123"),
        vl_bc: val_bc_pis,
    };

    // 2. Recuperação da Chave (Com Contexto)
    let result = mgr.resolve(
        Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        Some(vl_item),
        corr_ctx,
        None,
    );

    let value = CorrelationValue {
        aliq_pis: Some(dec!(1.65)),
        vl_pis: Some(dec!(16.50)),
    };

    assert!(
        result.is_some_and(|v| v == value),
        "Deve recuperar pela chave forte"
    );
}

#[test]
fn test_correlation_manager_partial_strong_key() {
    let mut mgr = CorrelationManager::default();

    let key = CorrelationKey {
        cst: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_item: dec!(100.0),
    };

    let corr_ctx = CorrelationCriteria {
        cod_item: None,
        cfop: Some(5405),
        nat_bc_cred: Some(8),
        part: None,
        cod_cta: None,
        vl_bc: None,
    };

    // Armazena apenas com CFOP, sem Participante
    mgr.store(key, corr_ctx, Some(dec!(1.0)), Some(dec!(1.0)));

    let corr_ctx = CorrelationCriteria {
        cod_item: None,
        cfop: Some(5405),
        nat_bc_cred: Some(8),
        part: Some("PART_X"),
        cod_cta: None,
        vl_bc: None,
    };

    // Tenta recuperar passando Participante (diferente da origem que era None)
    // A chave forte (StrongKey) exige igualdade exata nos Options.
    // Como (Some(CFOP), Some(Part)) != (Some(CFOP), None), a busca forte falha.
    // O sistema deve cair no Weak Cache (CST + Valor).
    let result = mgr.resolve(
        Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        Some(dec!(100.0)),
        corr_ctx,
        None,
    );

    assert!(result.is_some(), "Deve achar via fallback weak cache");
}

// ========================================================================
// TESTES: Builder & Herança (DocsBuilder)
// ========================================================================

#[test]
fn test_builder_inheritance_logic() {
    let ctx = create_mock_context();

    // Dados do Pai
    let pai = RegMockPai {
        nivel: 1,
        bloco: 'P',
        registro: "MOCK_PAI".to_string(),
        line_number: 20,

        dt_doc: NaiveDate::from_ymd_opt(2023, 5, 10),
        cod_part: Some("FORNECEDOR_A".to_string()),
        vl_icms: Some(dec!(100.00)),
    };

    // Dados do Filho (alguns campos vazios para forçar herança)
    let filho = RegMockFilho {
        nivel: 2,
        bloco: 'F',
        registro: "MOCK_FILHO".to_string(),
        line_number: 28,

        num_item: Some(1),
        vl_item: Some(dec!(1000.00)),
        cst_pis: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        aliq_pis: Some(dec!(1.65)),
        vl_pis: Some(dec!(16.50)),
        dt_emissao_override: None, // Deve herdar
        cod_part_override: None,   // Deve herdar
    };

    // DocsBuilder aceita referências genéricas que implementam as Traits
    // Não precisamos encapsular em SpedRecord::Generic aqui, pois o builder
    // trabalha diretamente com a lógica de negócio, não com o container do arquivo.
    let builder = DocsBuilder::from_child_and_parent(&ctx, &filho, Some(&pai), None);
    let doc = builder.build();

    assert_eq!(doc.data_emissao, pai.dt_doc, "Deve herdar data do Pai");

    // O nome do participante vem do mock context (que retorna default se não achar o CNPJ/Cod)
    // Mas testamos aqui se o código foi propagado internamente ou se a lógica do builder rodou.
    // Para testar o CNPJ exato, precisariamos adicionar o Participante no HashMap do MockContext.
    // Aqui validamos os valores numéricos que não dependem do Contexto:

    assert_eq!(
        doc.valor_icms,
        Some(dec!(100.00)),
        "Deve herdar ICMS do Pai"
    );
    assert_eq!(
        doc.valor_item,
        Some(dec!(1000.00)),
        "Deve manter valor do item do Filho"
    );
}

#[test]
fn test_builder_child_override() {
    let ctx = create_mock_context();

    let pai = RegMockPai {
        nivel: 1,
        bloco: 'P',
        registro: "MOCK_PAI".to_string(),
        line_number: 20,

        dt_doc: NaiveDate::from_ymd_opt(2023, 5, 10),
        cod_part: Some("FORNECEDOR_A".to_string()),
        vl_icms: None,
    };

    let filho = RegMockFilho {
        nivel: 2,
        bloco: 'F',
        registro: "MOCK_FILHO".to_string(),
        line_number: 30,

        num_item: Some(1),
        vl_item: Some(dec!(500.00)),
        cst_pis: None,
        aliq_pis: None,
        vl_pis: None,
        // Override! O filho tem dados próprios que devem vencer o pai
        dt_emissao_override: NaiveDate::from_ymd_opt(2023, 6, 1),
        cod_part_override: Some("FORNECEDOR_B".to_string()),
    };

    let builder = DocsBuilder::from_child_and_parent(&ctx, &filho, Some(&pai), None);
    let doc = builder.build();

    assert_eq!(
        doc.data_emissao, filho.dt_emissao_override,
        "Data do Filho deve prevalecer sobre o Pai"
    );

    // Verifica se o CNPJ/Código foi usado na estrutura final
    // No DocsBuilder, se o participante não está no HashMap do contexto,
    // ele tenta usar o código como CNPJ/CPF direto se tiver tamanho 14/11.
    // "FORNECEDOR_B" tem 12 chars, então vai cair no fallback ou ficar vazio dependendo da lógica exata.
    // Vamos verificar se o campo foi preenchido com algo diferente do pai.
    // (A lógica atual do seu código tenta fazer lookup no Contexto).

    // Para este teste ser útil, confirmamos apenas que a lógica de override foi chamada
    // Se tivéssemos populado o contexto, verificaríamos o nome.
}

// ========================================================================
// TESTES: Lógica de Negócio (Helpers)
// ========================================================================

#[test]
fn test_determinar_tipo_de_credito() {
    let ctx = &SpedContext::default();
    let mut builder = DocsBuilder::new(ctx, "C170", 100, None);

    // Caso 1: Importação (CFOP 3xxx)
    builder.doc.cst = Some(CodigoSituacaoTributaria::CredVincExclRecTribMI);
    builder.doc.aliq_pis = Some(dec!(1.65));
    builder.doc.aliq_cofins = Some(dec!(7.6));
    builder.doc.cod_credito = None;
    builder.doc.indicador_de_origem = Some(IndicadorDeOrigem::Importacao);

    let cred_imp = builder.calcular_tipo_de_credito();
    assert_eq!(cred_imp, Some(TipoDeCredito::Importacao));

    // Caso 2: Mercado Interno - Alíquota Básica
    builder.doc.indicador_de_origem = Some(IndicadorDeOrigem::MercadoInterno);

    let cred_basico = builder.calcular_tipo_de_credito();
    assert_eq!(cred_basico, Some(TipoDeCredito::AliquotaBasica));

    // Caso 3: Mercado Interno - Alíquota Diferenciada
    builder.doc.aliq_pis = Some(dec!(0.65));
    builder.doc.aliq_cofins = Some(dec!(3.0));
    builder.doc.indicador_de_origem = Some(IndicadorDeOrigem::MercadoInterno);

    let cred_dif = builder.calcular_tipo_de_credito();
    assert_eq!(cred_dif, Some(TipoDeCredito::AliquotasDiferenciadas));
}

#[test]
fn regressao_build_ctrl_credito_ignora_mesmo_mes_com_dt_ini_midmonth() {
    let cod: Option<crate::CodigoDoCredito> = "101".parse().ok();

    // Caso 1: 0000.dt_ini no meio do mês (15/01/2024) e 1100.per_apu_cred no mesmo mês (01/2024 -> 01/01/2024)
    let ctx_midmonth = SpedContext {
        periodo_de_apuracao: NaiveDate::from_ymd_opt(2024, 1, 15),
        ..create_mock_context()
    };
    let mesmo_mes_midmonth = mappers::build_ctrl_credito(
        10,
        "1100",
        Some(dec!(50.00)),
        cod,
        NaiveDate::from_ymd_opt(2024, 1, 1),
        &ctx_midmonth,
    );
    assert!(
        mesmo_mes_midmonth.is_none(),
        "Crédito do mesmo mês/ano não deve virar DescontoPosterior mesmo com dt_ini != dia 01"
    );

    // Caso 2: 0000.dt_ini no dia 01 (01/01/2024) e 1500.per_apu_cred no mesmo mês (01/2024)
    let ctx_dia_1 = SpedContext {
        periodo_de_apuracao: NaiveDate::from_ymd_opt(2024, 1, 1),
        ..create_mock_context()
    };
    let mesmo_mes_dia_1 = mappers::build_ctrl_credito(
        11,
        "1500",
        Some(dec!(50.00)),
        cod,
        NaiveDate::from_ymd_opt(2024, 1, 1),
        &ctx_dia_1,
    );
    assert!(mesmo_mes_dia_1.is_none());

    // Caso 3: período de origem anterior (12/2023) deve ser aceito e gerar desconto + mensagem
    let (doc, msg) = mappers::build_ctrl_credito(
        12,
        "1100",
        Some(dec!(50.00)),
        cod,
        NaiveDate::from_ymd_opt(2023, 12, 1),
        &ctx_midmonth,
    )
    .expect("Crédito de mês anterior deve gerar documento e mensagem");

    assert_eq!(doc.valor_item, Some(dec!(-50.00)));
    assert_eq!(doc.ano, Some(2023));
    assert_eq!(doc.mes, Some(crate::MesesDoAno::Dezembro));
    assert_eq!(
        doc.tipo_de_operacao,
        Some(TipoDeOperacao::DescontoPosterior)
    );
    assert!(msg.contains("01/2024") && msg.contains("12/2023"));
}

#[test]
fn regressao_c880_herda_dt_doc_do_pai_c860() {
    let ctx = create_mock_context(); // periodo_de_apuracao = 2023-01-01

    let c860 = RegistroC860 {
        nivel: 3,
        bloco: 'C',
        registro: "C860".into(),
        line_number: 20,
        cod_mod: Some("59".into()),
        nr_sat: Some("000000001".into()),
        dt_doc: NaiveDate::from_ymd_opt(2024, 3, 15),
        doc_ini: Some("1".into()),
        doc_fim: Some("10".into()),
    };
    let c880 = RegistroC880 {
        nivel: 4,
        bloco: 'C',
        registro: "C880".into(),
        line_number: 21,
        cod_item: None,
        cfop: Some(5102),
        vl_item: Some(dec!(100.00)),
        vl_desc: None,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(1.65)),
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(7.60)),
        cod_cta: None,
    };

    // Com C860 presente: herda dt_doc = 15/03/2024
    let mut docs = Vec::new();
    BlocoCExtractor::default().process(
        &[BlocoC::RC860(c860), BlocoC::RC880(c880.clone())],
        &ctx,
        &mut docs,
    );
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].registro.as_ref(), "C880");
    assert_eq!(docs[0].data_emissao, NaiveDate::from_ymd_opt(2024, 3, 15));

    // C880 isolado (sem C860): mantém o registro usando o período de apuração como fallback
    let mut docs_isolado = Vec::new();
    BlocoCExtractor::default().process(&[BlocoC::RC880(c880)], &ctx, &mut docs_isolado);
    assert_eq!(docs_isolado.len(), 1);
    assert_eq!(docs_isolado[0].data_emissao, ctx.periodo_de_apuracao);
}

#[test]
fn regressao_credit_correlation_manager_pareamento_e_falhas_multiplas() {
    let cod: Option<crate::CodigoDoCredito> = "101".parse().ok();
    let criteria = CreditCriteria::new(
        Some(1),
        Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        Some(dec!(100.00)),
    );

    // Caso 1: sem M105 no cache, dois M505 devem ambos registrar falha (nunca casar no COFINS-only)
    let mut mgr_sem_pis = CreditCorrelationManager::default();
    let mut msgs = Vec::new();
    assert!(
        mgr_sem_pis
            .resolve(cod, Some(dec!(7.60)), criteria, &mut msgs)
            .is_none()
    );
    assert!(
        mgr_sem_pis
            .resolve(cod, Some(dec!(7.60)), criteria, &mut msgs)
            .is_none()
    );
    assert!(mgr_sem_pis.correlacao_inexistente);
    assert_eq!(msgs.len(), 2);

    // Caso 2: dois M105 no mesmo cod_cred devem parear 1-para-1 com dois M505 (nenhum fica "N/D")
    let mut mgr_multi = CreditCorrelationManager::default();
    mgr_multi.store(cod, Some(dec!(1.65)), criteria);
    mgr_multi.store(cod, Some(dec!(1.65)), criteria);
    let mut msgs_multi = Vec::new();
    assert_eq!(
        mgr_multi.resolve(cod, Some(dec!(7.60)), criteria, &mut msgs_multi),
        Some(dec!(1.65))
    );
    assert_eq!(
        mgr_multi.resolve(cod, Some(dec!(7.60)), criteria, &mut msgs_multi),
        Some(dec!(1.65))
    );
    assert!(!mgr_multi.correlacao_inexistente);
    assert!(!mgr_multi.generate_report().contains("N/D"));

    // Caso 3: 1 M105 e 2 M505 com mesmo cod_cred reutiliza a alíquota de PIS sem falso erro
    let mut mgr_um_para_dois = CreditCorrelationManager::default();
    mgr_um_para_dois.store(cod, Some(dec!(1.65)), criteria);
    let mut msgs_um_para_dois = Vec::new();
    assert_eq!(
        mgr_um_para_dois.resolve(cod, Some(dec!(7.60)), criteria, &mut msgs_um_para_dois),
        Some(dec!(1.65))
    );
    assert_eq!(
        mgr_um_para_dois.resolve(cod, Some(dec!(7.60)), criteria, &mut msgs_um_para_dois),
        Some(dec!(1.65))
    );
    assert!(!mgr_um_para_dois.correlacao_inexistente);
}

#[test]
fn regressao_mapeamentos_impl_filho_blocos_c_e_d() {
    let mut ctx = create_mock_context();
    ctx.contabil
        .insert(Arc::from("CTA_NFCE"), Arc::from("CONTA NFCE FICTICIA"));
    ctx.contabil
        .insert(Arc::from("CTA_ECF"), Arc::from("CONTA ECF FICTICIA"));
    ctx.contabil
        .insert(Arc::from("CTA_A"), Arc::from("CONTA A"));
    ctx.contabil
        .insert(Arc::from("CTA_B"), Arc::from("CONTA B"));
    ctx.contabil
        .insert(Arc::from("CTA_SAT"), Arc::from("CONTA SAT FICTICIA"));
    ctx.produtos.insert(
        Arc::from("ITEM_SAT"),
        Registro0200 {
            nivel: 3,
            bloco: '0',
            registro: "0200".into(),
            line_number: 5,
            cod_item: Some("ITEM_SAT".into()),
            descr_item: Some("PRODUTO SAT FICTICIO".into()),
            cod_barra: None,
            cod_ant_item: None,
            unid_inv: None,
            tipo_item: Some(crate::TipoDoItem::MercadoriaParaRevenda),
            cod_ncm: Some("12345678".into()),
            ex_ipi: None,
            cod_gen: None,
            cod_lst: None,
            aliq_icms: None,
        },
    );

    // 1. C175: cod_cta preenchido
    let c175 = RegistroC175 {
        nivel: 4,
        bloco: 'C',
        registro: "C175".into(),
        line_number: 10,
        cfop: Some(5102),
        vl_opr: Some(dec!(100.00)),
        vl_desc: None,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_bc_pis: Some(dec!(100.00)),
        aliq_pis: Some(dec!(1.65)),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(1.65)),
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_bc_cofins: Some(dec!(100.00)),
        aliq_cofins: Some(dec!(7.60)),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(7.60)),
        cod_cta: Some("CTA_NFCE".into()),
        info_compl: None,
    };
    let doc_c175 = DocsBuilder::from_child(&ctx, &c175, None).build();
    assert_eq!(
        doc_c175.nome_da_conta.as_deref(),
        Some("CONTA NFCE FICTICIA")
    );

    // 2. D350: dt_doc, cod_mod e cod_cta preenchidos
    let d350 = RegistroD350 {
        nivel: 3,
        bloco: 'D',
        registro: "D350".into(),
        line_number: 20,
        cod_mod: Some("2D".into()),
        ecf_mod: None,
        ecf_fab: None,
        dt_doc: NaiveDate::from_ymd_opt(2024, 4, 20),
        cro: None,
        crz: None,
        num_coo_fin: None,
        gt_fin: None,
        vl_brt: Some(dec!(200.00)),
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_bc_pis: Some(dec!(200.00)),
        aliq_pis: Some(dec!(1.65)),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(3.30)),
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_bc_cofins: Some(dec!(200.00)),
        aliq_cofins: Some(dec!(7.60)),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(15.20)),
        cod_cta: Some("CTA_ECF".into()),
    };
    let doc_d350 = DocsBuilder::from_child(&ctx, &d350, None).build();
    assert_eq!(doc_d350.data_emissao, NaiveDate::from_ymd_opt(2024, 4, 20));
    assert_eq!(doc_d350.modelo_doc_fiscal.as_deref(), Some("2D"));
    assert_eq!(
        doc_d350.nome_da_conta.as_deref(),
        Some("CONTA ECF FICTICIA")
    );

    // 3. C481/C485: cod_cta desempata dois itens de mesmo valor no CorrelationManager
    let c405 = RegistroC405 {
        nivel: 4,
        bloco: 'C',
        registro: "C405".into(),
        line_number: 30,
        dt_doc: NaiveDate::from_ymd_opt(2024, 5, 10),
        cro: None,
        crz: None,
        num_coo_fin: None,
        gt_fin: None,
        vl_brt: Some(dec!(200.00)),
    };
    let c481_a = RegistroC481 {
        nivel: 5,
        bloco: 'C',
        registro: "C481".into(),
        line_number: 31,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        vl_item: Some(dec!(100.00)),
        vl_bc_pis: Some(dec!(100.00)),
        aliq_pis: Some(dec!(1.00)),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(1.00)),
        cod_item: None,
        cod_cta: Some("CTA_A".into()),
    };
    let c481_b = RegistroC481 {
        line_number: 32,
        aliq_pis: Some(dec!(2.00)),
        vl_pis: Some(dec!(2.00)),
        cod_cta: Some("CTA_B".into()),
        ..c481_a.clone()
    };
    let c485_b = RegistroC485 {
        nivel: 5,
        bloco: 'C',
        registro: "C485".into(),
        line_number: 33,
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        vl_item: Some(dec!(100.00)),
        vl_bc_cofins: Some(dec!(100.00)),
        aliq_cofins: Some(dec!(9.20)),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(9.20)),
        cod_item: None,
        cod_cta: Some("CTA_B".into()),
    };
    let mut docs_c485 = Vec::new();
    BlocoCExtractor::default().process(
        &[
            BlocoC::RC405(c405),
            BlocoC::RC481(c481_a),
            BlocoC::RC481(c481_b),
            BlocoC::RC485(c485_b),
        ],
        &ctx,
        &mut docs_c485,
    );
    assert_eq!(docs_c485.len(), 1);
    assert_eq!(docs_c485[0].aliq_pis, Some(dec!(2.00)));
    assert_eq!(docs_c485[0].nome_da_conta.as_deref(), Some("CONTA B"));

    // 4. D501/D505: nat_bc_cred e vl_bc_pis desempatam e preenchem natureza_bc
    let d500 = RegistroD500 {
        nivel: 3,
        bloco: 'D',
        registro: "D500".into(),
        line_number: 40,
        ind_oper: Some("0".into()),
        ind_emit: Some("1".into()),
        cod_part: None,
        cod_mod: Some("22".into()),
        cod_sit: Some("00".into()),
        ser: None,
        sub: None,
        num_doc: Some(1),
        dt_doc: NaiveDate::from_ymd_opt(2024, 5, 1),
        dt_a_p: NaiveDate::from_ymd_opt(2024, 5, 1),
        vl_doc: Some(dec!(200.00)),
        vl_desc: None,
        vl_serv: None,
        vl_serv_nt: None,
        vl_terc: None,
        vl_da: None,
        vl_bc_icms: None,
        vl_icms: None,
        cod_inf: None,
        vl_pis: None,
        vl_cofins: None,
    };
    let d501_a = RegistroD501 {
        nivel: 4,
        bloco: 'D',
        registro: "D501".into(),
        line_number: 41,
        cst_pis: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        vl_item: Some(dec!(100.00)),
        nat_bc_cred: Some(13),
        vl_bc_pis: Some(dec!(80.00)),
        aliq_pis: Some(dec!(1.10)),
        vl_pis: Some(dec!(0.88)),
        cod_cta: None,
    };
    let d501_b = RegistroD501 {
        line_number: 42,
        nat_bc_cred: Some(3),
        vl_bc_pis: Some(dec!(100.00)),
        aliq_pis: Some(dec!(1.65)),
        vl_pis: Some(dec!(1.65)),
        ..d501_a.clone()
    };
    let d505_b = RegistroD505 {
        nivel: 4,
        bloco: 'D',
        registro: "D505".into(),
        line_number: 43,
        cst_cofins: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        vl_item: Some(dec!(100.00)),
        nat_bc_cred: Some(3),
        vl_bc_cofins: Some(dec!(100.00)),
        aliq_cofins: Some(dec!(7.60)),
        vl_cofins: Some(dec!(7.60)),
        cod_cta: None,
    };
    let mut docs_d505 = Vec::new();
    BlocoDExtractor::default().process(
        &[
            BlocoD::RD500(d500),
            BlocoD::RD501(d501_a),
            BlocoD::RD501(d501_b),
            BlocoD::RD505(d505_b),
        ],
        &ctx,
        &mut docs_d505,
    );
    assert_eq!(docs_d505.len(), 1);
    assert_eq!(docs_d505[0].aliq_pis, Some(dec!(1.65)));
    assert_eq!(
        docs_d505[0].natureza_bc,
        Some(NaturezaBaseCalculo::AquisicaoServicosInsumo)
    );

    // 5. C880: cod_item e cod_cta preenchidos
    let c880 = RegistroC880 {
        nivel: 4,
        bloco: 'C',
        registro: "C880".into(),
        line_number: 50,
        cod_item: Some("ITEM_SAT".into()),
        cfop: Some(5102),
        vl_item: Some(dec!(50.00)),
        vl_desc: None,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(0.83)),
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(3.80)),
        cod_cta: Some("CTA_SAT".into()),
    };
    let doc_c880 = DocsBuilder::from_child(&ctx, &c880, None).build();
    assert_eq!(doc_c880.descr_item.as_deref(), Some("PRODUTO SAT FICTICIO"));
    assert_eq!(
        doc_c880.nome_da_conta.as_deref(),
        Some("CONTA SAT FICTICIA")
    );
}

#[test]
fn regressao_get_info_compl_preenche_complementar() {
    let ctx = create_mock_context();

    let f500 = RegistroF500 {
        nivel: 3,
        bloco: 'F',
        registro: "F500".into(),
        line_number: 10,
        vl_rec_caixa: Some(dec!(100.00)),
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_desc_pis: None,
        vl_bc_pis: Some(dec!(100.00)),
        aliq_pis: Some(dec!(0.65)),
        vl_pis: Some(dec!(0.65)),
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_desc_cofins: None,
        vl_bc_cofins: Some(dec!(100.00)),
        aliq_cofins: Some(dec!(4.00)),
        vl_cofins: Some(dec!(4.00)),
        cod_mod: None,
        cfop: None,
        cod_cta: None,
        info_compl: Some("RECEITA FINANCEIRA FICTICIA".into()),
    };
    let doc_f500 = DocsBuilder::from_child(&ctx, &f500, None).build();
    assert_eq!(
        doc_f500.complementar.as_deref(),
        Some("RECEITA FINANCEIRA FICTICIA")
    );
    assert!(doc_f500.descricao_de_outras_receitas());

    let c175 = RegistroC175 {
        nivel: 4,
        bloco: 'C',
        registro: "C175".into(),
        line_number: 11,
        cfop: Some(5102),
        vl_opr: Some(dec!(50.00)),
        vl_desc: None,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_bc_pis: None,
        aliq_pis: None,
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: None,
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        vl_bc_cofins: None,
        aliq_cofins: None,
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: None,
        cod_cta: None,
        info_compl: Some("OBS NFCE FICTICIA".into()),
    };
    let doc_c175 = DocsBuilder::from_child(&ctx, &c175, None).build();
    assert_eq!(doc_c175.complementar.as_deref(), Some("OBS NFCE FICTICIA"));

    let m505 = RegistroM505 {
        nivel: 3,
        bloco: 'M',
        registro: "M505".into(),
        line_number: 12,
        nat_bc_cred: Some(2),
        cst_cofins: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        vl_bc_cofins_tot: Some(dec!(100.00)),
        vl_bc_cofins_cum: None,
        vl_bc_cofins_nc: Some(dec!(100.00)),
        vl_bc_cofins: Some(dec!(100.00)),
        quant_bc_cofins_tot: None,
        quant_bc_cofins: None,
        desc_cred: Some("CREDITO INSUMOS FICTICIO".into()),
    };
    let doc_m505 = DocsBuilder::from_child(&ctx, &m505, None).build();
    assert_eq!(
        doc_m505.complementar.as_deref(),
        Some("CREDITO INSUMOS FICTICIO")
    );
}

#[test]
fn regressao_get_num_doc_do_filho_f525() {
    let ctx = create_mock_context();

    let f525 = RegistroF525 {
        nivel: 3,
        bloco: 'F',
        registro: "F525".into(),
        line_number: 10,
        vl_rec: Some(dec!(100.00)),
        ind_rec: None,
        cnpj_cpf: None,
        num_doc: Some(4321),
        cod_item: None,
        vl_rec_det: None,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        info_compl: None,
        cod_cta: None,
    };
    let doc = DocsBuilder::from_child(&ctx, &f525, None).build();
    assert_eq!(doc.num_doc, Some(4321));
}

#[test]
fn regressao_get_descr_item_para_f120_f130_f150() {
    let ctx = create_mock_context();

    let f120 = RegistroF120 {
        nivel: 3,
        bloco: 'F',
        registro: "F120".into(),
        line_number: 10,
        nat_bc_cred: Some(9),
        ident_bem_imob: None,
        ind_orig_cred: None,
        ind_util_bem_imob: None,
        vl_oper_dep: Some(dec!(500.00)),
        parc_oper_nao_bc_cred: None,
        cst_pis: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        vl_bc_pis: Some(dec!(500.00)),
        aliq_pis: Some(dec!(1.65)),
        vl_pis: Some(dec!(8.25)),
        cst_cofins: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        vl_bc_cofins: Some(dec!(500.00)),
        aliq_cofins: Some(dec!(7.60)),
        vl_cofins: Some(dec!(38.00)),
        cod_cta: None,
        cod_ccus: None,
        desc_bem_imob: Some("EQUIPAMENTO INDUSTRIAL FICTICIO".into()),
    };
    let doc_f120 = DocsBuilder::from_child(&ctx, &f120, None).build();
    assert_eq!(
        doc_f120.descr_item.as_deref(),
        Some("EQUIPAMENTO INDUSTRIAL FICTICIO")
    );

    let f130 = RegistroF130 {
        nivel: 3,
        bloco: 'F',
        registro: "F130".into(),
        line_number: 11,
        nat_bc_cred: Some(10),
        ident_bem_imob: None,
        ind_orig_cred: None,
        ind_util_bem_imob: None,
        mes_oper_aquis: NaiveDate::from_ymd_opt(2024, 2, 1),
        vl_oper_aquis: Some(dec!(12000.00)),
        parc_oper_nao_bc_cred: None,
        vl_bc_cred: Some(dec!(250.00)),
        ind_nr_parc: None,
        cst_pis: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        vl_bc_pis: Some(dec!(250.00)),
        aliq_pis: Some(dec!(1.65)),
        vl_pis: Some(dec!(4.13)),
        cst_cofins: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        vl_bc_cofins: Some(dec!(250.00)),
        aliq_cofins: Some(dec!(7.60)),
        vl_cofins: Some(dec!(19.00)),
        cod_cta: None,
        cod_ccus: None,
        desc_bem_imob: Some("MAQUINA INDUSTRIAL FICTICIA".into()),
    };
    let doc_f130 = DocsBuilder::from_child(&ctx, &f130, None).build();
    assert_eq!(
        doc_f130.descr_item.as_deref(),
        Some("MAQUINA INDUSTRIAL FICTICIA")
    );

    let f150 = RegistroF150 {
        nivel: 3,
        bloco: 'F',
        registro: "F150".into(),
        line_number: 12,
        nat_bc_cred: Some(18),
        vl_tot_est: Some(dec!(1000.00)),
        est_imp: None,
        vl_bc_est: Some(dec!(1000.00)),
        vl_bc_men_est: Some(dec!(100.00)),
        cst_pis: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        aliq_pis: Some(dec!(1.65)),
        vl_cred_pis: Some(dec!(1.65)),
        cst_cofins: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        aliq_cofins: Some(dec!(7.60)),
        vl_cred_cofins: Some(dec!(7.60)),
        desc_est: Some("ESTOQUE ABERTURA FICTICIO".into()),
        cod_cta: None,
    };
    let doc_f150 = DocsBuilder::from_child(&ctx, &f150, None).build();
    assert_eq!(
        doc_f150.descr_item.as_deref(),
        Some("ESTOQUE ABERTURA FICTICIO")
    );
}

#[test]
fn regressao_resolve_pis_correlation_nao_sobrescreve_aliq_declarada() {
    let ctx = create_mock_context();
    let mut mgr = CorrelationManager::default();

    // Caso 1: aliq_pis declarada como 0,00 com aliq_cofins = 7,60 deve preservar 0,00
    let filho_zero = RegMockFilho {
        nivel: 2,
        bloco: 'C',
        registro: "C170".to_string(),
        line_number: 10,
        num_item: Some(1),
        vl_item: Some(dec!(100.00)),
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqZero),
        aliq_pis: Some(Decimal::ZERO),
        vl_pis: Some(Decimal::ZERO),
        dt_emissao_override: None,
        cod_part_override: None,
    };
    let mut b_zero = DocsBuilder::from_child(&ctx, &filho_zero, None);
    b_zero.doc.aliq_cofins = Some(ALIQ_BASICA_COF);
    let doc_zero = b_zero
        .resolve_pis_correlation(&mut mgr, &filho_zero)
        .build();
    assert_eq!(doc_zero.aliq_pis, Some(Decimal::ZERO));

    // Caso 2: aliq_pis declarada (2,10) com vl_pis = 0,00 e aliq_cofins = 3,00 deve preservar 2,10
    let filho_dif = RegMockFilho {
        aliq_pis: Some(dec!(2.10)),
        vl_pis: Some(Decimal::ZERO),
        line_number: 11,
        ..filho_zero
    };
    let mut b_dif = DocsBuilder::from_child(&ctx, &filho_dif, None);
    b_dif.doc.aliq_cofins = Some(dec!(3.0));
    let doc_dif = b_dif.resolve_pis_correlation(&mut mgr, &filho_dif).build();
    assert_eq!(doc_dif.aliq_pis, Some(dec!(2.10)));

    // Caso 3: aliq_pis ausente (None) continua usando fallback pela alíquota de COFINS
    let filho_none = RegMockFilho {
        nivel: 2,
        bloco: 'C',
        registro: "C195".to_string(),
        line_number: 12,
        num_item: Some(1),
        vl_item: Some(dec!(100.00)),
        cst_pis: None,
        aliq_pis: None,
        vl_pis: None,
        dt_emissao_override: None,
        cod_part_override: None,
    };
    let mut b_basica = DocsBuilder::from_child(&ctx, &filho_none, None);
    b_basica.doc.aliq_cofins = Some(ALIQ_BASICA_COF);
    assert_eq!(
        b_basica
            .resolve_pis_correlation(&mut mgr, &filho_none)
            .build()
            .aliq_pis,
        Some(ALIQ_BASICA_PIS)
    );

    let mut b_cum = DocsBuilder::from_child(&ctx, &filho_none, None);
    b_cum.doc.aliq_cofins = Some(dec!(3.0));
    assert_eq!(
        b_cum
            .resolve_pis_correlation(&mut mgr, &filho_none)
            .build()
            .aliq_pis,
        Some(dec!(0.65))
    );
}

#[test]
fn regressao_c405_limpa_correlacao_entre_reducoes_z() {
    let ctx = create_mock_context();

    let c405_dia1 = RegistroC405 {
        nivel: 4,
        bloco: 'C',
        registro: "C405".into(),
        line_number: 100,
        dt_doc: NaiveDate::from_ymd_opt(2024, 6, 1),
        cro: None,
        crz: None,
        num_coo_fin: None,
        gt_fin: None,
        vl_brt: Some(dec!(100.00)),
    };
    let c405_dia2 = RegistroC405 {
        line_number: 110,
        dt_doc: NaiveDate::from_ymd_opt(2024, 6, 2),
        ..c405_dia1.clone()
    };

    // Dia 1: possui C481 sem C485 correspondente (N = 1, M = 0)
    let c481_dia1 = RegistroC481 {
        nivel: 5,
        bloco: 'C',
        registro: "C481".into(),
        line_number: 101,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        vl_item: Some(dec!(100.00)),
        vl_bc_pis: Some(dec!(100.00)),
        aliq_pis: Some(dec!(2.10)),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(2.10)),
        cod_item: None,
        cod_cta: None,
    };

    // Dia 2: possui apenas C485 sem C481 (N = 0, M = 1), com mesmo CST e valor do Dia 1
    let c485_dia2 = RegistroC485 {
        nivel: 5,
        bloco: 'C',
        registro: "C485".into(),
        line_number: 111,
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        vl_item: Some(dec!(100.00)),
        vl_bc_cofins: Some(dec!(100.00)),
        aliq_cofins: Some(dec!(9.60)),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(9.60)),
        cod_item: None,
        cod_cta: None,
    };

    let mut docs = Vec::new();
    BlocoCExtractor::default().process(
        &[
            BlocoC::RC405(c405_dia1),
            BlocoC::RC481(c481_dia1),
            BlocoC::RC405(c405_dia2),
            BlocoC::RC485(c485_dia2),
        ],
        &ctx,
        &mut docs,
    );

    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].data_emissao, NaiveDate::from_ymd_opt(2024, 6, 2));
    assert!(
        docs[0].aliq_pis.is_none() && docs[0].valor_pis.is_none(),
        "C485 do Dia 2 não pode herdar sobra de C481 do Dia 1"
    );
}

#[test]
fn regressao_cod_item_desempata_correlacao_c481_c485_e_c491_c495() {
    let ctx = create_mock_context();

    // 1. C405 -> N = 2 (C481 ITEM_B, ITEM_A) e M = 1 (C485 ITEM_B), com mesmo CST e vl_item
    let c405 = RegistroC405 {
        nivel: 4,
        bloco: 'C',
        registro: "C405".into(),
        line_number: 100,
        dt_doc: NaiveDate::from_ymd_opt(2024, 6, 1),
        cro: None,
        crz: None,
        num_coo_fin: None,
        gt_fin: None,
        vl_brt: Some(dec!(200.00)),
    };
    let c481_item_b = RegistroC481 {
        nivel: 5,
        bloco: 'C',
        registro: "C481".into(),
        line_number: 101,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        vl_item: Some(dec!(100.00)),
        vl_bc_pis: Some(dec!(100.00)),
        aliq_pis: Some(dec!(2.10)),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(2.10)),
        cod_item: Some("ITEM_B".into()),
        cod_cta: None,
    };
    let c481_item_a = RegistroC481 {
        line_number: 102,
        aliq_pis: Some(dec!(1.65)),
        vl_pis: Some(dec!(1.65)),
        cod_item: Some("ITEM_A".into()),
        ..c481_item_b.clone()
    };
    let c485_item_b = RegistroC485 {
        nivel: 5,
        bloco: 'C',
        registro: "C485".into(),
        line_number: 103,
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        vl_item: Some(dec!(100.00)),
        vl_bc_cofins: Some(dec!(100.00)),
        aliq_cofins: Some(dec!(9.65)),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(9.65)),
        cod_item: Some("ITEM_B".into()),
        cod_cta: None,
    };

    let mut docs_c485 = Vec::new();
    BlocoCExtractor::default().process(
        &[
            BlocoC::RC405(c405),
            BlocoC::RC481(c481_item_b),
            BlocoC::RC481(c481_item_a),
            BlocoC::RC485(c485_item_b),
        ],
        &ctx,
        &mut docs_c485,
    );
    assert_eq!(docs_c485.len(), 1);
    assert_eq!(docs_c485[0].aliq_pis, Some(dec!(2.10)));
    assert_eq!(docs_c485[0].valor_pis, Some(dec!(2.10)));

    // 2. C490 -> 2 C491 e 2 C495 em ordem invertida, desempatados por cod_item
    let c490 = RegistroC490 {
        nivel: 3,
        bloco: 'C',
        registro: "C490".into(),
        line_number: 200,
        dt_doc_ini: NaiveDate::from_ymd_opt(2024, 6, 1),
        dt_doc_fin: NaiveDate::from_ymd_opt(2024, 6, 1),
        cod_mod: Some("55".into()),
    };
    let c491_x = RegistroC491 {
        nivel: 4,
        bloco: 'C',
        registro: "C491".into(),
        line_number: 201,
        cod_item: Some("ITEM_X".into()),
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        cfop: Some(5102),
        vl_item: Some(dec!(50.00)),
        vl_bc_pis: Some(dec!(50.00)),
        aliq_pis: Some(dec!(1.65)),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(0.83)),
        cod_cta: None,
    };
    let c491_y = RegistroC491 {
        line_number: 202,
        cod_item: Some("ITEM_Y".into()),
        aliq_pis: Some(dec!(2.10)),
        vl_pis: Some(dec!(1.05)),
        ..c491_x.clone()
    };
    let c495_y = RegistroC495 {
        nivel: 4,
        bloco: 'C',
        registro: "C495".into(),
        line_number: 203,
        cod_item: Some("ITEM_Y".into()),
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        cfop: Some(5102),
        vl_item: Some(dec!(50.00)),
        vl_bc_cofins: Some(dec!(50.00)),
        aliq_cofins: Some(dec!(9.65)),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(4.83)),
        cod_cta: None,
    };
    let c495_x = RegistroC495 {
        line_number: 204,
        cod_item: Some("ITEM_X".into()),
        aliq_cofins: Some(dec!(7.60)),
        vl_cofins: Some(dec!(3.80)),
        ..c495_y.clone()
    };

    let mut docs_c495 = Vec::new();
    BlocoCExtractor::default().process(
        &[
            BlocoC::RC490(c490),
            BlocoC::RC491(c491_x),
            BlocoC::RC491(c491_y),
            BlocoC::RC495(c495_y),
            BlocoC::RC495(c495_x),
        ],
        &ctx,
        &mut docs_c495,
    );
    assert_eq!(docs_c495.len(), 2);
    assert_eq!(docs_c495[0].aliq_pis, Some(dec!(2.10)));
    assert_eq!(docs_c495[1].aliq_pis, Some(dec!(1.65)));
}

#[test]
fn regressao_desempate_prioriza_entrada_pis_preenchida() {
    let mut mgr = CorrelationManager::default();
    let key = CorrelationKey::new(
        Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        Some(dec!(50.00)),
    )
    .unwrap();
    let crit = CorrelationCriteria::default();

    // 1. Entrada preenchida antes de entrada vazia no mesmo bucket (empate de score = 0)
    mgr.store(key, crit, Some(dec!(1.65)), Some(dec!(0.83)));
    mgr.store(key, crit, None, None);

    let res1 = mgr.resolve(
        Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        Some(dec!(50.00)),
        crit,
        Some(dec!(7.60)),
    );
    assert_eq!(
        res1,
        Some(CorrelationValue {
            aliq_pis: Some(dec!(1.65)),
            vl_pis: Some(dec!(0.83)),
        })
    );

    // 2. Entrada com aliq_pis + vl_pis vence entrada com aliq_pis mas vl_pis = None
    let mut mgr_vl = CorrelationManager::default();
    mgr_vl.store(key, crit, Some(dec!(2.10)), Some(dec!(1.05)));
    mgr_vl.store(key, crit, Some(dec!(2.10)), None);

    let res2 = mgr_vl.resolve(
        Some(CodigoSituacaoTributaria::OperTribAliqBasica),
        Some(dec!(50.00)),
        crit,
        Some(dec!(9.65)),
    );
    assert_eq!(
        res2,
        Some(CorrelationValue {
            aliq_pis: Some(dec!(2.10)),
            vl_pis: Some(dec!(1.05)),
        })
    );
}

#[test]
fn regressao_correlacao_3_niveis_n_diferente_de_m_e_erros() {
    let crit_mono = CorrelationCriteria {
        cfop: Some(1102),
        vl_bc: Some(dec!(100.00)),
        ..Default::default()
    };

    // 1. Nível 3 (N < M): 1 PIS para 2 COFINS idênticos a 2,10% / 9,65% (não duplica vl_pis)
    let mut mgr_n_menor = CorrelationManager::default();
    let key_mono = CorrelationKey::new(
        Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        Some(dec!(100.00)),
    )
    .unwrap();
    mgr_n_menor.store(key_mono, crit_mono, Some(dec!(2.10)), Some(dec!(2.10)));

    assert_eq!(
        mgr_n_menor.resolve(
            Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
            Some(dec!(100.00)),
            crit_mono,
            Some(dec!(9.65)),
        ),
        Some(CorrelationValue {
            aliq_pis: Some(dec!(2.10)),
            vl_pis: Some(dec!(2.10)),
        })
    );
    assert_eq!(
        mgr_n_menor.resolve(
            Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
            Some(dec!(100.00)),
            crit_mono,
            Some(dec!(9.65)),
        ),
        Some(CorrelationValue {
            aliq_pis: Some(dec!(2.10)),
            vl_pis: None,
        })
    );

    // 2. Nível 2: erro de CST (50 vs 56, mesma faixa) e arredondamento de 1 centavo em vl_item
    let mut mgr_erro = CorrelationManager::default();
    mgr_erro.store(key_mono, crit_mono, Some(dec!(2.10)), Some(dec!(2.10)));
    assert_eq!(
        mgr_erro.resolve(
            Some(CodigoSituacaoTributaria::CredVincRecTribENTribMIExp),
            Some(dec!(100.01)),
            crit_mono,
            Some(dec!(9.65)),
        ),
        Some(CorrelationValue {
            aliq_pis: Some(dec!(2.10)),
            vl_pis: Some(dec!(2.10)),
        })
    );

    // 3. Segurança: nunca cruza CST tributado (01) com alíquota zero (06)
    let mut mgr_seguro = CorrelationManager::default();
    mgr_seguro.store(
        CorrelationKey::new(
            Some(CodigoSituacaoTributaria::OperTribAliqBasica),
            Some(dec!(100.00)),
        )
        .unwrap(),
        crit_mono,
        Some(dec!(1.65)),
        Some(dec!(1.65)),
    );
    assert!(
        mgr_seguro
            .resolve(
                Some(CodigoSituacaoTributaria::OperTribAliqZero),
                Some(dec!(100.00)),
                crit_mono,
                Some(Decimal::ZERO),
            )
            .is_none()
    );

    // 4. Bloco C (C180 -> 1 C181 de 100,00 dividido em 2 C185 de 60,00 e 40,00 a 2,10% / 9,65%)
    let ctx = create_mock_context();
    let c180 = RegistroC180 {
        nivel: 3,
        bloco: 'C',
        registro: "C180".into(),
        line_number: 50,
        cod_mod: Some("55".into()),
        dt_doc_ini: NaiveDate::from_ymd_opt(2024, 7, 1),
        dt_doc_fin: NaiveDate::from_ymd_opt(2024, 7, 31),
        cod_item: None,
        cod_ncm: None,
        ex_ipi: None,
        vl_tot_item: Some(dec!(100.00)),
    };
    let c181 = RegistroC181 {
        nivel: 4,
        bloco: 'C',
        registro: "C181".into(),
        line_number: 51,
        cst_pis: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        cfop: Some(5102),
        vl_item: Some(dec!(100.00)),
        vl_desc: None,
        vl_bc_pis: Some(dec!(100.00)),
        aliq_pis: Some(dec!(2.10)),
        quant_bc_pis: None,
        aliq_pis_quant: None,
        vl_pis: Some(dec!(2.10)),
        cod_cta: None,
    };
    let c185_a = RegistroC185 {
        nivel: 4,
        bloco: 'C',
        registro: "C185".into(),
        line_number: 52,
        cst_cofins: Some(CodigoSituacaoTributaria::OperTribAliqDif),
        cfop: Some(5102),
        vl_item: Some(dec!(60.00)),
        vl_desc: None,
        vl_bc_cofins: Some(dec!(60.00)),
        aliq_cofins: Some(dec!(9.65)),
        quant_bc_cofins: None,
        aliq_cofins_quant: None,
        vl_cofins: Some(dec!(5.79)),
        cod_cta: None,
    };
    let c185_b = RegistroC185 {
        line_number: 53,
        vl_item: Some(dec!(40.00)),
        vl_bc_cofins: Some(dec!(40.00)),
        vl_cofins: Some(dec!(3.86)),
        ..c185_a.clone()
    };

    let mut docs = Vec::new();
    BlocoCExtractor::default().process(
        &[
            BlocoC::RC180(c180),
            BlocoC::RC181(c181),
            BlocoC::RC185(c185_a),
            BlocoC::RC185(c185_b),
        ],
        &ctx,
        &mut docs,
    );
    assert_eq!(docs.len(), 2);
    assert_eq!(docs[0].aliq_pis, Some(dec!(2.10)));
    assert_eq!(docs[0].valor_pis, Some(dec!(2.10)));
    assert_eq!(docs[1].aliq_pis, Some(dec!(2.10)));
    assert!(docs[1].valor_pis.is_none());
}

#[test]
fn regressao_correlacao_nivel_2_e_3_sao_deterministicos_em_empates() {
    let crit = CorrelationCriteria {
        cfop: Some(1102),
        ..Default::default()
    };

    for _ in 0..16 {
        // Nível 2: entre 100,01 e 100,03 (ambos dentro da tolerância), vence sempre 100,01.
        let mut mgr_n2 = CorrelationManager::default();
        mgr_n2.store(
            CorrelationKey::new(
                Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
                Some(dec!(100.03)),
            )
            .unwrap(),
            crit,
            Some(dec!(1.65)),
            Some(dec!(1.65)),
        );
        mgr_n2.store(
            CorrelationKey::new(
                Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
                Some(dec!(100.01)),
            )
            .unwrap(),
            crit,
            Some(dec!(2.10)),
            Some(dec!(2.10)),
        );

        assert_eq!(
            mgr_n2.resolve(
                Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
                Some(dec!(100.00)),
                crit,
                Some(dec!(9.65)),
            ),
            Some(CorrelationValue {
                aliq_pis: Some(dec!(2.10)),
                vl_pis: Some(dec!(2.10)),
            })
        );

        // Nível 3: após consumir os dois slots livres, o 3º item sempre reutiliza 100,01 (sem vl_pis).
        assert_eq!(
            mgr_n2.resolve(
                Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
                Some(dec!(100.00)),
                crit,
                Some(dec!(9.65)),
            ),
            Some(CorrelationValue {
                aliq_pis: Some(dec!(1.65)),
                vl_pis: Some(dec!(1.65)),
            })
        );
        assert_eq!(
            mgr_n2.resolve(
                Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
                Some(dec!(100.00)),
                crit,
                Some(dec!(9.65)),
            ),
            Some(CorrelationValue {
                aliq_pis: Some(dec!(2.10)),
                vl_pis: None,
            })
        );
    }
}
