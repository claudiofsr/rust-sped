use super::*;

#[test]
fn catalogo_reconhece_modelos_oficiais_e_atipicos() {
    assert_eq!(ModeloDoc::from_code("1"), Some(ModeloDoc::NotaFiscal01));
    assert_eq!(
        ModeloDoc::from_code("07"),
        Some(ModeloDoc::ServicoTransporte07)
    );
    assert_eq!(
        ModeloDoc::from_code("22"),
        Some(ModeloDoc::Telecomunicacao22)
    );
    assert_eq!(ModeloDoc::from_code("55"), Some(ModeloDoc::Nfe55));
    assert_eq!(ModeloDoc::from_code("58"), Some(ModeloDoc::Mdfe58));
    assert_eq!(ModeloDoc::from_code("62"), Some(ModeloDoc::Nfcom62));
    assert_eq!(ModeloDoc::from_code("66"), Some(ModeloDoc::Nf3e66));
    assert_eq!(ModeloDoc::from_code("75"), Some(ModeloDoc::Nfag75));
    assert_eq!(ModeloDoc::from_code("76"), Some(ModeloDoc::Nfgas76));
    assert_eq!(ModeloDoc::from_code("99"), Some(ModeloDoc::Dce99));
    assert_eq!(
        ModeloDoc::from_code("35"),
        Some(ModeloDoc::Outro("35".to_string()))
    );

    assert_eq!(
        ModeloDoc::Nfe55.descricao_com_codigo(),
        "55 - Nota Fiscal Eletrônica: NF-e"
    );
    assert_eq!(
        ModeloDoc::Outro("35".to_string()).descricao_com_codigo(),
        "35"
    );
    assert!(ModeloDoc::Mdfe58.is_dfe_eletronico());
    assert!(!ModeloDoc::Telecomunicacao22.is_dfe_eletronico());
}

#[test]
fn particionamento_de_chaves_e_serde_roundtrip() {
    assert_eq!(ModeloDoc::Nfe55.sigla_particao(), "NFe");
    assert_eq!(ModeloDoc::CteOs67.sigla_particao(), "CTeOS");
    assert_eq!(
        ModeloDoc::Nfcom62.particao_chave().sigla_particao(),
        "OUTROS"
    );

    let json = serde_json::to_string(&ModeloDoc::Cte57).unwrap();
    assert_eq!(json, r#""57""#);
    let parsed: ModeloDoc = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, ModeloDoc::Cte57);
}

#[test]
fn modelo_doc_write_formatted_normaliza_e_preserva_atipicos() {
    for valor in [
        "1",
        "55",
        "8b",
        "35",
        "55 - Nota Fiscal Eletrônica: NF-e",
        "",
    ] {
        let mut via_format = String::new();
        ModeloDoc::format(valor, &mut via_format);
        let mut via_write = String::new();
        ModeloDoc::write_formatted(valor, &mut via_write).unwrap();
        assert_eq!(via_write, via_format);
    }
}

#[test]
fn modelo_doc_descricao_retorna_some_ou_none() {
    assert_eq!(
        ModeloDoc::Nfe55.descricao(),
        Some("Nota Fiscal Eletrônica: NF-e")
    );
    assert_eq!(ModeloDoc::Outro("35".to_string()).descricao(), None);
}
