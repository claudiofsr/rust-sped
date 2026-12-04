use super::{EFDError, format_error};
use std::path::PathBuf;

#[test]
fn format_error_escapes_caracteres_de_controle() {
    let erro = EFDError::InvalidCNPJ {
        arquivo: PathBuf::from("teste.txt"),
        linha_num: 1,
        registro: "0000".into(),
        campo_nome: "CNPJ".into(),
        cnpj: "\u{001B}[31mCNPJ".into(),
    };
    let mensagem = format_error(&erro);
    assert!(!mensagem.contains('\u{001B}'));
    assert!(!mensagem.contains('\n'));
    assert!(mensagem.contains("\\u{001B}"));
    assert!(mensagem.contains("\\u{000A}"));
}
