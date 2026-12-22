use crate::{
    AppConfig, CodigoSituacaoTributaria, DocsFiscais, MesesDoAno, NaturezaBaseCalculo,
    TipoDeCredito, TipoDeOperacao, Valores, consolidar_natureza_da_base_de_calculo,
    consolidar_operacoes_por_cst, somar_opt,
};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

/// Linha fictícia: apenas o Valor do Item e a Base de Cálculo são informados.
fn linha(valor_bc: Option<Decimal>) -> DocsFiscais {
    DocsFiscais {
        estabelecimento_cnpj: "11222333000181".into(),
        ano: Some(2025),
        trimestre: Some(1),
        mes: Some(MesesDoAno::try_from(1u32).expect("mês válido")),
        tipo_de_operacao: Some(TipoDeOperacao::Entrada),
        tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
        cst: CodigoSituacaoTributaria::from_u16(50),
        natureza_bc: NaturezaBaseCalculo::from_u16(1),
        registro: "C170".into(),
        valor_item: Some(dec!(100)),
        valor_bc,
        ..Default::default()
    }
}

#[test]
fn soma_preserva_ausencia_e_zero_real() {
    assert_eq!(somar_opt(None, None), None);
    assert_eq!(somar_opt(None, Some(dec!(0))), Some(dec!(0)));
    assert_eq!(somar_opt(Some(dec!(1)), Some(dec!(2))), Some(dec!(3)));
}

#[test]
fn consolidacao_cst_nao_inventa_zero() {
    let (_, linhas) = consolidar_operacoes_por_cst(&[linha(None)]).expect("consolidação");

    assert!(!linhas.is_empty());
    for l in linhas {
        assert_eq!(l.valor_item, Some(dec!(100)));
        assert_eq!(l.valor_bc, None);
        assert_eq!(l.valor_pis, None);
        assert_eq!(l.valor_cofins, None);
    }
}

#[test]
fn consolidacao_cst_mantem_zero_declarado() {
    let (_, linhas) = consolidar_operacoes_por_cst(&[linha(Some(dec!(0)))]).expect("consolidação");

    assert!(linhas.iter().all(|l| l.valor_bc == Some(dec!(0))));
}

#[test]
fn analise_dos_creditos_sem_rateio_fica_vazia() {
    let (_, _, linhas) =
        consolidar_natureza_da_base_de_calculo(&AppConfig::default(), &[linha(None)])
            .expect("consolidação");

    assert!(!linhas.is_empty());
    for l in linhas {
        assert_eq!(l.valor_bc, None);
        assert_eq!(l.valor_rbnc_trib, None);
        assert_eq!(l.valor_rbnc_ntrib, None);
        assert_eq!(l.valor_rbnc_exp, None);
        assert_eq!(l.valor_rb_cum, None);
    }
}

#[test]
fn parcela_cumulativa_inexistente_e_ausente() {
    let mut valores = Valores::new(None, Some(dec!(100)));
    valores.valor_rbnc_trib = Some(dec!(100));

    assert_eq!(valores.calcular_rb_cumulativa(), None);
    assert_eq!(Valores::new(None, None).calcular_rb_cumulativa(), None);
}
