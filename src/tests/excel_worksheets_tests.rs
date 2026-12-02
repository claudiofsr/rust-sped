use super::*;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

/// Chave de acesso fictícia de 44 dígitos (dados sigilosos nunca são versionados).
const CHAVE_44: &str = "12345678901234567890123456789012345678901234";
const ROTULO: &str = "Saldo de Crédito Passível de Desconto ou Ressarcimento (PIS/PASEP)";
const SHEET: SheetType = SheetType::ItensDocsFiscais;

fn aprox(obtido: f64, esperado: f64) -> bool {
    (obtido - esperado).abs() < 1e-9
}

fn configs_de(headers: &[&str], sheet_type: SheetType) -> Vec<(u16, FormatKey)> {
    headers
        .iter()
        .enumerate()
        .map(|(i, &nome)| (i as u16, get_format_key(nome, sheet_type)))
        .collect()
}

fn indice_da_coluna(headers: &[&str], nome: &str) -> usize {
    headers.iter().position(|h| *h == nome).unwrap()
}

fn doc_com_chave(chave: &str, formatar: bool) -> DocsFiscais {
    let mut doc = DocsFiscais {
        chave_doc: Arc::from(chave),
        ..Default::default()
    };
    if formatar {
        doc.format();
    }
    doc
}

#[test]
/// Tracking entre glifos visíveis; NFD, ZWSP e BOM não ocupam espaço nem recebem tracking.
fn texto_medido_com_tracking_e_largura_zero() {
    for (texto, esperado) in [
        ("", 0.0),
        ("ab", 2.05),
        ("abcdeg", 6.25),     // 6 letras + 5 × 0,05
        ("ab\nabcdeg", 6.25), // a linha mais larga vence
        ("cafe", 3.75),
        ("cafe\u{0301}", 3.75), // acento combinante (NFD)
        ("a\u{200B}b", 2.05),   // ZWSP
        ("\u{FEFF}", 0.0),      // BOM
        (CHAVE_44, 46.15),      // 44 + 43 × 0,05
    ] {
        let obtido = largura_texto(texto);
        assert!(aprox(obtido, esperado), "{texto:?}: {obtido}");
    }
    assert!(largura_texto("illi") < largura_texto("aaaa"));
    assert!(largura_texto("aaaa") < largura_texto("MMMM"));
}

