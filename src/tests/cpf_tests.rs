use super::*;

#[test]
fn cpf_numerico_e_alfanumerico_valido() {
    let num = Cpf::parse_valido("123.456.789-09").unwrap();
    assert_eq!(num.as_str(), "12345678909");
    assert_eq!(num.dv(), "09");
    assert_eq!(num.formatado(), "123.456.789-09");

    let base = b"12A45678B";
    let dv1 = calcular_dv_cpf(base);
    let mut com_dv1 = base.to_vec();
    com_dv1.push(dv1);
    let dv2 = calcular_dv_cpf(&com_dv1);
    let raw_alnum = format!("12A45678B{}{}", dv1 as char, dv2 as char);
    let alnum = Cpf::parse_valido(&raw_alnum).unwrap();
    assert_eq!(
        alnum.formatado(),
        format!("12A.456.78B-{}{}", dv1 as char, dv2 as char)
    );
}

#[test]
fn cpf_rejeita_dv_incorreto_e_repetido() {
    assert!(Cpf::parse_valido("00000000000").is_err());
    assert!(Cpf::parse_valido("111.111.111-11").is_err());
    assert!(Cpf::parse_valido("123.456.789-00").is_err());
    assert!(Cpf::new("123").is_none());
    let mut buf = String::new();
    Cpf::format("12a34567b89", &mut buf);
    assert_eq!(buf, "12A.345.67B-89");
    Cpf::format("999", &mut buf);
    assert_eq!(buf, "999");
}

#[test]
fn cpf_serde_roundtrip() {
    let c = Cpf::parse_valido("12345678909").unwrap();
    let json = serde_json::to_string(&c).unwrap();
    assert_eq!(json, r#""12345678909""#);
    let back: Cpf = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}

#[test]
fn cpf_write_formatted_preserva_validos_e_fora_do_padrao() {
    for valor in ["12345678909", "12a34567b89", "999", ""] {
        let mut via_format = String::new();
        Cpf::format(valor, &mut via_format);
        let mut via_write = String::new();
        Cpf::write_formatted(valor, &mut via_write).unwrap();
        assert_eq!(via_write, via_format);
    }
}
