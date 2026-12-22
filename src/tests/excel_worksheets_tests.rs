use super::*;
use crate::{
    DocsFiscais, ExcelExtension, FONT_SIZE, FormatKey, HEADER_FONT_SIZE, SheetType, get_format_key,
};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::sync::Arc;

/// Chave de acesso fictícia de 44 dígitos (dados sigilosos nunca são versionados).
const CHAVE_44: &str = "12345678901234567890123456789012345678901234";
const ROTULO: &str = "Saldo de Crédito Passível de Desconto ou Ressarcimento (PIS/PASEP)";
const SHEET: SheetType = SheetType::ItensDocsFiscais;
const MOEDA: ColumnFormat = ColumnFormat::Number {
    casas: 2,
    milhar: true,
};
const ALIQUOTA: ColumnFormat = ColumnFormat::Number {
    casas: 4,
    milhar: false,
};

fn aprox(obtido: f64, esperado: f64) -> bool {
    (obtido - esperado).abs() < 1e-9
}

fn formats_de(headers: &[&str], sheet_type: SheetType) -> Vec<ColumnFormat> {
    headers
        .iter()
        .map(|&nome| get_format_key(nome, sheet_type).coluna_format())
        .collect()
}

fn indice_da_coluna(headers: &[&str], nome: &str) -> usize {
    headers.iter().position(|h| *h == nome).unwrap()
}

fn doc_com_chave(chave: &str, formatar: bool) -> DocsFiscais {
    let mut doc = DocsFiscais {
        chave_doc: Some(Arc::from(chave)),
        ..Default::default()
    };
    if formatar {
        let mut buf = String::new();
        crate::Chave::format(chave, &mut buf);
        doc.chave_doc = Some(Arc::from(buf.as_str()));
    }
    doc
}

#[test]
/// Unicode segue o fallback documentado pelo `rust_xlsxwriter` (8 px por caractere).
fn texto_medido_com_metricas_excel_para_ascii_e_unicode() {
    let px = *PIXELS_POR_DIGITO_CALIBRI_11;
    for (texto, pixels) in [
        ("", 0.0),
        ("ab", 15.0),
        ("abcdeg", 44.0),
        ("ab\nabcdeg", 44.0),
        ("cafe", 26.0),
        ("cafe\u{0301}", 34.0),
        ("a\u{200B}b", 23.0),
        ("\u{FEFF}", 8.0),
        ("界", 8.0),
        ("😀", 8.0),
        (CHAVE_44, 308.0),
    ] {
        let obtido = largura_texto(texto);
        assert!(aprox(obtido, pixels / px), "{texto:?}: {obtido}");
    }
    assert!(largura_texto("illi") < largura_texto("aaaa"));
    assert!(largura_texto("aaaa") < largura_texto("MMMM"));
}

#[test]
fn largura_texto_usa_metricas_publicas_do_rust_xlsxwriter() {
    let padding = cell_autofit_width("");
    for texto in ["abc", "CNPJ Base", "1234567890", "WMWM"] {
        let pixels = cell_autofit_width(texto).saturating_sub(padding);
        let esperado = f64::from(pixels) / *PIXELS_POR_DIGITO_CALIBRI_11;
        assert!(
            aprox(largura_texto(texto), esperado),
            "{texto}: {}",
            largura_texto(texto)
        );
    }
    assert!(largura_texto("WWWW") > largura_texto("iiii"));
    assert!(aprox(
        largura_caractere('界'),
        8.0 / *PIXELS_POR_DIGITO_CALIBRI_11
    ));
    assert!(aprox(
        largura_caractere('😀'),
        8.0 / *PIXELS_POR_DIGITO_CALIBRI_11
    ));
    assert!(aprox(
        largura_texto("cafe\u{0301}"),
        34.0 / *PIXELS_POR_DIGITO_CALIBRI_11
    ));
    assert!(aprox(
        largura_caractere('é'),
        f64::from(cell_autofit_width("é") - padding) / *PIXELS_POR_DIGITO_CALIBRI_11
    ));
}

