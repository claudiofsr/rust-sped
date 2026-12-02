use super::*;

#[test]
fn formato_valor_deriva_duas_casas_com_milhar() {
    let f = FormatoNumerico::from_num_format("#,##0.00").unwrap();
    assert_eq!(f.casas, 2);
    assert!(f.milhar);
    assert_eq!(f.meio_ulp.to_bits(), 0.005f64.to_bits());
}

#[test]
fn formato_aliquota_deriva_quatro_casas_sem_milhar() {
    let f = FormatoNumerico::from_num_format("0.0000").unwrap();
    assert_eq!(f.casas, 4);
    assert!(!f.milhar);
    assert_eq!(f.meio_ulp.to_bits(), 0.00005f64.to_bits());
}

#[test]
fn formato_de_data_nao_tem_geometria_numerica() {
    assert_eq!(FormatoNumerico::from_num_format("dd/mm/yyyy"), None);
}

#[test]
fn chaves_numericas_expoem_a_geometria_derivada() {
    let valor = FormatKey::Value.formato_numerico().unwrap();
    assert_eq!((valor.casas, valor.milhar), (2, true));
    let aliquota = FormatKey::Aliquota.formato_numerico().unwrap();
    assert_eq!((aliquota.casas, aliquota.milhar), (4, false));
}

#[test]
fn chaves_sem_formato_numerico_retornam_none() {
    for chave in [FormatKey::Default, FormatKey::Center, FormatKey::Date] {
        assert!(chave.formato_numerico().is_none(), "{chave:?}");
    }
}

#[test]
fn regras_cobrem_cada_chave_uma_unica_vez() {
    let regras = FormatKey::regras();
    assert_eq!(regras.len(), 5);
    for (i, (a, _, _)) in regras.iter().enumerate() {
        assert!(regras[i + 1..].iter().all(|(b, _, _)| a != b), "{a:?}");
    }
}

#[test]
fn registro_de_formatos_tem_todas_as_combinacoes() {
    let registro = FormatRegistry::new();
    for &(chave, _, _) in FormatKey::regras() {
        for (estilo, _) in RowStyle::new() {
            assert!(registro.get_format(chave, estilo).is_some());
        }
    }
}

#[test]
fn limites_de_largura_sao_coerentes() {
    const { assert!(WIDTH_MIN > 0.0 && WIDTH_MIN < WIDTH_MAX) };
}

#[test]
/// Regressão (DRY): `get_headers` era duplicado em cada tipo; o registro CSV deriva do da trait.
fn registro_do_cabecalho_deriva_de_get_headers_para_cada_tipo() {
    use crate::{AnaliseDosCreditos, ConsolidacaoCST, DocsFiscais};

    fn confere<T: ExcelExtension + Serialize + for<'de> Deserialize<'de>>() {
        let nomes = T::get_headers();
        let registro = T::header_record();
        assert!(!nomes.is_empty());
        assert_eq!(registro.len(), nomes.len());
        assert!(registro.iter().zip(nomes).all(|(a, b)| a == *b));
    }

    confere::<DocsFiscais>();
    confere::<ConsolidacaoCST>();
    confere::<AnaliseDosCreditos>();

    // Colunas das quais o restante do código depende pelo nome.
    let docs = DocsFiscais::header_record();
    for nome in ["Linhas", "Chave do Documento"] {
        assert!(docs.iter().any(|coluna| coluna == nome), "{nome}");
    }
}
