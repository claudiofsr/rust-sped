use super::*;

#[test]
fn pesos_crescentes_do_cpf() {
    assert_eq!(modulo11(b"123456789", 2u32..), 0);
    assert_eq!(modulo11(b"1234567890", 2u32..), 9);
}

#[test]
fn pesos_ciclicos_do_cnpj() {
    assert_eq!(modulo11(b"112223330001", (2u32..=9).cycle()), 8);
    assert_eq!(modulo11(b"1122233300018", (2u32..=9).cycle()), 1);
}

#[test]
fn letras_usam_ascii_menos_48() {
    assert_eq!(modulo11(b"A", std::iter::once(2)), 0);
    assert_eq!(modulo11(b"B", std::iter::once(2)), 8);
}
