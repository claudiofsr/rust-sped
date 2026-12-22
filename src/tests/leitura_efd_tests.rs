use super::*;
use indicatif::ProgressDrawTarget;

#[test]
fn utf8_valido_nao_e_copiado() {
    let bytes = "|0150|1|EMPRESA FICTÍCIA|".as_bytes();
    let line = get_string_utf8(bytes, 1, Path::new("ficticio.txt")).unwrap();
    assert!(matches!(line, Cow::Borrowed(_)));
    assert_eq!(line.as_bytes(), bytes);
}

#[test]
fn windows_1252_e_convertido() {
    let bytes = b"|0150|1|JO\xC3O FICT\xCDCIO|";
    let line = get_string_utf8(bytes, 1, Path::new("ficticio.txt")).unwrap();
    assert_eq!(line, "|0150|1|JOÃO FICTÍCIO|");
}

#[test]
fn barra_de_progresso_mede_bytes() {
    let arquivo = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(arquivo.path(), "|9999|1|\r\n").unwrap();

    let multi = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
    let progressbar = initialize_progressbar(&multi, 0, arquivo.path());

    assert_eq!(progressbar.unwrap().length(), Some(10));
}
