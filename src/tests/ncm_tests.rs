use super::*;

#[test]
fn ncm_valida_normaliza_e_formata() {
    let ncm = Ncm::new("0123ab78").expect("8 chars alfanuméricos");
    assert_eq!(ncm.as_str(), "0123AB78");
    assert_eq!(ncm.formatado(), "0123.AB.78");

    let mut buf = String::new();
    Ncm::format("01234567", &mut buf);
    assert_eq!(buf, "0123.45.67");

    let mut via_write = String::new();
    Ncm::write_formatted("01234567", &mut via_write).unwrap();
    assert_eq!(via_write, buf);

    for fora in ["", "123", "0123.45.67", "123456789", "1234567é"] {
        assert!(Ncm::new(fora).is_none(), "{fora:?}");
        Ncm::format(fora, &mut buf);
        assert_eq!(buf, fora);
    }
}

#[test]
fn ncm_serde_roundtrip() {
    let ncm = Ncm::new("84713012").unwrap();
    let json = serde_json::to_string(&ncm).unwrap();
    assert_eq!(json, r#""84713012""#);
    let back: Ncm = serde_json::from_str(&json).unwrap();
    assert_eq!(back, ncm);
}

#[test]
fn ncm_lookup_e_invariantes_da_tabela() {
    assert!(
        NCM_TABLE.windows(2).all(|w| w[0].0 < w[1].0),
        "NCM_TABLE deve estar estritamente ordenada"
    );

    for (code, desc) in NCM_TABLE {
        for bad in [":.", ";.", ",."] {
            assert!(
                !desc.contains(bad),
                "NCM {code}: pontuação inválida {bad:?} em {desc}"
            );
        }
    }

    if let Some(&(codigo, desc_esperada)) = NCM_TABLE.first() {
        let formatado = format!("{codigo:08}");
        assert_eq!(lookup_ncm_desc(&formatado), Some(desc_esperada));
        let pontuado = Ncm::new(&formatado).unwrap();
        assert_eq!(pontuado.descricao(), Some(desc_esperada));
        assert_eq!(lookup_ncm_desc(&pontuado.formatado()), Some(desc_esperada));
        assert!(
            NCM_TABLE.iter().any(|(_, d)| d.contains(": ")),
            "descrições hierárquicas devem preservar ':' seguido de espaço"
        );
    }

    assert_eq!(lookup_ncm_desc(""), None);
    assert_eq!(lookup_ncm_desc("abc"), None);
    assert_eq!(lookup_ncm_desc("1234567"), None);
    assert_eq!(lookup_ncm_desc("123456789"), None);
    assert_eq!(lookup_ncm_desc("99999999"), None);
}
