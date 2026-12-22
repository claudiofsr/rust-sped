use super::*;
use crate::{
    AnaliseDosCreditos, CodigoSituacaoTributaria, ConsolidacaoCST, DocsFiscais, EFDResult,
    ExcelExtension, ExcelMemoryMode, FONT_SIZE, HEADER_FONT_SIZE, MesesDoAno, NaturezaBaseCalculo,
    SheetType, TipoDeCredito, TipoDeOperacao, get_format_key, write_xlsx,
};
use chrono::NaiveDate;
use rust_decimal_macros::dec;
use std::sync::Arc;

#[test]
fn largura_texto_e_chave_44_digitos() {
    let chave = "35240100000000000191550010000000011000000010";
    assert!((largura_texto(chave) - 44.0).abs() < 1e-9);
}

#[test]
fn largura_numero_arredonda_e_formata_milhar_e_sinal() {
    assert!(
        (largura_numero(
            999.999,
            ColumnFormat::Number {
                casas: 2,
                milhar: true
            }
        ) - 50.0 / *PIXELS_POR_DIGITO_CALIBRI_11)
            .abs()
            < 1e-9
    );
    assert!(
        (largura_numero(
            -1234.5,
            ColumnFormat::Number {
                casas: 2,
                milhar: true
            }
        ) - 55.0 / *PIXELS_POR_DIGITO_CALIBRI_11)
            .abs()
            < 1e-9
    );
    assert!(
        (largura_numero(
            1.65,
            ColumnFormat::Number {
                casas: 4,
                milhar: false
            }
        ) - 39.0 / *PIXELS_POR_DIGITO_CALIBRI_11)
            .abs()
            < 1e-9
    );
}

#[test]
fn contagem_de_digitos_e_exata_nas_potencias_de_dez() {
    for (valor, esperado) in [
        (0.0, 1),
        (9.999, 1),
        (10.0, 2),
        (99.999, 2),
        (100.0, 3),
        (1_000_000.0, 7),
        (1e20, 21),
        (f64::MAX, 309),
    ] {
        assert_eq!(digitos_inteiros(valor), esperado, "{valor}");
    }
}

#[test]
fn medir_larguras_cobre_docs_cst_e_analise_com_dados_ficticios() {
    let doc = DocsFiscais {
        linhas: 2,
        estabelecimento_cnpj: Arc::from("00.000.000/0001-91"),
        estabelecimento_nome: Some(Arc::from("EMPRESA FICTICIA LTDA")),
        periodo_de_apuracao: NaiveDate::from_ymd_opt(2024, 1, 1),
        ano: Some(2024),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Setembro),
        tipo_de_operacao: Some(TipoDeOperacao::Entrada),
        tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
        registro: Arc::from("C170"),
        cst: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        natureza_bc: Some(NaturezaBaseCalculo::AquisicaoBensRevenda),
        chave_doc: Some(Arc::from(
            "35-2401-00.000.000/0001-91-55-001-000.000.001-100.000.001-0",
        )),
        valor_item: Some(dec!(12345.67)),
        aliq_pis: Some(dec!(1.65)),
        ..Default::default()
    };

    let headers = DocsFiscais::get_headers();
    let configs: Vec<ColumnFormat> = headers
        .iter()
        .map(|&name| get_format_key(name, SheetType::ItensDocsFiscais).coluna_format())
        .collect();

    let larguras = medir_larguras(&[doc], headers, &configs, FONT_SIZE, HEADER_FONT_SIZE).unwrap();
    assert_eq!(larguras.len(), headers.len());
    assert!(
        larguras
            .iter()
            .all(|&w| (WIDTH_MIN..=WIDTH_MAX).contains(&w))
    );

    let idx_chave = headers
        .iter()
        .position(|&h| h == "Chave do Documento")
        .unwrap();
    assert!(larguras[idx_chave] > 50.0);

    let cst_row = ConsolidacaoCST {
        cnpj_base: "00.000.000".into(),
        ano: Some(2024),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Janeiro),
        cst: Some(CodigoSituacaoTributaria::TotalReceitasSaidas),
        valor_item: Some(dec!(1000.00)),
        valor_bc: Some(dec!(1000.00)),
        valor_pis: Some(dec!(16.50)),
        valor_cofins: Some(dec!(76.00)),
    };
    let cst_headers = ConsolidacaoCST::get_headers();
    let cst_configs: Vec<ColumnFormat> = cst_headers
        .iter()
        .map(|&name| get_format_key(name, SheetType::ConsolidacaoCST).coluna_format())
        .collect();
    let cst_larguras = medir_larguras(
        &[cst_row],
        cst_headers,
        &cst_configs,
        FONT_SIZE,
        HEADER_FONT_SIZE,
    )
    .unwrap();
    assert_eq!(cst_larguras.len(), cst_headers.len());

    let nat_row = AnaliseDosCreditos {
        cnpj_base: "00.000.000".into(),
        ano: Some(2024),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Janeiro),
        tipo_de_operacao: Some(TipoDeOperacao::Entrada),
        tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
        cst: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        aliq_pis: Some(dec!(1.65)),
        aliq_cofins: Some(dec!(7.6)),
        natureza_bc: Some(NaturezaBaseCalculo::AquisicaoBensRevenda),
        valor_bc: Some(dec!(1000.00)),
        ..Default::default()
    };
    let nat_headers = AnaliseDosCreditos::get_headers();
    let nat_configs: Vec<ColumnFormat> = nat_headers
        .iter()
        .map(|&name| get_format_key(name, SheetType::AnaliseCreditos).coluna_format())
        .collect();
    let nat_larguras = medir_larguras(
        &[nat_row],
        nat_headers,
        &nat_configs,
        FONT_SIZE,
        HEADER_FONT_SIZE,
    )
    .unwrap();
    assert_eq!(nat_larguras.len(), nat_headers.len());
}

