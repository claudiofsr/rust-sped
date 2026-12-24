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

fn reg_0150_completo(
    line: usize,
    cod_part: &str,
    cnpj: Option<&str>,
    cpf: Option<&str>,
    nome: Option<&str>,
) -> Bloco0 {
    Bloco0::R0150(Registro0150 {
        nivel: 3,
        bloco: '0',
        registro: "0150".into(),
        line_number: line,
        cod_part: Some(Arc::from(cod_part)),
        nome: nome.map(Arc::from),
        cod_pais: None,
        cnpj: cnpj.map(Arc::from),
        cpf: cpf.map(Arc::from),
        ie: None,
        cod_mun: None,
        suframa: None,
        end: None,
        num: None,
        compl: None,
        bairro: None,
    })
}

fn reg_0150_ficticio(line: usize, cod_part: &str, cnpj: &str, nome: &str) -> Bloco0 {
    reg_0150_completo(line, cod_part, Some(cnpj), None, Some(nome))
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
fn empate_de_nomes_escolhe_ordem_alfanumerica() -> EFDResult<()> {
    // "ZETA LTDA" é cadastrado primeiro, mas no empate no CNPJ base (11222333)
    // vence "ALFA LTDA" por ordem alfanumérica.
    let ctx = contexto_com(&[
        ("11222333000181", "ZETA LTDA"),
        ("11222333000262", "ALFA LTDA"),
    ])?;
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000343").as_deref(),
        Some("ALFA LTDA")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000181").as_deref(),
        Some("ZETA LTDA")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000262").as_deref(),
        Some("ALFA LTDA")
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
    let r = reg_0150_completo(
        1,
        "P001",
        None,
        Some("12345678901"),
        Some("PESSOA FICTICIA"),
    );
    let ctx = SpedContext::new(vec![r], Path::new("ficticio.txt"))?;

    assert_eq!(
        ctx.obter_nome_por_cpf("12345678901").as_deref(),
        Some("PESSOA FICTICIA")
    );
    assert_eq!(ctx.obter_nome_por_cpf("12345678999"), None);
    Ok(())
}

/// cargo test -- --show-output sped_context
#[test]
fn passo_a_passo_didatico_consolidar_nomes_mais_frequentes() -> EFDResult<()> {
    // 20 entradas COD_PART (15 CNPJs: P01..P15 e 5 CPFs: P16..P20):
    // - P01/P02: ignorados (NOME ausente e NOME só com pontuação)
    // - P03..P09 (base 11222333): normalização ("Alfa  S.A." / "ALFA S/A"), empate ("Amaro Ltda" vs "Beta Ltda")
    //   e diferença entre grafia da filial ("ALFA-S.A.") e grafia vencedora da base ("Alfa  S.A.")
    // - P10..P14 (base 22333444): disputa entre matriz e filial ("Delta Logistica" x "Gama Transportes")
    // - P15 (base 44555666): CNPJ único sem disputa
    // - P16..P20 (5 CPFs): voto único, normalização de espaços/caixa e empate alfanumérico em CPF
    let bloco_0 = vec![
        reg_0150_completo(1, "P01", Some("11222333000181"), None, None),
        reg_0150_completo(2, "P02", Some("11222333000181"), None, Some("---")),
        reg_0150_completo(
            3,
            "P03",
            Some("11222333000181"),
            None,
            Some("Zeta Comercio Ltda"),
        ),
        reg_0150_completo(4, "P04", Some("11222333000262"), None, Some("Alfa  S.A.")),
        reg_0150_completo(5, "P05", Some("11222333000262"), None, Some("ALFA S/A")),
        reg_0150_completo(
            6,
            "P06",
            Some("11222333000262"),
            None,
            Some("Alfa Comercio"),
        ),
        reg_0150_completo(7, "P07", Some("11222333000343"), None, Some("Beta Ltda")),
        reg_0150_completo(8, "P08", Some("11222333000343"), None, Some("Amaro Ltda")),
        reg_0150_completo(9, "P09", Some("11222333000424"), None, Some("ALFA-S.A.")),
        reg_0150_completo(
            10,
            "P10",
            Some("22333444000181"),
            None,
            Some("Delta Logistica"),
        ),
        reg_0150_completo(
            11,
            "P11",
            Some("22333444000181"),
            None,
            Some("Gama Transportes"),
        ),
        reg_0150_completo(
            12,
            "P12",
            Some("22333444000181"),
            None,
            Some("DELTA LOGISTICA"),
        ),
        reg_0150_completo(
            13,
            "P13",
            Some("22333444000262"),
            None,
            Some("Gama  Transportes"),
        ),
        reg_0150_completo(
            14,
            "P14",
            Some("22333444000262"),
            None,
            Some("GAMA-TRANSPORTES"),
        ),
        reg_0150_completo(
            15,
            "P15",
            Some("44555666000181"),
            None,
            Some("Omega Servicos"),
        ),
        reg_0150_completo(16, "P16", None, Some("12345678901"), Some("Maria Silva")),
        reg_0150_completo(17, "P17", None, Some("11144477735"), Some("Joao Souza")),
        reg_0150_completo(18, "P18", None, Some("11144477735"), Some("JOAO  SOUZA")),
        reg_0150_completo(19, "P19", None, Some("22255588846"), Some("Carlos Lima")),
        reg_0150_completo(20, "P20", None, Some("22255588846"), Some("Ana Paula")),
    ];

    let ctx = SpedContext::new(bloco_0, Path::new("didatico.txt"))?;
    assert_eq!(ctx.participantes.len(), 20);

    println!("\n======================================================================");
    println!("PASSO A PASSO: consolidar_nomes_mais_frequentes (20 COD_PART)");
    println!("======================================================================");

    println!("\n[PASSO 0] Participantes armazenados no BTreeMap (ordenados por COD_PART):");
    println!(
        "  {:<8} | {:<14} | {:<11} | {}",
        "COD_PART", "CNPJ", "CPF", "NOME"
    );
    println!("  ---------+----------------+-------------+-------------------");
    for (cod_part, reg) in &ctx.participantes {
        println!(
            "  {:<8} | {:<14} | {:<11} | {}",
            cod_part,
            reg.cnpj.as_deref().unwrap_or("-"),
            reg.cpf.as_deref().unwrap_or("-"),
            reg.nome.as_deref().unwrap_or("<ausente>")
        );
    }

    struct VotoDidatico<'a> {
        documento: CompactString,
        nome_normalizado: CompactString,
        ordem_cadastro: usize,
        nome_original: &'a Arc<str>,
    }

    let mut votos = Vec::with_capacity(2 * ctx.participantes.len());

    println!("\n[PASSO 1] Normalizacao de nomes e geracao de votos:");
    for (ordem_cadastro, (cod_part, reg)) in ctx.participantes.iter().enumerate() {
        let Some(nome_original) = &reg.nome else {
            println!("  [{ordem_cadastro:02}] {cod_part}: ignorado (NOME ausente)");
            continue;
        };

        let nome_normalizado: CompactString = nome_original
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_uppercase)
            .collect();
        if nome_normalizado.is_empty() {
            println!(
                "  [{ordem_cadastro:02}] {cod_part}: ignorado (\"{nome_original}\" ficou vazio apos normalizacao)"
            );
            continue;
        }

        let cnpj = reg.cnpj.as_deref().and_then(Cnpj::new);
        let cpf = reg.cpf.as_deref().and_then(Cpf::new);
        let documentos: Vec<&str> = cnpj
            .iter()
            .flat_map(|c| [c.as_str(), c.base()])
            .chain(cpf.iter().map(Cpf::as_str))
            .collect();

        println!(
            "  [{ordem_cadastro:02}] {cod_part}: {nome_original:<18} -> normalizado={nome_normalizado:<16} | documentos={documentos:?}"
        );

        for documento in documentos {
            votos.push(VotoDidatico {
                documento: CompactString::from(documento),
                nome_normalizado: nome_normalizado.clone(),
                ordem_cadastro,
                nome_original,
            });
        }
    }

    votos.par_sort_unstable_by(|a, b| {
        (&a.documento, &a.nome_normalizado, a.ordem_cadastro).cmp(&(
            &b.documento,
            &b.nome_normalizado,
            b.ordem_cadastro,
        ))
    });

    println!("\n[PASSO 2] Votos ordenados por (documento, nome_normalizado, ordem_cadastro):");
    println!(
        "  {:<3} | {:<14} | {:<16} | {:<5} | {}",
        "#", "documento", "nome_normalizado", "ordem", "nome_original"
    );
    println!("  ----+----------------+------------------+-------+-------------------");
    for (idx, v) in votos.iter().enumerate() {
        let linha = format!("#{idx:02}");
        println!(
            "  {:<3} | {:<14} | {:<16} | {:>5} | {}",
            linha, v.documento, v.nome_normalizado, v.ordem_cadastro, v.nome_original
        );
    }

    println!("\n[PASSO 3] Agrupamento por documento, contagem e desempate alfanumerico:");
    let resultado_didatico: HashMap<CompactString, Arc<str>> = votos
        .chunk_by(|a, b| a.documento == b.documento)
        .filter_map(|votos_do_documento| {
            let doc = &votos_do_documento[0].documento;
            println!("  Documento {doc}:");
            println!(
                "    {:<16} | {:<5} | {:<10} | {}",
                "candidato", "votos", "chave_min", "grafias"
            );
            println!(
                "    -----------------+-------+------------+-----------------------------------------------"
            );

            for grupo in votos_do_documento.chunk_by(|a, b| a.nome_normalizado == b.nome_normalizado)
            {
                let originais: Vec<_> = grupo
                    .iter()
                    .map(|v| format!("{} (ordem {})", v.nome_original, v.ordem_cadastro))
                    .collect();
                let chave_min = format!("{:?}", std::cmp::Reverse(grupo.len()));
                println!(
                    "    {:<16} | {:>5} | {:<10} | {originais:?}",
                    grupo[0].nome_normalizado,
                    grupo.len(),
                    chave_min
                );
            }

            let grupo_vencedor = votos_do_documento
                .chunk_by(|a, b| a.nome_normalizado == b.nome_normalizado)
                .min_by_key(|votos_do_nome| std::cmp::Reverse(votos_do_nome.len()))?;
            let primeiro_voto = grupo_vencedor.first()?;

            println!(
                "    => VENCEDOR: \"{}\" (normalizado={}, {} voto(s), ordem={})\n",
                primeiro_voto.nome_original,
                primeiro_voto.nome_normalizado,
                grupo_vencedor.len(),
                primeiro_voto.ordem_cadastro
            );

            Some((
                primeiro_voto.documento.clone(),
                Arc::clone(primeiro_voto.nome_original),
            ))
        })
        .collect();

    println!("[PASSO 4] Mapa final consolidado (documento -> nome_eleito):");
    println!("  {:<14} | {}", "documento", "nome_eleito");
    println!("  ---------------+-------------------");
    let ordenado_para_exibir: BTreeMap<_, _> = resultado_didatico.iter().collect();
    for (doc, nome) in ordenado_para_exibir {
        println!("  {doc:<14} | {nome}");
    }
    println!("======================================================================\n");

    // Garante que o passo a passo reproduz exatamente a implementação real do SpedContext.
    assert_eq!(
        resultado_didatico,
        SpedContext::consolidar_nomes_mais_frequentes(&ctx.participantes)
    );
    assert_eq!(resultado_didatico, ctx.nomes_por_documento);

    // CNPJs exatos e fallback por CNPJ base
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000181").as_deref(),
        Some("Zeta Comercio Ltda")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000262").as_deref(),
        Some("Alfa  S.A.")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000343").as_deref(),
        Some("Amaro Ltda")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333000424").as_deref(),
        Some("ALFA-S.A.")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("11222333009999").as_deref(),
        Some("Alfa  S.A.")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("22333444000181").as_deref(),
        Some("Delta Logistica")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("22333444000262").as_deref(),
        Some("Gama  Transportes")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("22333444009999").as_deref(),
        Some("Gama Transportes")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("44555666000181").as_deref(),
        Some("Omega Servicos")
    );
    assert_eq!(
        ctx.obter_nome_por_cnpj("44555666009999").as_deref(),
        Some("Omega Servicos")
    );

    // CPFs exatos (sem fallback por prefixo)
    assert_eq!(
        ctx.obter_nome_por_cpf("12345678901").as_deref(),
        Some("Maria Silva")
    );
    assert_eq!(
        ctx.obter_nome_por_cpf("11144477735").as_deref(),
        Some("Joao Souza")
    );
    assert_eq!(
        ctx.obter_nome_por_cpf("22255588846").as_deref(),
        Some("Ana Paula")
    );
    assert_eq!(ctx.obter_nome_por_cpf("12345678999"), None);

    Ok(())
}
