use super::*;
use crate::GrupoDeContas;

fn reg_0000_ficticio(cnpj: &str, nome: &str) -> Bloco0 {
    Bloco0::R0000(Registro0000 {
        nivel: 0,
        bloco: '0',
        registro: "0000".into(),
        line_number: 1,
        cod_ver: Some(6),
        tipo_escrit: Some(0),
        ind_sit_esp: None,
        num_rec_anterior: None,
        dt_ini: NaiveDate::from_ymd_opt(2024, 3, 1).unwrap(),
        dt_fin: NaiveDate::from_ymd_opt(2024, 3, 31).unwrap(),
        nome: Some(Arc::from(nome)),
        cnpj: Arc::from(cnpj),
        uf: Some(Arc::from("SP")),
        cod_mun: None,
        suframa: None,
        ind_nat_pj: None,
        ind_ativ: None,
    })
}

fn reg_0150_ficticio(line: usize, cod_part: &str, cnpj: &str, nome: &str) -> Bloco0 {
    Bloco0::R0150(Registro0150 {
        nivel: 3,
        bloco: '0',
        registro: "0150".into(),
        line_number: line,
        cod_part: Some(Arc::from(cod_part)),
        nome: Some(Arc::from(nome)),
        cod_pais: None,
        cnpj: Some(Arc::from(cnpj)),
        cpf: None,
        ie: None,
        cod_mun: None,
        suframa: None,
        end: None,
        num: None,
        compl: None,
        bairro: None,
    })
}

#[test]
fn sped_context_resolve_estabelecimentos_contas_e_fallback_por_cnpj_base() -> EFDResult<()> {
    let bloco_0 = vec![
        reg_0000_ficticio("12345678000195", "MATRIZ FICTICIA LTDA"),
        Bloco0::R0140(Registro0140 {
            nivel: 2,
            bloco: '0',
            registro: "0140".into(),
            line_number: 2,
            cod_est: Some(Arc::from("FILIAL_02")),
            nome: Some(Arc::from("FILIAL FICTICIA")),
            cnpj: Some(Arc::from("12345678000276")),
            uf: None,
            ie: None,
            cod_mun: None,
            im: None,
            suframa: None,
        }),
        reg_0150_ficticio(3, "P1", "11222333000181", "FORNECEDOR ALFA"),
        reg_0150_ficticio(4, "P2", "11222333000262", "FORNECEDOR ALFA"),
        reg_0150_ficticio(5, "P3", "11222333000343", "FORNECEDOR BETA"),
        Bloco0::R0450(Registro0450 {
            nivel: 3,
            bloco: '0',
            registro: "0450".into(),
            line_number: 6,
            cod_inf: Some(Arc::from("INF1")),
            txt: Some(Arc::from("OBS FICTICIA")),
        }),
        Bloco0::R0500(Registro0500 {
            nivel: 2,
            bloco: '0',
            registro: "0500".into(),
            line_number: 7,
            dt_alt: None,
            cod_nat_cc: Some(GrupoDeContas::ContasDeResultado),
            ind_cta: None,
            nivel_conta: None,
            cod_cta: Some(Arc::from("CTA1")),
            nome_cta: Some(Arc::from("DESPESA FICTICIA")),
            cod_cta_ref: None,
            cnpj_est: None,
        }),
    ];

    let ctx = SpedContext::new(bloco_0, Path::new("ficticio.txt"))?;

    assert_eq!(
        ctx.obter_nome_do_estabelecimento(&Arc::from("12345678000276"))
            .as_deref(),
        Some("FILIAL FICTICIA")
    );
    assert_eq!(
        ctx.obter_nome_do_estabelecimento(&Arc::from("99999999000100"))
            .as_deref(),
        Some("MATRIZ FICTICIA LTDA")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000181").as_deref(),
        Some("FORNECEDOR ALFA")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333009999").as_deref(),
        Some("FORNECEDOR ALFA")
    );
    assert_eq!(
        ctx.complementar.get(&Arc::from("INF1")).map(AsRef::as_ref),
        Some("OBS FICTICIA")
    );
    assert_eq!(
        ctx.contabil.get(&Arc::from("CTA1")).map(AsRef::as_ref),
        Some("04 - Contas de Resultado: DESPESA FICTICIA")
    );
    Ok(())
}

/// Contexto fictício com um 0150 para cada par (CNPJ, nome).
fn contexto_com(cadastros: &[(&str, &str)]) -> EFDResult<SpedContext> {
    let bloco_0 = cadastros
        .iter()
        .enumerate()
        .map(|(i, (cnpj, nome))| reg_0150_ficticio(i + 1, &format!("P{i:03}"), cnpj, nome))
        .collect();
    SpedContext::new(bloco_0, Path::new("ficticio.txt"))
}

#[test]
fn cadastros_repetidos_do_mesmo_cnpj_contam_todos() -> EFDResult<()> {
    let cnpj = "11222333000181";
    let ctx = contexto_com(&[
        (cnpj, "ALFA LTDA"),
        (cnpj, "ALFA LTDA"),
        (cnpj, "BETA LTDA"),
    ])?;
    assert_eq!(ctx.obter_nome_por_cnpj(cnpj).as_deref(), Some("ALFA LTDA"));
    Ok(())
}

#[test]
fn empate_de_nomes_fica_sem_nome() -> EFDResult<()> {
    let ctx = contexto_com(&[
        ("11222333000181", "ALFA LTDA"),
        ("11222333000262", "BETA LTDA"),
    ])?;
    assert_eq!(ctx.obter_nome_por_cnpj("11222333000343"), None);
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000262").as_deref(),
        Some("BETA LTDA")
    );
    Ok(())
}

#[test]
fn pontuacao_e_espacos_nao_dividem_os_votos() -> EFDResult<()> {
    let ctx = contexto_com(&[
        ("11222333000181", "ALFA S.A."),
        ("11222333000262", "Alfa  S/A"),
        ("11222333000343", "ZETA LTDA"),
    ])?;
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000424").as_deref(),
        Some("ALFA S.A.")
    );
    Ok(())
}

#[test]
fn cpf_diferente_no_digito_nao_herda_o_nome() -> EFDResult<()> {
    let Bloco0::R0150(mut r) = reg_0150_ficticio(1, "P001", "", "PESSOA FICTICIA") else {
        unreachable!()
    };
    r.cnpj = None;
    r.cpf = Some(Arc::from("12345678901"));
    let ctx = SpedContext::new(vec![Bloco0::R0150(r)], Path::new("ficticio.txt"))?;

    assert_eq!(
        ctx.obter_nome_por_cpf("12345678901").as_deref(),
        Some("PESSOA FICTICIA")
    );
    assert_eq!(ctx.obter_nome_por_cpf("12345678999"), None);
    Ok(())
}
