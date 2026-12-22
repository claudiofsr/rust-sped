use super::{display_decimal, serialize_decimal};
use rust_decimal::Decimal;
use serde::Serialize;

#[derive(Serialize)]
struct Valor(#[serde(serialize_with = "serialize_decimal")] Decimal);

#[test]
fn serializa_decimal_zero_como_numero() {
    assert_eq!(serde_json::to_string(&Valor(Decimal::ZERO)).unwrap(), "0.0");
}

#[test]
fn exibe_decimal_zero_em_vez_de_ocultar_o_campo() {
    let exibido = display_decimal(&Decimal::ZERO);
    assert!(!exibido.is_empty());
    assert!(exibido.contains('0'));
}