#[test]
/// Reais e inteiros seguem o formato da célula, inclusive o carry do arredondamento.
fn numeros_e_inteiros_seguem_o_formato_da_celula() {
    for (valor, chave, esperado) in [
        (1_234_567.89, MOEDA, 75.0 / *PIXELS_POR_DIGITO_CALIBRI_11),
        (-0.5, MOEDA, 30.0 / *PIXELS_POR_DIGITO_CALIBRI_11),
        (999.999, MOEDA, 50.0 / *PIXELS_POR_DIGITO_CALIBRI_11), // exibe "1.000,00"
        (1.65, ALIQUOTA, 39.0 / *PIXELS_POR_DIGITO_CALIBRI_11),
        (9.99999, ALIQUOTA, 46.0 / *PIXELS_POR_DIGITO_CALIBRI_11), // exibe "10.0000"
    ] {
        let obtido = largura_numero(valor, chave);
        assert!(aprox(obtido, esperado), "{valor} {chave:?}: {obtido}");
    }
    for valor in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for chave in [MOEDA, ALIQUOTA, ColumnFormat::Text] {
            let largura = largura_numero(valor, chave);
            assert!(largura.is_finite() && largura >= 0.0, "{valor} {chave:?}");
        }
    }
}

#[test]
fn celulas_de_cada_tipo_sao_medidas_pelo_que_o_excel_exibe() {
    #[derive(Serialize)]
    struct ComDecimal(#[serde(serialize_with = "crate::serialize_decimal")] Decimal);

    #[derive(Serialize)]
    struct ComOptDecimal(
        #[serde(serialize_with = "crate::serialize_option_decimal")] Option<Decimal>,
    );

    fn medir_campo(chave: ColumnFormat, valor: &impl Serialize) -> f64 {
        valor.serialize(LarguraCampo(chave)).unwrap()
    }

    let valor = largura_numero(1_234_567.89, MOEDA);

    // Decimal e inteiro herdam o formato da coluna, não o texto cru.
    assert!(aprox(
        medir_campo(MOEDA, &ComDecimal(dec!(1234567.89))),
        valor
    ));
    assert!(aprox(
        medir_campo(MOEDA, &ComOptDecimal(Some(dec!(1234567.89)))),
        valor
    ));
    assert!(aprox(
        medir_campo(MOEDA, &Some(1_234_567_u32)),
        largura_numero(1_234_567.0, MOEDA)
    ));
    // Sem formato numérico: contam-se os dígitos.
    assert!(aprox(
        medir_campo(ColumnFormat::Text, &Some(12_345_u16)),
        5.0
    ));
    assert!(aprox(medir_campo(ColumnFormat::Text, &Some(0_usize)), 1.0));

    // None não ocupa espaço; zero é um valor fiscal explícito e deve ser medido.
    // Zero é um valor fiscal explícito: deve ocupar a largura numérica de 0.
    assert!(aprox(medir_campo(MOEDA, &ComOptDecimal(None)), 0.0));
    // Zero usa o mesmo formato numérico que o Excel exibirá na célula.
    assert!(aprox(
        medir_campo(MOEDA, &ComDecimal(Decimal::ZERO)),
        largura_numero(0.0, MOEDA)
    ));
    assert!(aprox(medir_campo(ColumnFormat::Text, &None::<String>), 0.0));

    // Datas, textos e wrappers.
    let data = NaiveDate::from_ymd_opt(2026, 1, 31);
    assert!(aprox(medir_campo(ColumnFormat::Date, &data), LARGURA_DATE));
    assert!(aprox(
        medir_campo(ColumnFormat::Text, &String::from(CHAVE_44)),
        44.0
    ));
    assert!(aprox(
        medir_campo(ColumnFormat::Text, &Arc::<str>::from(CHAVE_44)),
        44.0
    ));
    assert!(aprox(
        medir_campo(ColumnFormat::Text, &Some(Arc::<str>::from("ab"))),
        15.0 / *PIXELS_POR_DIGITO_CALIBRI_11
    ));
    assert!(aprox(
        medir_campo(
            ColumnFormat::Text,
            &vec!["ab".to_string(), "ab".to_string()]
        ),
        largura_texto("ab, ab")
    ));

    // Unit (sem conteúdo visível) não ocupa espaço.
    assert!(aprox(medir_campo(ColumnFormat::Text, &()), 0.0));
}

#[test]
/// Conteúdo, cabeçalho e limites determinam a largura da coluna.
fn largura_da_coluna_respeita_conteudo_cabecalho_e_limites() {
    // Coluna vazia: vale o mínimo.
    let largura = largura_da_coluna(0.0, "Código", FONT_SIZE, HEADER_FONT_SIZE);
    assert!((WIDTH_MIN..WIDTH_MIN + 2.0).contains(&largura), "{largura}");

    // Texto enorme: vale o máximo.
    assert!(aprox(
        largura_da_coluna(
            largura_texto(&"x".repeat(1000)),
            "Texto",
            FONT_SIZE,
            HEADER_FONT_SIZE
        ),
        WIDTH_MAX
    ));

    // 44 dígitos de 7 px; a escala da fonte e a margem são aplicadas uma única vez.
    assert!(aprox(
        largura_da_coluna(
            largura_texto(CHAVE_44),
            "Chave",
            FONT_SIZE,
            HEADER_FONT_SIZE
        ),
        62.0
    ));

    // Rótulo longo ocupa mais que um curto e cabe no texto na fonte dos dados.
    let curta = largura_da_coluna(
        largura_texto("Soma"),
        "Natureza",
        FONT_SIZE,
        HEADER_FONT_SIZE,
    );
    let longa = largura_da_coluna(
        largura_texto(ROTULO),
        "Natureza",
        FONT_SIZE,
        HEADER_FONT_SIZE,
    );
    assert!(longa > curta);
    assert!(longa >= largura_texto(ROTULO) * FONT_SIZE / FONTE_PADRAO);

    // O cabeçalho nunca fica abaixo da sua palavra mais larga.
    let palavra = "Palavra_Muito_Longa_Do_Cabecalho";
    assert!(largura_da_coluna(0.0, palavra, FONT_SIZE, HEADER_FONT_SIZE) > palavra.len() as f64);
}

#[test]
/// Regressão: a chave formatada (59 caracteres, com `-`, `.` e `/`) ocupava 94 unidades
/// (fator fixo de 1,60 sobre a contagem de caracteres); agora ocupa o que o Excel desenha.
fn chave_formatada_do_excel_tem_largura_justa() {
    let headers = DocsFiscais::get_headers();
    let formats = formats_de(headers, SHEET);
    let idx = indice_da_coluna(headers, "Chave do Documento");

    let formatada = doc_com_chave(CHAVE_44, true);
    assert_eq!(formatada.chave_doc.as_deref().map(str::len), Some(59));
    let larguras =
        medir_larguras(&[formatada], headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).unwrap();
    // Métricas Calibri 11: (44×7 + 8×5 + 6×4 + 1×6) px / 7 px;
    // após a escala da fonte e a margem, o arredondamento resulta em 75.
    assert!(aprox(larguras[idx], 75.0), "{}", larguras[idx]);
    assert!(larguras[idx] < 94.0);

    let crua = doc_com_chave(CHAVE_44, false);
    let larguras = medir_larguras(&[crua], headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).unwrap();
    assert!(aprox(larguras[idx], 75.0), "{}", larguras[idx]);
}

#[test]
fn a_largura_acompanha_o_maior_valor_de_todas_as_linhas() {
    let headers = DocsFiscais::get_headers();
    let formats = formats_de(headers, SHEET);
    let idx = indice_da_coluna(headers, "Chave do Documento");

    let curta = doc_com_chave("123", false);
    let longa = doc_com_chave(CHAVE_44, false);

    let so_curta = medir_larguras(
        std::slice::from_ref(&curta),
        headers,
        &formats,
        FONT_SIZE,
        HEADER_FONT_SIZE,
    )
    .unwrap();
    let ambas = medir_larguras(
        &[curta, longa.clone(), longa],
        headers,
        &formats,
        FONT_SIZE,
        HEADER_FONT_SIZE,
    )
    .unwrap();

    assert!(ambas[idx] > so_curta[idx]);
    assert!(aprox(ambas[idx], 75.0));
}

#[test]
fn todas_as_larguras_ficam_entre_o_minimo_e_o_maximo() {
    let headers = DocsFiscais::get_headers();
    let formats = formats_de(headers, SHEET);

    for linhas in [vec![], vec![DocsFiscais::default()]] {
        let larguras =
            medir_larguras(&linhas, headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).unwrap();
        assert_eq!(larguras.len(), headers.len());
        assert!(
            larguras
                .iter()
                .all(|&l| (WIDTH_MIN..=WIDTH_MAX).contains(&l)),
            "{larguras:?}"
        );
    }
}

#[test]
fn medir_larguras_rejeita_esquema_serde_incompativel() {
    #[derive(Serialize)]
    struct LinhaComCampoExtra {
        nome: String,
        extra: String,
    }

    let linha = LinhaComCampoExtra {
        nome: "EMPRESA FICTICIA".into(),
        extra: "CAMPO FICTICIO".into(),
    };
    let headers = ["nome"];
    let formats = [ColumnFormat::Text];
    let erro =
        medir_larguras(&[linha], &headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).unwrap_err();
    assert!(erro.to_string().contains("linha de dados 1"));

    #[derive(Serialize)]
    struct LinhaComCampoAusente {
        nome: String,
    }

    let linha = LinhaComCampoAusente {
        nome: "EMPRESA FICTICIA".into(),
    };
    let headers = ["nome", "ausente"];
    let formats = [ColumnFormat::Text, ColumnFormat::Text];
    assert!(medir_larguras(&[linha], &headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).is_err());

    #[derive(Serialize)]
    struct LinhaComNomeDivergente {
        #[serde(rename = "outro_nome")]
        nome: String,
    }

    let linha = LinhaComNomeDivergente {
        nome: "EMPRESA FICTICIA".into(),
    };
    let headers = ["nome"];
    let formats = [ColumnFormat::Text];
    assert!(medir_larguras(&[linha], &headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).is_err());
}

#[test]
fn medir_larguras_rejeita_tipo_serde_nao_suportado() {
    #[derive(Serialize)]
    struct LinhaComTupla {
        valor: (u8, u8),
    }

    let linha = LinhaComTupla { valor: (12, 34) };
    let headers = ["valor"];
    let formats = [ColumnFormat::Text];
    assert!(medir_larguras(&[linha], &headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).is_err());

    #[derive(Serialize)]
    struct Detalhe {
        texto: String,
    }
    #[derive(Serialize)]
    struct LinhaComStructInterna {
        detalhe: Detalhe,
    }

    let linha = LinhaComStructInterna {
        detalhe: Detalhe {
            texto: "DADO FICTICIO".into(),
        },
    };
    let headers = ["detalhe"];
    let formats = [ColumnFormat::Text];
    assert!(medir_larguras(&[linha], &headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).is_err());

    struct Bytes(Vec<u8>);
    impl Serialize for Bytes {
        fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            serializer.serialize_bytes(&self.0)
        }
    }
    #[derive(Serialize)]
    struct LinhaComBytes {
        valor: Bytes,
    }

    let linha = LinhaComBytes {
        valor: Bytes(vec![1, 2, 3]),
    };
    let headers = ["valor"];
    let formats = [ColumnFormat::Text];
    assert!(medir_larguras(&[linha], &headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).is_err());
}

