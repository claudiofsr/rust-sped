use super::*;

#[test]
fn formatar_colunas() {
    let colunas = DocsFiscais {
        estabelecimento_cnpj: Arc::from("01234567000890"),
        participante_cnpj: Arc::from("12345678000912"),
        participante_cpf: Arc::from("12345678901"),
        cod_ncm: Arc::from("01234567"),
        chave_doc: Arc::from("01234567890123456789012345678901234567890123"),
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
