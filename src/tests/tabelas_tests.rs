use super::*;

#[test]
fn write_descricao_com_codigo_equivale_a_descricao_com_codigo() {
    for cred in [
        TipoDeCredito::AliquotaBasica,
        TipoDeCredito::Importacao,
        TipoDeCredito::Outros,
    ] {
        let mut buf = String::new();
        cred.write_descricao_com_codigo(&mut buf).unwrap();
        assert_eq!(buf, cred.descricao_com_codigo());
    }

    for nat in [
        NaturezaBaseCalculo::AquisicaoBensRevenda,
        NaturezaBaseCalculo::EstoqueAberturaBens,
        NaturezaBaseCalculo::AjusteAcrescimoPis,
        NaturezaBaseCalculo::SaldoDisponivelCofins,
    ] {
        let mut buf = String::new();
        nat.write_descricao_com_codigo(&mut buf).unwrap();
        assert_eq!(buf, nat.descricao_com_codigo());
        if nat.code() <= 18 {
            assert!(buf.starts_with(&format!("{:02} - ", nat.code())));
        } else {
            assert_eq!(buf, nat.to_string());
        }
    }

    for cst in [
        CodigoSituacaoTributaria::OperTribAliqBasica,
        CodigoSituacaoTributaria::CredVincExclRecTribMI,
        CodigoSituacaoTributaria::OutrasOper,
    ] {
        let mut buf = String::new();
        cst.write_descricao_com_codigo(&mut buf).unwrap();
        assert_eq!(buf, cst.descricao_com_codigo());
        assert!(buf.starts_with(&format!("{:02} - ", cst.code())));
    }
}

#[test]
fn obter_natureza_da_bc_respeita_faixa_de_credito() {
    assert_eq!(
        obter_natureza_da_bc(
            Some(1102),
            Some(CodigoSituacaoTributaria::CredVincExclRecTribMI)
        ),
        Some(NaturezaBaseCalculo::AquisicaoBensRevenda)
    );
    assert_eq!(
        obter_natureza_da_bc(Some(1102), Some(CodigoSituacaoTributaria::AqSemCred)),
        None
    );
    assert_eq!(
        obter_natureza_da_bc(
            Some(5102),
            Some(CodigoSituacaoTributaria::OperTribAliqBasica)
        ),
        None
    );
}

#[test]
fn option_traits_de_cst_e_natureza_retornam_some_ou_none() {
    assert_eq!(None::<NaturezaBaseCalculo>.descricao(), None);
    assert!(
        Some(NaturezaBaseCalculo::AquisicaoBensRevenda)
            .descricao()
            .is_some()
    );

    assert_eq!(None::<CodigoSituacaoTributaria>.descricao(), None);
    assert!(
        Some(CodigoSituacaoTributaria::OperTribAliqBasica)
            .descricao()
            .is_some()
    );
}
