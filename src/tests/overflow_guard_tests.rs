use serde::Serialize;

use super::*;
use crate::{MesesDoAno, TipoDeOperacao};

#[derive(Serialize)]
struct LinhaTeste {
    #[serde(rename = "texto")]
    texto: Option<String>,
    #[serde(rename = "vizinha_vazia")]
    vizinha_vazia: Option<String>,
    #[serde(rename = "numero")]
    numero: Option<f64>,
    #[serde(rename = "apos_numero")]
    apos_numero: Option<String>,
    #[serde(rename = "so_espacos")]
    so_espacos: Option<String>,
    #[serde(rename = "apos_espacos")]
    apos_espacos: Option<String>,
    #[serde(rename = "mes")]
    mes: Option<MesesDoAno>,
    #[serde(rename = "apos_mes")]
    apos_mes: Option<String>,
    #[serde(
        rename = "operacao",
        serialize_with = "TipoDeOperacao::serialize_agrupado"
    )]
    operacao: Option<TipoDeOperacao>,
    #[serde(rename = "apos_operacao")]
    apos_operacao: Option<String>,
}

#[test]
fn classifica_campos_sem_alocar() {
    assert_eq!(
        None::<String>.serialize(FieldClassifier).unwrap(),
        FieldKind::Empty
    );
    assert_eq!("".serialize(FieldClassifier).unwrap(), FieldKind::Empty);
    assert_eq!("   ".serialize(FieldClassifier).unwrap(), FieldKind::Empty);
    assert_eq!(
        "NFe".serialize(FieldClassifier).unwrap(),
        FieldKind::NonEmptyText
    );
    assert_eq!(
        123.45_f64.serialize(FieldClassifier).unwrap(),
        FieldKind::Other
    );
    assert_eq!(
        MesesDoAno::Janeiro.serialize(FieldClassifier).unwrap(),
        FieldKind::NonEmptyText
    );
}

#[test]
fn injeta_espaco_apenas_a_direita_de_texto_nao_vazio() {
    let headers = &[
        "texto",
        "vizinha_vazia",
        "numero",
        "apos_numero",
        "so_espacos",
        "apos_espacos",
        "mes",
        "apos_mes",
        "operacao",
        "apos_operacao",
    ];
    let kinds = [
        ColumnFormat::Text,
        ColumnFormat::Text,
        ColumnFormat::Number {
            casas: 2,
            milhar: true,
        },
        ColumnFormat::Text,
        ColumnFormat::Text,
        ColumnFormat::Text,
        ColumnFormat::Text,
        ColumnFormat::Text,
        ColumnFormat::Text,
        ColumnFormat::Text,
    ];
    let linhas = [LinhaTeste {
        texto: Some("Texto longo".into()),
        vizinha_vazia: None,
        numero: Some(10.0),
        apos_numero: None,
        so_espacos: Some("   ".into()),
        apos_espacos: None,
        mes: Some(MesesDoAno::Maio),
        apos_mes: None,
        operacao: Some(TipoDeOperacao::Entrada),
        apos_operacao: None,
    }];

    let json = serde_json::to_value(SheetGuard::new(&linhas, headers, &kinds)).unwrap();
    let row = &json[0];

    assert_eq!(row["texto"], "Texto longo");
    assert_eq!(row["vizinha_vazia"], " ");
    assert_eq!(row["numero"], 10.0);
    assert!(row["apos_numero"].is_null());
    assert_eq!(row["so_espacos"], "   ");
    assert!(row["apos_espacos"].is_null());
    assert_eq!(row["mes"], "Maio");
    assert_eq!(row["apos_mes"], " ");
    assert_eq!(row["operacao"], "Entrada");
    assert_eq!(row["apos_operacao"], " ");
}

#[test]
fn overflow_guard_nao_propaga_espaco_injetado_em_cadeia() {
    let mut guard = OverflowGuard::new();
    assert!(!guard.bloquear(false, FieldKind::NonEmptyText));
    assert!(guard.bloquear(true, FieldKind::Empty));
    assert!(!guard.bloquear(true, FieldKind::Empty));
    assert!(!guard.bloquear(true, FieldKind::Other));
    assert!(!guard.bloquear(true, FieldKind::Empty));
}

#[test]
fn collect_str_classifica_sem_alocar() {
    assert_eq!(
        FieldClassifier
            .collect_str(&format_args!("   \t "))
            .unwrap(),
        FieldKind::Empty
    );
    assert_eq!(
        FieldClassifier
            .collect_str(&format_args!("CT-e {}", 57))
            .unwrap(),
        FieldKind::NonEmptyText
    );
}