#[test]
fn write_xlsx_gera_planilha_nos_tres_modos_de_memoria() -> EFDResult<()> {
    let base = std::env::temp_dir().join(format!("efd_xlsx_modes_{}", std::process::id()));
    std::fs::create_dir_all(&base)?;

    let doc = DocsFiscais {
        linhas: 2,
        estabelecimento_cnpj: Arc::from("00.000.000/0001-91"),
        estabelecimento_nome: Some(Arc::from("EMPRESA FICTICIA LTDA")),
        periodo_de_apuracao: NaiveDate::from_ymd_opt(2024, 1, 1),
        ano: Some(2024),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Janeiro),
        registro: Arc::from("C170"),
        valor_item: Some(dec!(500.00)),
        ..Default::default()
    };

    for (i, modo) in [
        ExcelMemoryMode::InMemory,
        ExcelMemoryMode::LowMemory,
        ExcelMemoryMode::ConstantMemory,
    ]
    .into_iter()
    .enumerate()
    {
        let caminho = base.join(format!("teste_{i}.xlsx"));
        write_xlsx(&caminho, std::slice::from_ref(&doc), &[], &[], modo)?;
        assert!(caminho.is_file() && std::fs::metadata(&caminho)?.len() > 0);
    }

    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn escrita_direta_docs_fiscais_funciona_com_todos_os_campos_em_todos_os_modos() -> EFDResult<()> {
    let base = std::env::temp_dir().join(format!("efd_xlsx_full_{}", std::process::id()));
    std::fs::create_dir_all(&base)?;

    let doc = DocsFiscais {
        linhas: 2,
        arquivo_efd: Arc::from("ficticio.txt"),
        num_linha_efd: Some(42),
        estabelecimento_cnpj: Arc::from("12.ABC.345/01DE-35"),
        estabelecimento_nome: Some(Arc::from("EMPRESA FICTICIA LTDA")),
        periodo_de_apuracao: NaiveDate::from_ymd_opt(2024, 5, 1),
        ano: Some(2024),
        trimestre: Some(2),
        mes: Some(MesesDoAno::Maio),
        tipo_de_operacao: Some(TipoDeOperacao::Entrada),
        indicador_de_origem: Some(crate::IndicadorDeOrigem::MercadoInterno),
        cod_credito: Some("101".parse().unwrap()),
        tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
        registro: Arc::from("C170"),
        cst: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        cfop: Some(1102),
        natureza_bc: Some(NaturezaBaseCalculo::AquisicaoBensRevenda),
        participante_cnpj: Some(Arc::from("00.000.000/0001-91")),
        participante_cpf: Some(Arc::from("")),
        participante_nome: Some(Arc::from("PARTICIPANTE FICTICIO")),
        num_doc: Some(9876),
        chave_doc: Some(Arc::from(
            "35-2405-00.000.000/0001-91-55-001-000.000.001-100.000.001-0",
        )),
        modelo_doc_fiscal: Some(Arc::from("55 - Nota Fiscal Eletrônica: NF-e")),
        num_item: Some(1),
        tipo_item: Some(crate::TipoDoItem::MercadoriaParaRevenda),
        descr_item: Some(Arc::from("ITEM FICTICIO")),
        cod_ncm: Some(Arc::from("0123.45.67")),
        nat_operacao: Some(Arc::from("COMPRA PARA REVENDA")),
        complementar: Some(Arc::from("INFO FICTICIA")),
        nome_da_conta: Some(Arc::from("CONTA FICTICIA")),
        data_emissao: NaiveDate::from_ymd_opt(2024, 5, 10),
        data_entrada: NaiveDate::from_ymd_opt(2024, 5, 12),
        valor_item: Some(dec!(1000.00)),
        valor_bc: Some(dec!(1000.00)),
        aliq_pis: Some(dec!(1.65)),
        aliq_cofins: Some(dec!(7.60)),
        valor_pis: Some(dec!(16.50)),
        valor_cofins: Some(dec!(76.00)),
        valor_iss: Some(rust_decimal::Decimal::ZERO),
        valor_bc_icms: Some(dec!(1000.00)),
        aliq_icms: Some(dec!(18.00)),
        valor_icms: Some(dec!(180.00)),
    };

    for (i, modo) in [
        ExcelMemoryMode::InMemory,
        ExcelMemoryMode::LowMemory,
        ExcelMemoryMode::ConstantMemory,
    ]
    .into_iter()
    .enumerate()
    {
        let caminho = base.join(format!("completo_{i}.xlsx"));
        write_xlsx(&caminho, std::slice::from_ref(&doc), &[], &[], modo)?;
        assert!(caminho.is_file() && std::fs::metadata(&caminho)?.len() > 0);
    }

    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn curto_circuito_width_max_e_validacao_de_colunas() {
    assert_eq!(
        validar_num_colunas(COLUNAS_MAX_EXCEL).unwrap(),
        COLUNAS_MAX_EXCEL as u16
    );
    assert!(validar_num_colunas(COLUNAS_MAX_EXCEL + 1).is_err());

    let gigante = DocsFiscais {
        descr_item: Some(Arc::from("X".repeat(500))),
        ..Default::default()
    };
    let pequeno = DocsFiscais {
        descr_item: Some(Arc::from("AB")),
        ..Default::default()
    };

    let headers = DocsFiscais::get_headers();
    let configs: Vec<ColumnFormat> = headers
        .iter()
        .map(|&name| get_format_key(name, SheetType::ItensDocsFiscais).coluna_format())
        .collect();

    let larguras = medir_larguras(
        &[gigante, pequeno],
        headers,
        &configs,
        FONT_SIZE,
        HEADER_FONT_SIZE,
    )
    .unwrap();
    let idx_descr = headers
        .iter()
        .position(|&h| h == "Descrição do Item")
        .unwrap();
    assert!((larguras[idx_descr] - WIDTH_MAX).abs() < 1e-9);
}

#[test]
fn write_xlsx_aplica_row_style_e_overflow_guard_nos_tres_modos() -> EFDResult<()> {
    let base = std::env::temp_dir().join(format!("efd_xlsx_styles_{}", std::process::id()));
    std::fs::create_dir_all(&base)?;

    let doc = DocsFiscais {
        linhas: 2,
        arquivo_efd: Arc::from("ficticio.txt"),
        estabelecimento_cnpj: Arc::from("00.000.000/0001-91"),
        estabelecimento_nome: Some(Arc::from("EMPRESA FICTICIA LTDA")),
        participante_nome: Some(Arc::from(
            "NOME LONGO PARA TESTAR BLOQUEIO DE TRANSBORDAMENTO",
        )),
        descr_item: Some(Arc::from("ITEM COM DESCRICAO EXTENSA")),
        valor_item: Some(dec!(100.00)),
        ..Default::default()
    };
    let cst = ConsolidacaoCST {
        cnpj_base: "00.000.000".into(),
        ano: Some(2024),
        trimestre: Some(1),
        cst: Some(CodigoSituacaoTributaria::TotalReceitasSaidas),
        valor_item: Some(dec!(100.00)),
        ..Default::default()
    };
    let nat = [
        AnaliseDosCreditos {
            cnpj_base: "00.000.000".into(),
            ano: Some(2024),
            trimestre: Some(1),
            natureza_bc: Some(NaturezaBaseCalculo::BaseSomaValorTotal),
            valor_bc: Some(dec!(100.00)),
            ..Default::default()
        },
        AnaliseDosCreditos {
            cnpj_base: "00.000.000".into(),
            ano: Some(2024),
            trimestre: Some(1),
            natureza_bc: Some(NaturezaBaseCalculo::CreditoAposDescontosPis),
            valor_bc: Some(dec!(1.65)),
            ..Default::default()
        },
        AnaliseDosCreditos {
            cnpj_base: "00.000.000".into(),
            ano: Some(2024),
            trimestre: Some(1),
            natureza_bc: Some(NaturezaBaseCalculo::SaldoDisponivelPis),
            valor_bc: Some(dec!(1.65)),
            ..Default::default()
        },
    ];

    for (i, modo) in [
        ExcelMemoryMode::InMemory,
        ExcelMemoryMode::LowMemory,
        ExcelMemoryMode::ConstantMemory,
    ]
    .into_iter()
    .enumerate()
    {
        let caminho = base.join(format!("estilos_{i}.xlsx"));
        write_xlsx(
            &caminho,
            std::slice::from_ref(&doc),
            std::slice::from_ref(&cst),
            &nat,
            modo,
        )?;
        assert!(caminho.is_file() && std::fs::metadata(&caminho)?.len() > 0);
    }

    let _ = std::fs::remove_dir_all(&base);
    Ok(())
}
