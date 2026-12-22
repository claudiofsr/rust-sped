use super::*;

/// Verifica se a estrutura do CLI está íntegra e sem conflitos de nomes/flags.
#[test]
fn verify_cli() {
    use clap::CommandFactory;
    Arguments::command().debug_assert()
}

#[test]
fn dependencias_de_flags_no_cli() {
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-s", "--concat-csv"]).is_err());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-p", "--concat-csv"]).is_err());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-s", "-p", "--concat-csv"]).is_ok());

    assert!(Arguments::try_parse_from(["efd", "-f"]).is_ok());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "--mem-factor", "4"]).is_ok());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-s", "--mem-factor", "4"]).is_ok());
}

#[test]
fn keys_exige_range_e_nao_combina_com_find_nem_debug() {
    assert!(Arguments::try_parse_from(["efd", "-k"]).is_err());
    assert!(Arguments::try_parse_from(["efd", "--keys"]).is_err());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k"]).is_ok());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "--keys"]).is_ok());
    assert!(Arguments::try_parse_from(["efd", "-kr", "1"]).is_ok());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k", "-f"]).is_err());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k", "-d"]).is_err());
}

#[test]
fn keys_combina_com_filtros_stream_e_aceita_flags_de_arquivo() {
    let args = Arguments::try_parse_from(["efd", "-r", "1", "-k", "-o", "-e", "-s"]).unwrap();
    assert!(args.keys && args.operacoes_de_creditos && args.excluir_saidas && args.stream);

    // Excel/CSV não conflitam no parse: a desativação é feita em `AppConfig`.
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k", "-p", "-n"]).is_ok());

    let sem_keys = Arguments::try_parse_from(["efd", "-r", "1"]).unwrap();
    assert!(!sem_keys.keys);
}

#[test]
fn keys_sem_y_fica_none_e_com_y_define_limite() {
    let sem_y = Arguments::try_parse_from(["efd", "-r", "1", "-k"]).unwrap();
    assert!(sem_y.keys);
    assert_eq!(sem_y.keys_lines, None);

    let curto = Arguments::try_parse_from(["efd", "-r", "1", "-ky", "999"]).unwrap();
    assert!(curto.keys);
    assert_eq!(curto.keys_lines, Some(999));

    let longo =
        Arguments::try_parse_from(["efd", "-r", "1", "--keys", "--keys-lines", "250"]).unwrap();
    assert!(longo.keys);
    assert_eq!(longo.keys_lines, Some(250));

    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-ky", "0"]).is_err());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-y", "10"]).is_err());
}

#[test]
fn keys_lines_opcional_suporta_cluster_kyopnr_e_valor_explicito() {
    // Sem -y: arquivo único novo/chaves.txt
    let sem_y = Arguments::try_parse_norm(["efd", "-kopnr", "1", "3"]).unwrap();
    assert!(sem_y.keys);
    assert_eq!(sem_y.keys_lines, None);
    assert_eq!(sem_y.range, Some(vec![1, 3]));

    // Cluster -kyopnr: -y sem valor explícito assume 999
    let cluster = Arguments::try_parse_norm(["efd", "-kyopnr", "1", "3"]).unwrap();
    assert!(cluster.keys);
    assert!(cluster.operacoes_de_creditos);
    assert!(cluster.print_csv);
    assert!(cluster.no_excel);
    assert_eq!(cluster.keys_lines, Some(999));
    assert_eq!(cluster.range, Some(vec![1, 3]));

    // -y isolado no fim ou --keys-lines sem número assume 999
    let y_fim = Arguments::try_parse_norm(["efd", "-kopnr", "1", "3", "-y"]).unwrap();
    assert_eq!(y_fim.keys_lines, Some(999));

    let longo_sem_n =
        Arguments::try_parse_norm(["efd", "-kopnr", "1", "3", "--keys-lines"]).unwrap();
    assert_eq!(longo_sem_n.keys_lines, Some(999));

    // Valor explícito altera o padrão 999
    let y_5000 = Arguments::try_parse_norm(["efd", "-kopnr", "1", "3", "-y", "5000"]).unwrap();
    assert_eq!(y_5000.keys_lines, Some(5000));

    let ky_colado = Arguments::try_parse_norm(["efd", "-ky5000", "-r", "1", "3"]).unwrap();
    assert_eq!(ky_colado.keys_lines, Some(5000));

    let longo_eq =
        Arguments::try_parse_norm(["efd", "-kopnr", "1", "3", "--keys-lines=5000"]).unwrap();
    assert_eq!(longo_eq.keys_lines, Some(5000));

    // -y continua exigindo -k e rejeitando 0
    assert!(Arguments::try_parse_norm(["efd", "-r", "1", "-y"]).is_err());
    assert!(Arguments::try_parse_norm(["efd", "-kopnr", "1", "3", "-y", "0"]).is_err());
}

