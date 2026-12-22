use super::*;

#[test]
fn modo_keys_desativa_excel_e_csv() {
    let config = AppConfig {
        keys: true,
        no_excel: false,
        print_csv: true,
        xlsx_mensal: true,
        concat_csv: true,
        ..Default::default()
    }
    .normalizar_modo_keys();

    assert!(config.keys);
    assert!(config.no_excel);
    assert!(!config.print_csv);
    assert!(!config.xlsx_mensal);
    assert!(!config.concat_csv);
}

#[test]
fn modo_keys_preserva_filtros_e_stream() {
    let config = AppConfig {
        keys: true,
        excluir_saidas: true,
        operacoes_de_creditos: true,
        stream: true,
        ..Default::default()
    }
    .normalizar_modo_keys();

    assert!(config.excluir_saidas && config.operacoes_de_creditos && config.stream);
}

#[test]
fn sem_keys_nada_muda() {
    let config = AppConfig {
        print_csv: true,
        xlsx_mensal: true,
        ..Default::default()
    }
    .normalizar_modo_keys();

    assert!(!config.keys);
    assert!(!config.no_excel);
    assert!(config.print_csv && config.xlsx_mensal);
}

#[test]
fn apply_range_filter_trata_slice_vazio_e_intervalo_invertido() {
    let args = Arguments::try_parse_norm(["efd", "-f"]).unwrap();
    let files = vec![
        PathBuf::from("a.txt"),
        PathBuf::from("b.txt"),
        PathBuf::from("c.txt"),
    ];

    let erro = AppConfig::apply_range_filter(files.clone(), &[], &args).unwrap_err();
    assert!(matches!(erro.flatten(), EFDError::InvalidFileIndex));

    let invertido = AppConfig::apply_range_filter(files, &[3, 2], &args).unwrap();
    assert_eq!(
        invertido,
        vec![PathBuf::from("b.txt"), PathBuf::from("c.txt")]
    );
}
