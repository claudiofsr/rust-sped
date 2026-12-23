//! Regressões de extração, com arquivos fictícios montados campo a campo.

use crate::{DocsFiscais, analyze_one_file};
use chrono::NaiveDate;
use indicatif::{MultiProgress, ProgressDrawTarget};
use rust_decimal_macros::dec;

/// Monta um registro com `total` elementos após o `split` por `|`.
fn reg(nome: &str, total: usize, campos: &[(usize, &str)]) -> String {
    let mut linha = vec![""; total];
    linha[1] = nome;
    for &(indice, valor) in campos {
        linha[indice] = valor;
    }
    linha.join("|")
}

fn extrair(registros: &[String]) -> Vec<DocsFiscais> {
    let abertura = reg(
        "0000",
        16,
        &[
            (6, "01012024"),
            (7, "31012024"),
            (8, "EMPRESA FICTICIA"),
            (9, "12345678000195"),
        ],
    );
    let conteudo = format!("{abertura}\n{}\n", registros.join("\n"));
    let arquivo = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(arquivo.path(), conteudo).unwrap();

    let multi = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
    analyze_one_file(&multi, arquivo.path(), 0, 1)
        .unwrap()
        .all_docs
}

fn unico(registros: &[String]) -> DocsFiscais {
    let mut docs = extrair(registros);
    assert_eq!(docs.len(), 1);
    docs.remove(0)
}

fn c485() -> String {
    reg("C485", 12, &[(2, "01"), (3, "10,00")])
}

#[test]
fn c485_herda_o_modelo_do_c400() {
    let doc = unico(&[
        reg("C400", 7, &[(2, "2D")]),
        reg("C405", 9, &[(2, "05012024")]),
        c485(),
    ]);
    assert_eq!(doc.modelo_doc_fiscal.as_deref(), Some("2D"));
    assert_eq!(doc.data_emissao, NaiveDate::from_ymd_opt(2024, 1, 5));
}

#[test]
fn modelo_e_numero_declarados_no_pai_nao_se_perdem() {
    let c380 = unico(&[
        reg("C380", 10, &[(2, "02")]),
        reg("C385", 12, &[(2, "01"), (4, "10,00")]),
    ]);
    assert_eq!(c380.modelo_doc_fiscal.as_deref(), Some("02"));

    let c395 = unico(&[
        reg("C395", 10, &[(2, "02"), (6, "4321")]),
        reg("C396", 16, &[(3, "10,00")]),
    ]);
    assert_eq!(c395.modelo_doc_fiscal.as_deref(), Some("02"));
    assert_eq!(c395.num_doc, Some(4321));

    let c490 = unico(&[
        reg("C490", 6, &[(4, "59")]),
        reg("C495", 13, &[(3, "01"), (6, "10,00")]),
    ]);
    assert_eq!(c490.modelo_doc_fiscal.as_deref(), Some("59"));

    let c860 = unico(&[
        reg("C860", 8, &[(2, "59")]),
        reg("C870", 16, &[(4, "10,00")]),
    ]);
    assert_eq!(c860.modelo_doc_fiscal.as_deref(), Some("59"));
}

#[test]
fn codigo_do_municipio_do_c600_nao_e_participante() {
    let doc = unico(&[
        reg(
            "0150",
            15,
            &[(2, "3550308"), (3, "OUTRO"), (5, "98765432000198")],
        ),
        reg("C600", 24, &[(2, "06"), (3, "3550308")]),
        reg("C605", 9, &[(2, "01"), (3, "10,00")]),
    ]);
    assert_eq!(doc.participante_cnpj, None);
    assert_eq!(doc.participante_nome, None);
}

#[test]
fn d500_usa_a_data_de_emissao_e_o_numero_do_documento() {
    let doc = unico(&[
        reg(
            "D500",
            24,
            &[(5, "21"), (9, "777"), (10, "03012024"), (11, "20012024")],
        ),
        reg("D505", 10, &[(2, "50"), (3, "10,00")]),
    ]);
    assert_eq!(doc.data_emissao, NaiveDate::from_ymd_opt(2024, 1, 3));
    assert_eq!(doc.data_entrada, NaiveDate::from_ymd_opt(2024, 1, 20));
    assert_eq!(doc.num_doc, Some(777));
}