#[test]
fn medir_larguras_rejeita_quantidade_divergente_de_formatos() {
    let headers = ["A", "B"];
    assert!(
        medir_larguras::<DocsFiscais>(
            &[],
            &headers,
            &[ColumnFormat::Text],
            FONT_SIZE,
            HEADER_FONT_SIZE
        )
        .is_err()
    );
    assert!(
        medir_larguras::<DocsFiscais>(
            &[],
            &headers,
            &[ColumnFormat::Text; 3],
            FONT_SIZE,
            HEADER_FONT_SIZE
        )
        .is_err()
    );
    let _ = FormatKey::Default;
}

#[test]
fn medir_larguras_e_deterministico_em_diferentes_pools_rayon() {
    let headers = DocsFiscais::get_headers();
    let formats = formats_de(headers, SHEET);
    let linhas: Vec<DocsFiscais> = (1..=128)
        .map(|tamanho| doc_com_chave(&"1".repeat(tamanho % 44 + 1), false))
        .collect();

    let sequencial = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap()
        .install(|| medir_larguras(&linhas, headers, &formats, FONT_SIZE, HEADER_FONT_SIZE))
        .unwrap();
    let paralelo = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap()
        .install(|| medir_larguras(&linhas, headers, &formats, FONT_SIZE, HEADER_FONT_SIZE))
        .unwrap();

    assert_eq!(sequencial, paralelo);
}

