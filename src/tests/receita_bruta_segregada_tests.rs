use super::*;

fn chave_saida(
    cst: CodigoSituacaoTributaria,
    cfop: Option<u16>,
    aliq_pis: Option<Decimal>,
    aliq_cofins: Option<Decimal>,
) -> Chaves {
    Chaves {
        cnpj_base: "00.000.000".into(),
        ano: Some(2024),
        trimestre: Some(1),
        mes: Some(MesesDoAno::Janeiro),
        cst: Some(cst),
        cfop,
        aliq_pis,
        aliq_cofins,
        ..Default::default()
    }
}

#[test]
fn segrega_receita_nao_cumulativa_e_omite_total_quando_100_por_cento() -> EFDResult<()> {
    let mut mapa = HashMap::new();
    mapa.insert(
        chave_saida(
            CodigoSituacaoTributaria::OperTribAliqBasica,
            Some(5102),
            Some(dec!(1.65)),
            Some(dec!(7.60)),
        ),
        Valores::new(Some(dec!(600.00)), Some(dec!(600.00))),
    );
    mapa.insert(
        chave_saida(
            CodigoSituacaoTributaria::OperTribAliqZero,
            Some(5102),
            Some(Decimal::ZERO),
            Some(Decimal::ZERO),
        ),
        Valores::new(Some(dec!(150.00)), Some(dec!(150.00))),
    );
    mapa.insert(
        chave_saida(
            CodigoSituacaoTributaria::OperTribAliqZero,
            Some(7101),
            Some(Decimal::ZERO),
            Some(Decimal::ZERO),
        ),
        Valores::new(Some(dec!(250.00)), Some(dec!(250.00))),
    );

    let linhas = apurar_receita_bruta(&mapa)?;
    assert!(
        linhas
            .iter()
            .all(|l| l.rec_bruta != Some(ReceitaBruta::RbTotal)),
        "RbTotal deve ser omitido quando RbncTot == 100%"
    );

    let pct_de = |tipo: ReceitaBruta| {
        linhas
            .iter()
            .find(|l| l.rec_bruta == Some(tipo))
            .and_then(|l| l.pct)
    };
    assert_eq!(pct_de(ReceitaBruta::RbnTrmi), Some(dec!(60.0)));
    assert_eq!(pct_de(ReceitaBruta::RbnNtmi), Some(dec!(15.0)));
    assert_eq!(pct_de(ReceitaBruta::RbnExpo), Some(dec!(25.0)));
    assert_eq!(pct_de(ReceitaBruta::RbncTot), Some(dec!(100.0)));
    Ok(())
}

#[test]
fn segrega_receita_mista_mantem_total_e_cumulativa() -> EFDResult<()> {
    let mut mapa = HashMap::new();
    mapa.insert(
        chave_saida(
            CodigoSituacaoTributaria::OperTribAliqBasica,
            Some(5102),
            Some(dec!(1.65)),
            Some(dec!(7.60)),
        ),
        Valores::new(Some(dec!(800.00)), Some(dec!(800.00))),
    );
    mapa.insert(
        chave_saida(
            CodigoSituacaoTributaria::OperTribAliqBasica,
            Some(5102),
            Some(dec!(0.65)),
            Some(dec!(3.00)),
        ),
        Valores::new(Some(dec!(200.00)), Some(dec!(200.00))),
    );

    let linhas = apurar_receita_bruta(&mapa)?;
    let pct_de = |tipo: ReceitaBruta| {
        linhas
            .iter()
            .find(|l| l.rec_bruta == Some(tipo))
            .and_then(|l| l.pct)
    };
    assert_eq!(pct_de(ReceitaBruta::RbncTot), Some(dec!(80.0)));
    assert_eq!(pct_de(ReceitaBruta::RbCumul), Some(dec!(20.0)));
    assert_eq!(pct_de(ReceitaBruta::RbTotal), Some(dec!(100.0)));
    Ok(())
}

#[test]
fn cst_fora_da_receita_bruta_retorna_erro_especifico() {
    let mut mapa = HashMap::new();
    mapa.insert(
        chave_saida(
            CodigoSituacaoTributaria::CredVincExclRecTribMI,
            Some(1102),
            Some(dec!(1.65)),
            Some(dec!(7.60)),
        ),
        Valores::new(Some(dec!(100.00)), Some(dec!(100.00))),
    );

    let erro = apurar_receita_bruta(&mapa).unwrap_err();
    assert!(matches!(erro, EFDError::InvalidCstRBNC { .. }));
}
