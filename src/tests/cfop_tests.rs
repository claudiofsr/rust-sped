use super::*;

#[test]
fn cfop_table_esta_estritamente_ordenada_e_nao_vazia() {
    assert!(!CFOP_TABLE.is_empty());
    assert!(
        CFOP_TABLE.windows(2).all(|w| w[0].0 < w[1].0),
        "CFOP_TABLE deve estar estritamente ordenada para binary_search"
    );
}

/// Regressão: nota explicativa ('Classificam-se neste código...') não é título/descrição.
#[test]
fn cfop_sem_nota_explicativa_classificam_se() {
    for (code, desc) in CFOP_TABLE {
        assert!(
            !desc.to_lowercase().contains("classificam-se"),
            "CFOP {code} com nota explicativa embutida: {desc}"
        );
    }
}

/// Regressão: 5929/6929 devem conter o texto completo até '...documento fiscal do varejo.'.
#[test]
fn cfop_5929_e_6929_completos_sem_truncamento() {
    for code in [5929u16, 6929u16] {
        let cfop = Cfop::from_u16(code).expect("CFOP de 4 dígitos");
        let desc = cfop.descricao().expect("CFOP deve existir na tabela");
        assert!(
            desc.contains("documento fiscal do varejo"),
            "CFOP {code} truncado: {desc}"
        );
    }
}

#[test]
fn cfop_new_from_u16_as_str_as_u16() {
    let a = Cfop::new("5102").expect("5102");
    let b = Cfop::from_u16(5102).expect("5102");
    assert_eq!(a, b);
    assert_eq!(a.as_str(), "5102");
    assert_eq!(a.as_u16(), 5102);

    // máscaras / espaços
    assert_eq!(Cfop::new("  5102 "), Some(a));
    assert_eq!(Cfop::new("5.102"), Some(a));

    assert_eq!(Cfop::new("999"), None);
    assert_eq!(Cfop::new("99999"), None);
    assert_eq!(Cfop::new("abc"), None);
    assert_eq!(Cfop::new(""), None);
    assert_eq!(Cfop::from_u16(999), None);
    assert_eq!(Cfop::from_u16(10000), None);
}

#[test]
fn cfop_descricao_e_formatado() {
    let c = Cfop::new("5102").expect("5102");
    let d5102 = c.descricao().expect("CFOP 5102 deve existir");
    assert!(!d5102.is_empty());
    assert_eq!(c.formatado(), format!("5102 - {d5102}"));

    // código de 4 dígitos fora da tabela oficial
    let unknown = Cfop::from_u16(9999).expect("9999 é 4 dígitos");
    assert_eq!(unknown.descricao(), None);
    assert_eq!(unknown.formatado(), "9999");
}

#[test]
fn is_importacao_livre_e_metodo() {
    assert!(is_importacao(3101));
    assert!(is_importacao(3949));
    assert!(!is_importacao(2101));
    assert!(!is_importacao(5102));

    let imp = Cfop::from_u16(3101).expect("3101");
    let nac = Cfop::from_u16(5102).expect("5102");
    assert!(imp.is_importacao());
    assert!(!nac.is_importacao());
}

#[test]
fn cfop_display_debug() {
    let c = Cfop::new("1101").expect("1101");
    assert_eq!(c.to_string(), "1101");
    assert_eq!(format!("{c:?}"), "Cfop(1101)");
}