#[test]
fn auto_fit_grava_a_planilha_e_respeita_o_limite_de_colunas_do_excel() {
    let headers = DocsFiscais::get_headers();
    let formats = formats_de(headers, SHEET);
    let linhas = [doc_com_chave(CHAVE_44, true)];

    let mut worksheet = Worksheet::new();
    assert!(
        auto_fit(
            &mut worksheet,
            &linhas,
            headers,
            &formats,
            FONT_SIZE,
            HEADER_FONT_SIZE
        )
        .is_ok()
    );

    let excesso = vec!["c"; COLUNAS_MAX_EXCEL + 1];
    let mut worksheet = Worksheet::new();
    assert!(
        auto_fit::<DocsFiscais>(
            &mut worksheet,
            &[],
            &excesso,
            &[],
            FONT_SIZE,
            HEADER_FONT_SIZE
        )
        .is_err()
    );
}

#[test]
fn largura_campo_collect_str_e_zero_alocacao_e_consistente_com_largura_texto() {
    for texto in ["", "abc", "ab\nabcdeg", "ab\r\ncd", "São Paulo", "界😀"] {
        let via_collect = LarguraCampo(ColumnFormat::Text)
            .collect_str(&format_args!("{texto}"))
            .unwrap();
        let esperado = largura_texto(texto);
        assert!(
            aprox(via_collect, esperado),
            "{texto:?}: {via_collect} != {esperado}"
        );
    }
    let data = LarguraCampo(ColumnFormat::Date)
        .collect_str(&format_args!("01/01/2026"))
        .unwrap();
    assert!(aprox(data, LARGURA_DATE));
}

#[test]
fn medir_larguras_docs_fiscais_usa_mascaras_formatadas_via_collect_str() {
    let doc = DocsFiscais {
        estabelecimento_cnpj: Arc::from("12ABC34501DE35"),
        participante_cpf: Some(Arc::from("12345678909")),
        cod_ncm: Some(Arc::from("01234567")),
        modelo_doc_fiscal: Some(Arc::from("55")),
        ..Default::default()
    };
    let headers = DocsFiscais::get_headers();
    let formats = formats_de(headers, SHEET);
    let larguras = medir_larguras(&[doc], headers, &formats, FONT_SIZE, HEADER_FONT_SIZE).unwrap();

    let modelo_completo = "55 - Nota Fiscal Eletrônica: NF-e";
    let idx_mod = indice_da_coluna(headers, "Modelo do Documento Fiscal");
    let esperado_mod = largura_da_coluna(
        largura_texto(modelo_completo),
        "Modelo do Documento Fiscal",
        FONT_SIZE,
        HEADER_FONT_SIZE,
    );
    assert!(aprox(larguras[idx_mod], esperado_mod));
}