#[test]
fn participante_sem_nome_no_0150_mantem_o_cnpj() {
    let doc = unico(&[
        reg("0150", 15, &[(2, "F001"), (5, "98765432000198")]),
        reg("C395", 10, &[(3, "F001")]),
        reg("C396", 16, &[(3, "10,00")]),
    ]);
    assert_eq!(doc.participante_cnpj.as_deref(), Some("98765432000198"));
    assert_eq!(doc.participante_nome, None);
}

#[test]
fn f205_leva_os_creditos_do_periodo_sem_inventar_base() {
    let doc = unico(&[reg(
        "F205",
        20,
        &[
            (6, "9000,00"),
            (7, "50"),
            (8, "1,65"),
            (11, "16,50"),
            (13, "50"),
            (14, "7,6"),
            (17, "76,00"),
        ],
    )]);
    assert_eq!(doc.valor_pis, Some(dec!(16.50)));
    assert_eq!(doc.valor_cofins, Some(dec!(76.00)));
    // VL_BC_CUS_INC é acumulado: não é a base do período.
    assert_eq!(doc.valor_bc, None);
}

#[test]
fn f210_leva_a_base_e_os_creditos_do_mes() {
    let doc = unico(&[reg(
        "F210",
        13,
        &[
            (5, "1000,00"),
            (6, "50"),
            (7, "1,65"),
            (8, "16,50"),
            (9, "50"),
            (10, "7,6"),
            (11, "76,00"),
        ],
    )]);
    assert_eq!(doc.valor_bc, Some(dec!(1000.00)));
    assert_eq!(doc.valor_pis, Some(dec!(16.50)));
    assert_eq!(doc.valor_cofins, Some(dec!(76.00)));
}

fn f525(documento: &str) -> String {
    reg("F525", 13, &[(2, "10,00"), (4, documento), (7, "10,00")])
}

#[test]
fn codigo_ausente_no_0150_nao_vira_cnpj_nem_cpf() {
    for codigo in ["98765432000198", "12345678901"] {
        let doc = unico(&[
            reg(
                "A100",
                23,
                &[(2, "0"), (4, codigo), (10, "05012024"), (12, "10,00")],
            ),
            reg("A170", 20, &[(2, "1"), (5, "10,00")]),
        ]);
        assert_eq!(doc.participante_cnpj, None);
        assert_eq!(doc.participante_cpf, None);
    }
}

#[test]
fn documento_declarado_recebe_o_nome_cadastrado() {
    let doc = unico(&[
        reg(
            "0150",
            15,
            &[
                (2, "F001"),
                (3, "FORNECEDOR FICTICIO"),
                (5, "98765432000198"),
            ],
        ),
        f525("98765432000198"),
    ]);
    assert_eq!(doc.participante_cnpj.as_deref(), Some("98765432000198"));
    assert_eq!(doc.participante_cpf, None);
    assert_eq!(
        doc.participante_nome.as_deref(),
        Some("FORNECEDOR FICTICIO")
    );
}

#[test]
fn documento_declarado_sem_cadastro_fica_sem_nome() {
    let doc = unico(&[f525("12345678901")]);
    assert_eq!(doc.participante_cpf.as_deref(), Some("12345678901"));
    assert_eq!(doc.participante_nome, None);
}

#[test]
fn documento_declarado_nao_e_confundido_com_cod_part() {
    let doc = unico(&[
        reg(
            "0150",
            15,
            &[
                (2, "12345678901"),
                (3, "OUTRA PESSOA FICTICIA"),
                (5, "98765432000198"),
            ],
        ),
        f525("12345678901"),
    ]);
    assert_eq!(doc.participante_cpf.as_deref(), Some("12345678901"));
    assert_eq!(doc.participante_cnpj, None);
    assert_eq!(doc.participante_nome, None);
}
