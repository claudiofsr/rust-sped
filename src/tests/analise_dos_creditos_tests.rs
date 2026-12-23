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
fn struct_sum() {
    // cargo test
    let val_a = Valores {
        valor_item: Some(dec!(1.2)),
        valor_bc: Some(dec!(1.2)),
        valor_rbnc_trib: Some(dec!(0.2)),
        valor_rbnc_ntrib: Some(dec!(0.2)),
        valor_rbnc_exp: Some(dec!(0.2)),
        valor_rb_cum: Some(dec!(0.2)),
    };
    let val_b = Valores {
        valor_item: Some(dec!(0.3)),
        valor_bc: Some(dec!(0.3)),
        valor_rbnc_trib: Some(dec!(1.3)),
        valor_rbnc_ntrib: Some(dec!(1.3)),
        valor_rbnc_exp: Some(dec!(1.3)),
        valor_rb_cum: Some(dec!(1.3)),
    };
    let val_c = Valores {
        valor_item: Some(dec!(3.5)),
        valor_bc: Some(dec!(3.5)),
        valor_rbnc_trib: Some(dec!(3.5)),
        valor_rbnc_ntrib: Some(dec!(3.5)),
        valor_rbnc_exp: Some(dec!(3.5)),
        valor_rb_cum: Some(dec!(3.5)),
    };
    let val_d = Valores {
        valor_item: Some(dec!(5.0)),
        valor_bc: Some(dec!(5.0)),
        valor_rbnc_trib: Some(dec!(5.0)),
        valor_rbnc_ntrib: Some(dec!(5.0)),
        valor_rbnc_exp: Some(dec!(5.0)),
        valor_rb_cum: Some(dec!(5.0)),
    };
    assert_eq!(val_a + val_b + val_c, val_d);
}

#[test]
fn struct_multiply() {
    // cargo test
    // cargo test -- --show-output struct_mul
    let val_a1 = Valores {
        valor_item: Some(dec!(1.0)),
        valor_bc: Some(dec!(1.0)),
        valor_rbnc_trib: Some(dec!(1.0)),
        valor_rbnc_ntrib: Some(dec!(1.0)),
        valor_rbnc_exp: Some(dec!(1.0)),
        valor_rb_cum: Some(dec!(1.0)),
    };

    let val_a5 = val_a1 * dec!(5.0);
    let val_a7 = val_a1.mul(dec!(7.0));

    let val_b = Valores {
        valor_item: Some(dec!(5.0)),
        valor_bc: Some(dec!(5.0)),
        valor_rbnc_trib: Some(dec!(5.0)),
        valor_rbnc_ntrib: Some(dec!(5.0)),
        valor_rbnc_exp: Some(dec!(5.0)),
        valor_rb_cum: Some(dec!(5.0)),
    };
    let val_c = Valores {
        valor_item: Some(dec!(7.0)),
        valor_bc: Some(dec!(7.0)),
        valor_rbnc_trib: Some(dec!(7.0)),
        valor_rbnc_ntrib: Some(dec!(7.0)),
        valor_rbnc_exp: Some(dec!(7.0)),
        valor_rb_cum: Some(dec!(7.0)),
    };

    assert_eq!(val_a5, val_b);
    assert_eq!(val_a7, val_c);

    println!("val_a1: {val_a1:#?}");
    println!("val_a5: {val_a5:#?}");
    println!("val_a7: {val_a7:#?}");
}

