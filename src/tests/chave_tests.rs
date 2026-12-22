use super::*;

fn chave_modelo(modelo: &str, doc_14: &str, n: u32) -> Chave {
    let corpo = format!("352607{doc_14}{modelo}{n:021}");
    let dv = calcular_dv(&corpo).unwrap();
    Chave::new(&format!("{corpo}{dv}")).unwrap()
}

#[test]
fn new_ignora_separadores_e_rejeita_quantidade_errada() {
    let nfe = chave_modelo("55", "00000000000100", 1);
    let digitos = nfe.as_str();

    assert_eq!(Chave::new(&format!(" ' {digitos} ' ")), Some(nfe));
    assert_eq!(Chave::new(&nfe.formatado()), Some(nfe));
    assert_eq!(Chave::new(&format!("{digitos}, {digitos}")), None);
    assert_eq!(Chave::new(&format!("{digitos}9")), None);
    assert_eq!(Chave::new("12345"), None);
    assert_eq!(Chave::new(&"1".repeat(43)), None);
    assert_eq!(Chave::new(&"a".repeat(44)), None);
}

#[test]
fn from_raw_aceita_cnpj_alfanumerico_e_expoe_propriedades() {
    let nfe = chave_modelo("55", "12ABC345000190", 2);
    assert_eq!(Chave::from_raw(nfe.as_str()), Some(nfe));
    assert_eq!(
        Chave::from_raw(&nfe.as_str().to_ascii_lowercase()),
        Some(nfe)
    );
    assert_eq!(Chave::from_raw(&format!(" {}", nfe.as_str())), None);
    assert!(nfe.dv_valido());
    assert!(nfe.is_nfe());
    assert_eq!(nfe.uf_codigo(), "35");
    assert_eq!(nfe.aamm(), "2607");
    assert_eq!(nfe.emitente_doc(), "12ABC345000190");
    assert_eq!(nfe.emitente_cnpj().unwrap().as_str(), "12ABC345000190");
    assert_eq!(nfe.modelo(), ModeloDoc::Nfe55);
    assert_eq!(nfe.serie(), "000");
    assert_eq!(nfe.numero(), "000000000");
    assert_eq!(nfe.tp_emis(), "0");
    assert_eq!(nfe.codigo_numerico(), "00000002");

    let ultimo = if nfe.as_str().ends_with('0') {
        '1'
    } else {
        '0'
    };
    let invalida = Chave::new(&format!("{}{ultimo}", &nfe.as_str()[..43])).unwrap();
    assert!(!invalida.dv_valido());
    assert!(!invalida.valida_modelo(&ModeloDoc::Nfe55));
}

#[test]
fn display_e_serde_sem_aspas_e_sem_apostrofos() {
    let cte = chave_modelo("57", "12ABC345000190", 5);
    let texto = cte.to_string();
    assert_eq!(texto.len(), 44);
    assert!(!texto.contains('"') && !texto.contains('\''));

    let json = serde_json::to_string(&cte).unwrap();
    assert_eq!(json, format!(r#""{texto}""#));
    let back: Chave = serde_json::from_str(&json).unwrap();
    assert_eq!(back, cte);
}

#[test]
fn visitar_e_contem_chave_com_curto_circuito() {
    let a = chave_modelo("55", "12ABC345000190", 10);
    let b = chave_modelo("57", "00000000000100", 20);
    let texto = format!("'{a}', [{b}] {}", "9".repeat(45));

    let mut vistas = Vec::new();
    assert!(!visitar_chaves(&texto, |k| {
        vistas.push(k);
        ControlFlow::Continue(())
    }));
    assert_eq!(vistas, vec![a, b]);

    let filtro = HashSet::from([a]);
    assert!(contem_chave(&format!("{b}, {a}"), &filtro));
    assert!(!contem_chave(b.as_str(), &filtro));
}

#[test]
fn chave_write_formatted_equivale_a_format() {
    let chave = chave_modelo("55", "12ABC345000190", 7);
    for valor in [chave.as_str(), "chave-curta", ""] {
        let mut via_format = String::new();
        Chave::format(valor, &mut via_format);
        let mut via_write = String::new();
        Chave::write_formatted(valor, &mut via_write).unwrap();
        assert_eq!(via_write, via_format);
    }
}