/// cargo test -- --show-output help_e_exemplos
#[test]
fn help_omite_exemplos_e_flag_exemplos_exibe_casos_completos() {
    let short_help = Arguments::command().render_help().to_string();
    let long_help = Arguments::command().render_long_help().to_string();
    assert!(!short_help.contains("Exemplos:"));
    assert!(!long_help.contains("efd-contribuicoes -cr 1 3"));
    assert!(short_help.contains("-X, --exemplos"));

    let exemplos = Arguments::formatar_exemplos();
    for trecho in [
        "efd-contribuicoes v",
        "EXEMPLOS TÍPICOS E COMPLETOS DE USO (dados fictícios)",
        "-kyor 1 3",
        "-y 5000",
        "--concat-csv",
        "constant-memory",
        "join_with_assignments",
    ] {
        assert!(exemplos.contains(trecho), "ausente em -X: {trecho}");
    }

    let curto = Arguments::try_parse_from(["efd", "-X"]).unwrap();
    let longo = Arguments::try_parse_from(["efd", "--exemplos"]).unwrap();
    let padrao = Arguments::try_parse_from(["efd", "-f"]).unwrap();
    assert!(curto.exemplos && longo.exemplos && !padrao.exemplos);
}

/// O nome do executável vem do `Cargo.toml` e usa hífen.
#[test]
fn nome_do_executavel_segue_o_pacote() {
    use clap::CommandFactory;
    assert_eq!(Arguments::command().get_name(), "efd-contribuicoes");
}

#[test]
fn ajuda_em_portugues_e_organizada_em_secoes() {
    use clap::CommandFactory;
    let ajuda = Arguments::command().render_long_help().to_string();
    for trecho in [
        "Uso: efd-contribuicoes [OPÇÕES]",
        "Seleção de arquivos:",
        "Filtros e rateio:",
        "Arquivos de saída:",
        "Chaves de acesso:",
        "Modo streaming:",
        "Memória e paralelismo:",
        "Geral:",
        "--clear-terminal",
    ] {
        assert!(ajuda.contains(trecho), "ausente na ajuda: {trecho}");
    }
    assert!(!ajuda.contains("Options:"));
}

#[test]
fn flags_de_ajuda_versao_e_limpeza() {
    use clap::error::ErrorKind;
    for (flag, esperado) in [
        ("-h", ErrorKind::DisplayHelp),
        ("--help", ErrorKind::DisplayHelp),
        ("-V", ErrorKind::DisplayVersion),
        ("--version", ErrorKind::DisplayVersion),
    ] {
        let erro = Arguments::try_parse_from(["efd", flag]).unwrap_err();
        assert_eq!(erro.kind(), esperado, "{flag}");
    }
    assert!(Arguments::try_parse_from(["efd", "--clear-terminal", "-f"]).is_ok());
    assert!(Arguments::try_parse_from(["efd", "--clear_terminal", "-f"]).is_err());
}
