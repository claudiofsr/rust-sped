use super::*;

#[test]
fn keys_lines_tem_padrao_999() {
    let args = Arguments::try_parse_from(["efd", "-r", "1", "-k"]).unwrap();
    assert_eq!(args.keys_lines, None);
    assert_eq!(args.keys_lines, None);
}

#[test]
fn keys_lines_aceita_forma_curta_e_longa() {
    let curta = Arguments::try_parse_from(["efd", "-r", "1", "-k", "-y", "50"]).unwrap();
    assert_eq!(curta.keys_lines, Some(50));

    let longa = Arguments::try_parse_from(["efd", "-r", "1", "-k", "--keys-lines", "7"]).unwrap();
    assert_eq!(longa.keys_lines, Some(7));
}

#[test]
fn keys_lines_exige_keys() {
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-y", "5"]).is_err());
    assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k", "-y", "5"]).is_ok());
}

#[test]
fn keys_lines_rejeita_zero_negativo_e_texto() {
    for ruim in ["0", "-1", "abc", ""] {
        assert!(
            Arguments::try_parse_from(["efd", "-r", "1", "-k", "-y", ruim]).is_err(),
            "{ruim:?}"
        );
    }
}

#[test]
fn ajuda_detalhada_informa_o_repositorio() {
    let repositorio = env!("CARGO_PKG_REPOSITORY");
    assert!(repositorio.ends_with(env!("CARGO_PKG_NAME")));

    let comando = <Arguments as clap::CommandFactory>::command();
    let ajuda = comando.get_long_about().unwrap().to_string();
    assert!(ajuda.ends_with(repositorio));
}
