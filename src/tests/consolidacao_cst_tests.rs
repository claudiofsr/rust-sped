use rust_decimal_macros::dec;

// cargo test -- --help
// cargo test -- --nocapture
// cargo test -- --show-output
use super::*;

#[test]
fn operacoes_com_vetores() {
    // cargo test -- --show-output operacoes_com_vetores

    let mut vec_a = vec![1, 3, 5];
    println!("vec_a: {vec_a:?}");

    let vec_b = vec![2, 3, 4, 1];
    println!("vec_b: {vec_b:?}\n");

    vec_a.extend(vec_b);
    println!("vec_a: {vec_a:?} extend");

    vec_a.sort_unstable();
    println!("vec_a: {vec_a:?} sort");

    vec_a.dedup();
    println!("vec_a: {vec_a:?} dedup");

    assert_eq!(vec_a, &[1, 2, 3, 4, 5]);
}

#[test]
fn desprezar_valores_pequenos() {
    let mut line_a = ConsolidacaoCST {
        //path: "file_path".into(),
        cnpj_base: "12.345.678".into(),
        ano: Some(2022),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Setembro),
        cst: Some(CodigoSituacaoTributaria::CredVincRecTribENTribMIExp),
        valor_item: Some(dec!(0.00499)), // <-- desprezar este valor, pois menor que SMALL_VALUE
        valor_bc: Some(dec!(27.56)),
        valor_pis: Some(dec!(-0.002)), // <-- desprezar este valor, pois menor que SMALL_VALUE
        valor_cofins: Some(dec!(0.0091)),
    };

    println!("line_a: {line_a:?}");

    line_a.despise_small_values();

    let line_b = ConsolidacaoCST {
        //path: "file_path".into(),
        cnpj_base: "12.345.678".into(),
        ano: Some(2022),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Setembro),
        cst: Some(CodigoSituacaoTributaria::CredVincRecTribENTribMIExp),
        valor_item: Some(Decimal::ZERO),
        valor_bc: Some(dec!(27.56)),
        valor_pis: Some(Decimal::ZERO),
        valor_cofins: Some(dec!(0.0091)),
    };

    println!("line_a: {line_a:?}");
    println!("line_b: {line_b:?}");

    assert_eq!(line_a, line_b);
}
