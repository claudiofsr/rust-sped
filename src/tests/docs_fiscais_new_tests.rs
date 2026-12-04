use super::*;

#[test]
fn formatar_colunas() {
    let mut colunas = DocsFiscais {
        ..Default::default()
    };
    colunas.estabelecimento_cnpj = Arc::from("01234567000890");
    colunas.participante_cnpj = Arc::from("12345678000912");
    colunas.participante_cpf = Arc::from("12345678901");
    colunas.cod_ncm = Arc::from("01234567");
    colunas.chave_doc = Arc::from("01234567890123456789012345678901234567890123");

    colunas.format();

    assert_eq!(colunas.estabelecimento_cnpj.as_ref(), "01.234.567/0008-90");
    assert_eq!(colunas.participante_cnpj.as_ref(), "12.345.678/0009-12");
    assert_eq!(colunas.participante_cpf.as_ref(), "123.456.789-01");
    assert_eq!(colunas.cod_ncm.as_ref(), "0123.45.67");
    assert_eq!(
        colunas.chave_doc.as_ref(),
        "01-2345-67.890.123/4567-89-01-234-567.890.123-456.789.012-3"
    );
    // assert_eq!(colunas.verificacao_chave.as_ref(), "Válida");
}
