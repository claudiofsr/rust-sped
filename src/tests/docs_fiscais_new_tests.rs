use super::*;

#[test]
fn formatar_colunas() {
    let colunas = DocsFiscais {
        estabelecimento_cnpj: Arc::from("01234567000890"),
        participante_cnpj: Some(Arc::from("12345678000912")),
        participante_cpf: Some(Arc::from("12345678901")),
        cod_ncm: Some(Arc::from("01234567")),
        chave_doc: Some(Arc::from("01234567890123456789012345678901234567890123")),
        ..Default::default()
    };
    // Os campos permanecem crus (fonte da verdade); a formatação ocorre só na saída.
    assert_eq!(colunas.estabelecimento_cnpj.as_ref(), "01234567000890");
    let valores = colunas.get_values();
    let cab = DocsFiscais::header_record();
    let idx = |nome: &str| cab.iter().position(|c| c == nome).unwrap();
    assert_eq!(
        valores[idx("CNPJ dos Estabelecimentos do Contribuinte")],
        "01.234.567/0008-90"
    );
    assert_eq!(valores[idx("CNPJ do Participante")], "12.345.678/0009-12");
    assert_eq!(valores[idx("CPF do Participante")], "123.456.789-01");
    assert_eq!(valores[idx("Código NCM")], "0123.45.67");
    assert_eq!(
        valores[idx("Chave do Documento")],
        "01-2345-67.890.123/4567-89-01-234-567.890.123-456.789.012-3"
    );
}

#[test]
fn campos_textuais_ausentes_sao_none_e_serializam_como_vazio_no_csv() {
    let vazio = DocsFiscais::default();
    assert!(vazio.estabelecimento_nome.is_none());
    assert!(vazio.participante_cnpj.is_none());
    assert!(vazio.participante_cpf.is_none());
    assert!(vazio.participante_nome.is_none());
    assert!(vazio.chave_doc.is_none());
    assert!(vazio.modelo_doc_fiscal.is_none());
    assert!(vazio.descr_item.is_none());
    assert!(vazio.cod_ncm.is_none());
    assert!(vazio.nat_operacao.is_none());
    assert!(vazio.complementar.is_none());
    assert!(vazio.nome_da_conta.is_none());

    let valores = vazio.get_values();
    let cab = DocsFiscais::header_record();
    let idx = |nome: &str| cab.iter().position(|c| c == nome).unwrap();
    for coluna in [
        "Nome do Contribuinte",
        "CNPJ do Participante",
        "CPF do Participante",
        "Nome do Participante",
        "Chave do Documento",
        "Modelo do Documento Fiscal",
        "Descrição do Item",
        "Código NCM",
        "Natureza da Operação/Prestação",
        "Informação Complementar do Documento Fiscal",
        "Escrituração Contábil: Nome da Conta",
    ] {
        assert_eq!(valores[idx(coluna)], "", "coluna {coluna}");
    }
}