#[test]
fn hashmap_sum_values_by_key() {
    // cargo test -- --show-output hashmap_sum_values_by_key

    let mut docs_fiscais1 = DocsFiscais {
        ..Default::default()
    };
    docs_fiscais1.estabelecimento_cnpj = "12.345.678/0001-23".into();
    docs_fiscais1.tipo_de_operacao = Some(TipoDeOperacao::Entrada); // 1: Entrada
    docs_fiscais1.cst = Some(CodigoSituacaoTributaria::CredVincExclRecTribMI);
    docs_fiscais1.cfop = Some(1234);
    docs_fiscais1.tipo_de_credito = Some(TipoDeCredito::AliquotaBasica);
    docs_fiscais1.natureza_bc = NaturezaBaseCalculo::from_u16(7);
    docs_fiscais1.valor_item = Some(dec!(15.000));
    docs_fiscais1.valor_bc = Some(dec!(10.000));

    let mut docs_fiscais2 = DocsFiscais {
        ..Default::default()
    };
    docs_fiscais2.estabelecimento_cnpj = "12.345.678/0001-23".into();
    docs_fiscais2.tipo_de_operacao = Some(TipoDeOperacao::Entrada); // 1: Entrada
    docs_fiscais2.cst = Some(CodigoSituacaoTributaria::CredVincExclRecTribMI);
    docs_fiscais2.cfop = Some(2345);
    docs_fiscais2.tipo_de_credito = Some(TipoDeCredito::AliquotaBasica);
    docs_fiscais2.natureza_bc = NaturezaBaseCalculo::from_u16(12);
    docs_fiscais2.valor_item = Some(dec!(22.000));
    docs_fiscais2.valor_bc = Some(dec!(8.000));

    let mut docs_fiscais3 = DocsFiscais {
        ..Default::default()
    };
    docs_fiscais3.estabelecimento_cnpj = "12.345.678/0001-23".into();
    docs_fiscais3.tipo_de_operacao = Some(TipoDeOperacao::Entrada); // 1: Entrada
    docs_fiscais3.cst = Some(CodigoSituacaoTributaria::CredVincExclRecTribMI);
    docs_fiscais3.cfop = Some(3456);
    docs_fiscais3.tipo_de_credito = Some(TipoDeCredito::AliquotaBasica);
    docs_fiscais3.natureza_bc = NaturezaBaseCalculo::from_u16(12);
    docs_fiscais3.valor_item = Some(dec!(8.000));
    docs_fiscais3.valor_bc = Some(dec!(2.000));

    let mut docs_fiscais4 = DocsFiscais {
        ..Default::default()
    };
    docs_fiscais4.estabelecimento_cnpj = "12.345.678/0001-23".into();
    docs_fiscais4.tipo_de_operacao = Some(TipoDeOperacao::Entrada); // 1: Entrada
    docs_fiscais4.cst = Some(CodigoSituacaoTributaria::CredVincExclRecTribMI);
    docs_fiscais4.cfop = Some(4567);
    docs_fiscais4.tipo_de_credito = Some(TipoDeCredito::AliquotaBasica);
    docs_fiscais4.natureza_bc = NaturezaBaseCalculo::from_u16(7);
    docs_fiscais4.valor_item = Some(dec!(25.000));
    docs_fiscais4.valor_bc = Some(dec!(18.000));

    let mut docs_fiscais5 = DocsFiscais {
        ..Default::default()
    };
    docs_fiscais5.estabelecimento_cnpj = "12.345.678/0001-23".into();
    docs_fiscais5.tipo_de_operacao = Some(TipoDeOperacao::Entrada); // 1: Entrada
    docs_fiscais5.cst = Some(CodigoSituacaoTributaria::CredVincExclRecTribMI);
    docs_fiscais5.cfop = Some(5678);
    docs_fiscais5.tipo_de_credito = Some(TipoDeCredito::AliquotaBasica);
    docs_fiscais5.natureza_bc = NaturezaBaseCalculo::from_u16(7);
    docs_fiscais5.valor_item = Some(dec!(10.000));
    docs_fiscais5.valor_bc = Some(dec!(12.000));

    let linhas = vec![
        docs_fiscais1,
        docs_fiscais2,
        docs_fiscais3,
        docs_fiscais4,
        docs_fiscais5,
    ];

    let somas_nat: HashMap<Chaves, Valores> = consolidar_registros(
        &linhas,
        |line| line.entrada_de_credito() || line.saida_de_receita_bruta(),
        obter_chaves_valores,
    );

    println!("somas_nat: {somas_nat:#?}");

    let chaves1 = Chaves {
        cnpj_base: "12.345.678".into(),
        tipo_de_operacao: Some(TipoDeOperacao::Entrada),
        tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
        cst: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        natureza_bc: NaturezaBaseCalculo::from_u16(7),
        ..Default::default()
    };

    let valores1 = Valores::new(Some(dec!(50.00)), Some(dec!(40.00)));

    let chaves2 = Chaves {
        cnpj_base: "12.345.678".into(),
        tipo_de_operacao: Some(TipoDeOperacao::Entrada),
        tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
        cst: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
        natureza_bc: NaturezaBaseCalculo::from_u16(12),
        ..Default::default()
    };

    let valores2 = Valores::new(Some(dec!(30.00)), Some(dec!(10.00)));

    let hashmap = HashMap::from([(chaves1, valores1), (chaves2, valores2)]);

    assert_eq!(hashmap, somas_nat);
}

