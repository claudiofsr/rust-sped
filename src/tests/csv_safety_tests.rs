use super::formatar_decimal_csv;
use rust_decimal::Decimal;

#[test]
fn csv_decimal_preserva_zero_e_precisao() {
    let mut buf = String::new();
    formatar_decimal_csv(Decimal::ZERO, &mut buf);
    assert_eq!(buf, "0.0");

    let valor = "12345678901234567890.1234".parse::<Decimal>().unwrap();
    formatar_decimal_csv(valor, &mut buf);
    assert_eq!(buf, "12345678901234567890.1234");
}