#[test]
/// Reais e inteiros seguem o formato da célula, inclusive o carry do arredondamento.
fn numeros_e_inteiros_seguem_o_formato_da_celula() {
    for (valor, chave, esperado) in [
        (1_234_567.89, FormatKey::Value, 10.5),
        (-0.5, FormatKey::Value, 4.1),
        (999.999, FormatKey::Value, 7.0), // exibe "1.000,00"
        (1.65, FormatKey::Aliquota, 5.5),
        (9.99999, FormatKey::Aliquota, 6.5), // exibe "10.0000"
    ] {
        let obtido = largura_numero(valor, chave);
        assert!(aprox(obtido, esperado), "{valor} {chave:?}: {obtido}");
    }
    for valor in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for chave in [FormatKey::Value, FormatKey::Aliquota, FormatKey::Default] {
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

    fn medir_campo(chave: FormatKey, valor: &impl Serialize) -> f64 {
        valor.serialize(LarguraCampo(chave)).unwrap()
    }

    let valor = largura_numero(1_234_567.89, FormatKey::Value);

    // Decimal e inteiro herdam o formato da coluna, não o texto cru.
    assert!(aprox(
        medir_campo(FormatKey::Value, &ComDecimal(dec!(1234567.89))),
        valor
    ));
    assert!(aprox(
        medir_campo(FormatKey::Value, &ComOptDecimal(Some(dec!(1234567.89)))),
        valor
    ));
    assert!(aprox(
        medir_campo(FormatKey::Value, &Some(1_234_567_u32)),
        largura_numero(1_234_567.0, FormatKey::Value)
    ));
    // Sem formato numérico: contam-se os dígitos.
    assert!(aprox(
        medir_campo(FormatKey::Center, &Some(12_345_u16)),
        5.0
    ));
    assert!(aprox(medir_campo(FormatKey::Center, &Some(0_usize)), 1.0));

    // Nulos e zero (em `serialize_decimal`) não ocupam espaço.
    assert!(aprox(
        medir_campo(FormatKey::Value, &ComOptDecimal(None)),
        0.0
    ));
    assert!(aprox(
        medir_campo(FormatKey::Value, &ComDecimal(Decimal::ZERO)),
        0.0
    ));
    assert!(aprox(medir_campo(FormatKey::Default, &None::<String>), 0.0));

    // Datas, textos e wrappers.
    let data = NaiveDate::from_ymd_opt(2026, 1, 31);
    assert!(aprox(medir_campo(FormatKey::Date, &data), LARGURA_DATE));
    assert!(aprox(
        medir_campo(FormatKey::Default, &String::from(CHAVE_44)),
        46.15
    ));
    assert!(aprox(
        medir_campo(FormatKey::Default, &Arc::<str>::from(CHAVE_44)),
        46.15
    ));
    assert!(aprox(
        medir_campo(FormatKey::Default, &Some(Arc::<str>::from("ab"))),
        2.05
    ));
    assert!(aprox(
        medir_campo(
            FormatKey::Default,
            &vec!["ab".to_string(), "ab".to_string()]
        ),
        largura_texto("ab, ab")
    ));

    // Unit (sem conteúdo visível) não ocupa espaço.
    assert!(aprox(medir_campo(FormatKey::Default, &()), 0.0));
}

#[test]
/// Conteúdo, cabeçalho e limites determinam a largura da coluna.
fn largura_da_coluna_respeita_conteudo_cabecalho_e_limites() {
    // Coluna vazia: vale o mínimo.
    let largura = largura_da_coluna(0.0, "Código");
    assert!((WIDTH_MIN..WIDTH_MIN + 2.0).contains(&largura), "{largura}");

    // Texto enorme: vale o máximo.
    assert!(aprox(
        largura_da_coluna(largura_texto(&"x".repeat(1000)), "Texto"),
        WIDTH_MAX
    ));

    // Chave crua de 44 dígitos: 46,15 × 9/6,8 + margem = 64,08 → 65.
    assert!(aprox(
        largura_da_coluna(largura_texto(CHAVE_44), "Chave"),
        65.0
    ));

    // Rótulo longo ocupa mais que um curto e cabe no texto na fonte dos dados.
    let curta = largura_da_coluna(largura_texto("Soma"), "Natureza");
    let longa = largura_da_coluna(largura_texto(ROTULO), "Natureza");
    assert!(longa > curta);
    assert!(longa >= largura_texto(ROTULO) * FONT_SIZE / FONTE_PADRAO);

    // O cabeçalho nunca fica abaixo da sua palavra mais larga.
    let palavra = "Palavra_Muito_Longa_Do_Cabecalho";
    assert!(largura_da_coluna(0.0, palavra) > palavra.len() as f64);
}

#[test]
/// Regressão: a chave formatada (59 caracteres, com `-`, `.` e `/`) ocupava 94 unidades
/// (fator fixo de 1,60 sobre a contagem de caracteres); agora ocupa o que o Excel desenha.
fn chave_formatada_do_excel_tem_largura_justa() {
    let headers = DocsFiscais::get_headers();
    let configs = configs_de(headers, SHEET);
    let idx = indice_da_coluna(headers, "Chave do Documento");

    let formatada = doc_com_chave(CHAVE_44, true);
    assert_eq!(formatada.chave_doc.len(), 59);
    let larguras = medir_larguras(&[formatada], headers, &configs);
    // 44 dígitos + 8 '-' (0,6) + 6 '.' (0,5) + 1 '/' (0,6) + 58 × 0,05 = 55,30; × 9/6,8 + 3 = 76,19.
    assert!(aprox(larguras[idx], 77.0), "{}", larguras[idx]);
    assert!(larguras[idx] < 94.0);

    let crua = doc_com_chave(CHAVE_44, false);
    let larguras = medir_larguras(&[crua], headers, &configs);
    assert!(aprox(larguras[idx], 65.0), "{}", larguras[idx]);
}

#[test]
fn a_largura_acompanha_o_maior_valor_de_todas_as_linhas() {
    let headers = DocsFiscais::get_headers();
    let configs = configs_de(headers, SHEET);
    let idx = indice_da_coluna(headers, "Chave do Documento");

    let curta = doc_com_chave("123", false);
    let longa = doc_com_chave(CHAVE_44, false);

    let so_curta = medir_larguras(std::slice::from_ref(&curta), headers, &configs);
    let ambas = medir_larguras(&[curta, longa.clone(), longa], headers, &configs);

    assert!(ambas[idx] > so_curta[idx]);
    assert!(aprox(ambas[idx], 65.0));
}

#[test]
fn todas_as_larguras_ficam_entre_o_minimo_e_o_maximo() {
    let headers = DocsFiscais::get_headers();
    let configs = configs_de(headers, SHEET);

    for linhas in [vec![], vec![DocsFiscais::default()]] {
        let larguras = medir_larguras(&linhas, headers, &configs);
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
fn auto_fit_grava_a_planilha_e_respeita_o_limite_de_colunas_do_excel() {
    let headers = DocsFiscais::get_headers();
    let configs = configs_de(headers, SHEET);
    let linhas = [doc_com_chave(CHAVE_44, true)];

    let mut worksheet = Worksheet::new();
    assert!(auto_fit(&mut worksheet, &linhas, headers, &configs).is_ok());

    let excesso = vec!["c"; COLUNAS_MAX_EXCEL + 1];
    let mut worksheet = Worksheet::new();
    assert!(auto_fit::<DocsFiscais>(&mut worksheet, &[], &excesso, &[]).is_err());
}
