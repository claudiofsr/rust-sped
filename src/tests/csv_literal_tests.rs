use super::DocsFiscais;
use crate::ExcelExtension;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::sync::Arc;

#[test]
fn preserva_textos_ficticios_e_valores_decimais_sem_perda() {
    let doc = DocsFiscais {
        estabelecimento_nome: Some(Arc::from("EMPRESA FICTICIA DE TESTE")),
        participante_nome: Some(Arc::from("@PARTICIPANTE FICTICIO")),
        descr_item: Some(Arc::from("+ITEM FICTICIO")),
        complementar: Some(Arc::from("=OBSERVACAO FICTICIA")),
        nome_da_conta: Some(Arc::from("-CONTA FICTICIA")),
        valor_item: Some(dec!(105.00)),
        valor_iss: Some(Decimal::ZERO),
        valor_pis: Some(dec!(1.234567890123456789)),
        ..Default::default()
    };

    let cabecalho = DocsFiscais::header_record();
    let valores = doc.get_values();
    let casos = [
        ("Nome do Contribuinte", "EMPRESA FICTICIA DE TESTE"),
        ("Nome do Participante", "@PARTICIPANTE FICTICIO"),
        ("Descrição do Item", "+ITEM FICTICIO"),
        (
            "Informação Complementar do Documento Fiscal",
            "=OBSERVACAO FICTICIA",
        ),
        ("Escrituração Contábil: Nome da Conta", "-CONTA FICTICIA"),
        ("Valor Total do Item", "105.0"),
        ("Valor de ISS", "0.0"),
        ("Valor de PIS/PASEP", "1.234567890123456789"),
    ];

    for (coluna, esperado) in casos {
        let indice = cabecalho
            .iter()
            .position(|nome| nome == coluna)
            .unwrap_or_else(|| panic!("coluna ausente: {coluna}"));
        assert_eq!(valores[indice], esperado, "coluna {coluna}");
    }
}

#[test]
fn preencher_registro_csv_cobre_todas_as_42_colunas_do_cabecalho() {
    let doc = DocsFiscais {
        linhas: 2,
        arquivo_efd: Arc::from("teste.txt"),
        num_linha_efd: Some(10),
        estabelecimento_cnpj: Arc::from("00.000.000/0001-91"),
        estabelecimento_nome: Some(Arc::from("EMPRESA FICTICIA")),
        periodo_de_apuracao: chrono::NaiveDate::from_ymd_opt(2024, 5, 1),
        ano: Some(2024),
        trimestre: Some(2),
        mes: Some(crate::MesesDoAno::Maio),
        tipo_de_operacao: Some(crate::TipoDeOperacao::Entrada),
        indicador_de_origem: Some(crate::IndicadorDeOrigem::MercadoInterno),
        tipo_de_credito: Some(crate::TipoDeCredito::AliquotaBasica),
        registro: Arc::from("C170"),
        cst: Some(crate::CodigoSituacaoTributaria::CredVincExclRecTribMI),
        cfop: Some(1102),
        natureza_bc: Some(crate::NaturezaBaseCalculo::AquisicaoBensRevenda),
        tipo_item: Some(crate::TipoDoItem::MercadoriaParaRevenda),
        valor_item: Some(dec!(100.50)),
        ..Default::default()
    };

    let mut record = csv::StringRecord::new();
    let mut buf = String::new();
    doc.preencher_registro_csv(&mut record, &mut buf);
    assert_eq!(record.len(), DocsFiscais::header_record().len());
    assert_eq!(&record[8], "5");
    assert_eq!(&record[24], "00 - Mercadoria para Revenda");
    assert_eq!(&record[32], "100.5");
}