#[test]
fn ajuste_m100_sem_aliquota_percentual_classifica_como_pis() {
    let doc_pis = DocsFiscais {
        estabelecimento_cnpj: "12345678000195".into(),
        ano: Some(2024),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Janeiro),
        registro: "M100".into(),
        tipo_de_operacao: Some(TipoDeOperacao::AjusteAcrescimo),
        tipo_de_credito: Some(TipoDeCredito::AliquotaPorUnidadeProduto),
        cod_credito: "103".parse().ok(),
        aliq_pis: None,
        aliq_cofins: None,
        valor_item: Some(dec!(250.00)),
        ..Default::default()
    };

    let doc_cof = DocsFiscais {
        estabelecimento_cnpj: "12345678000195".into(),
        ano: Some(2024),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Janeiro),
        registro: "M500".into(),
        tipo_de_operacao: Some(TipoDeOperacao::AjusteReducao),
        tipo_de_credito: Some(TipoDeCredito::AliquotaPorUnidadeProduto),
        cod_credito: "103".parse().ok(),
        aliq_pis: None,
        aliq_cofins: None,
        valor_item: Some(dec!(-50.00)),
        ..Default::default()
    };

    let ajustes = distribuir_ajustes_rateados(&[doc_pis.clone(), doc_cof.clone()]);
    assert_eq!(ajustes.len(), 2);
    assert!(
        ajustes
            .keys()
            .any(|k| k.natureza_bc == Some(NaturezaBaseCalculo::AjusteAcrescimoPis))
    );
    assert!(
        ajustes
            .keys()
            .any(|k| k.natureza_bc == Some(NaturezaBaseCalculo::AjusteReducaoCofins))
    );

    // Verifica que o ajuste do M100 sem alíquota percentual propaga para o saldo de PIS (301), e não COFINS.
    let (_, _, analises) = finalizar_natureza(
        &AppConfig::default(),
        acumular_natureza(&[doc_pis, doc_cof]),
    )
    .unwrap();
    let saldo_pis = analises
        .iter()
        .find(|a| a.natureza_bc == Some(NaturezaBaseCalculo::SaldoDisponivelPis))
        .expect("deve apurar SaldoDisponivelPis");
    let saldo_cof = analises
        .iter()
        .find(|a| a.natureza_bc == Some(NaturezaBaseCalculo::SaldoDisponivelCofins))
        .expect("deve apurar SaldoDisponivelCofins");

    assert_eq!(saldo_pis.valor_rbnc_trib, Some(dec!(250.00)));
    assert_eq!(saldo_cof.valor_rbnc_trib, Some(dec!(-50.00)));
}

#[test]
fn ajuste_sem_registro_usa_fallback_de_aliquota() {
    let doc = DocsFiscais {
        estabelecimento_cnpj: "12345678000195".into(),
        registro: "".into(),
        tipo_de_operacao: Some(TipoDeOperacao::AjusteReducao),
        cod_credito: "101".parse().ok(),
        aliq_pis: Some(dec!(1.65)),
        valor_item: Some(dec!(-10.00)),
        ..Default::default()
    };

    let ajustes = distribuir_ajustes_rateados(&[doc]);
    let chave = ajustes.keys().next().unwrap();
    assert_eq!(
        chave.natureza_bc,
        Some(NaturezaBaseCalculo::AjusteReducaoPis)
    );
}

/// Regressão: a chave de ordenação omitia `cfop`; empates ficavam em ordem
/// arbitrária (`sort_unstable`), podendo variar entre execuções.
#[test]
fn ordenacao_desempata_por_cfop_de_forma_deterministica() {
    let mut mapa = HashMap::new();
    for cfop in [Some(5102u16), None, Some(1102)] {
        mapa.insert(
            Chaves {
                cnpj_base: "00.000.000".into(),
                ano: Some(2024),
                trimestre: Some(1),
                mes: Some(MesesDoAno::Janeiro),
                cfop,
                ..Default::default()
            },
            Valores::default(),
        );
    }
    let cfops: Vec<Option<u16>> = ordenar(mapa).iter().map(|(k, _)| k.cfop).collect();
    assert_eq!(cfops, vec![None, Some(1102), Some(5102)]);
}
