//! Todos os testes de CNPJ. Os valores são fictícios ou exemplos públicos de documentação.

use std::path::Path;

use super::{CNPJ_BASE_LEN, CNPJ_LEN, Cnpj, ToCNPJ};

fn normalizar_cnpj(valor: &str) -> Option<[u8; CNPJ_LEN]> {
    Cnpj::parse_valido(valor).ok().map(|c| c.0)
}
use crate::{EFDError, EFDResult, Registro0000, SpedParser};

const NUMERICO: &str = "11222333000181";
const ALFANUMERICO: &str = "12ABC34501DE35";
const ALFABETO: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

/// Implementação de referência, independente, com a tabela de pesos explícita.
fn com_dvs(base: &str) -> String {
    const PESOS: [u32; 13] = [6, 5, 4, 3, 2, 9, 8, 7, 6, 5, 4, 3, 2];
    let mut cnpj = base.to_string();

    for _ in 0..2 {
        let pesos = &PESOS[PESOS.len() - cnpj.len()..];
        let soma: u32 = cnpj
            .bytes()
            .zip(pesos)
            .map(|(byte, peso)| u32::from(byte - 48) * peso)
            .sum();
        let resto = soma % 11;
        let dv = if resto < 2 { 0 } else { 11 - resto };
        cnpj.push_str(&dv.to_string());
    }
    cnpj
}

fn normalizado(valor: &str) -> Option<String> {
    normalizar_cnpj(valor).map(|cnpj| cnpj.iter().map(|&b| char::from(b)).collect())
}

fn ler(valor: Option<&str>) -> EFDResult<Option<String>> {
    valor
        .to_optional_cnpj(Path::new("ficticio.txt"), 1, "0000", "CNPJ")
        .map(|cnpj| cnpj.map(|c| c.to_string()))
}

#[test]
fn aceita_vetores_conhecidos() {
    for cnpj in [NUMERICO, ALFANUMERICO, "00000000000191", "12345678000195"] {
        assert_eq!(normalizado(cnpj).as_deref(), Some(cnpj));
        assert_eq!(com_dvs(&cnpj[..CNPJ_BASE_LEN]), cnpj);
    }
}

#[test]
fn aceita_separadores_minusculas_e_espacos() {
    for valor in [
        "12.ABC.345/01DE-35",
        "12.abc.345/01de-35",
        " 12ABC34501DE35 ",
        "\t12ABC345 01DE35\t",
        "1-2.A/BC34501DE35",
    ] {
        assert_eq!(
            normalizado(valor).as_deref(),
            Some(ALFANUMERICO),
            "{valor:?}"
        );
    }
}

#[test]
fn somente_um_dos_cem_pares_de_dvs_e_valido() {
    for cnpj in [NUMERICO, ALFANUMERICO] {
        let base = &cnpj[..CNPJ_BASE_LEN];
        let validos: Vec<String> = (0..100)
            .map(|dv| format!("{base}{dv:02}"))
            .filter(|valor| normalizado(valor).is_some())
            .collect();
        assert_eq!(validos, [cnpj]);
    }
}

#[test]
fn todo_caractere_do_alfabeto_em_toda_posicao_da_base() {
    for modelo in [NUMERICO, ALFANUMERICO] {
        for posicao in 0..CNPJ_BASE_LEN {
            for c in ALFABETO.chars() {
                let mut base = modelo[..CNPJ_BASE_LEN].to_string();
                base.replace_range(posicao..=posicao, &c.to_string());
                let cnpj = com_dvs(&base);
                assert_eq!(normalizado(&cnpj), Some(cnpj.clone()));
                assert_eq!(normalizado(&cnpj.to_lowercase()), Some(cnpj));
            }
        }
    }
}

#[test]
fn varredura_de_raizes_numericas_confere_com_a_referencia() {
    for n in 1..20_000_u64 {
        let cnpj = com_dvs(&format!("{:012}", n * 49_999_999));
        assert_eq!(normalizado(&cnpj), Some(cnpj.clone()));
    }
}

#[test]
fn letra_nos_digitos_verificadores_e_rejeitada() {
    for posicao in CNPJ_BASE_LEN..CNPJ_LEN {
        for c in ('A'..='Z').chain('a'..='z') {
            let mut valor = ALFANUMERICO.to_string();
            valor.replace_range(posicao..=posicao, &c.to_string());
            assert_eq!(normalizado(&valor), None, "{valor}");
        }
    }
}

#[test]
fn todo_caractere_ascii_nao_permitido_e_rejeitado() {
    for c in (0..=127_u8).map(char::from) {
        if c.is_ascii_alphanumeric() || ".-/ \t".contains(c) {
            continue;
        }
        for posicao in 0..=CNPJ_LEN {
            let mut valor = NUMERICO.to_string();
            valor.insert(posicao, c);
            assert_eq!(normalizado(&valor), None, "{valor:?}");
        }
    }
}

#[test]
fn caracteres_unicode_sao_rejeitados() {
    for c in ['é', 'Ａ', '１', '–', '\u{a0}', '\u{200b}', '🦀'] {
        assert_eq!(normalizado(&format!("{NUMERICO}{c}")), None, "{c:?}");
    }
}

#[test]
fn todo_comprimento_diferente_de_14_e_rejeitado() {
    let longo = NUMERICO.repeat(3);
    for len in (0..=longo.len()).filter(|&len| len != CNPJ_LEN) {
        assert_eq!(normalizado(&longo[..len]), None, "comprimento {len}");
    }
    assert_eq!(normalizado(".-/ \t"), None);
}

/// Regressão: CNPJs somente numéricos eram aceitos sem conferência dos DVs.
#[test]
fn regressao_cnpj_numerico_com_dv_incorreto_e_rejeitado() {
    for valor in ["11222333000182", "11222333000191", "12345678901234"] {
        assert_eq!(normalizado(valor), None, "{valor}");
    }
}

#[test]
fn campo_ausente_ou_vazio() {
    for valor in [None, Some(""), Some("   "), Some("\t")] {
        assert!(matches!(ler(valor), Ok(None)), "{valor:?}");
        let erro = valor
            .to_cnpj(Path::new("ficticio.txt"), 1, "0000", "CNPJ")
            .expect_err("campo obrigatório");
        assert!(matches!(erro.flatten(), EFDError::KeyNotFound(campo) if campo == "CNPJ"));
    }
}

#[test]
fn erro_preserva_o_valor_original() {
    let erro = ler(Some("12.abc.345/01de-34")).expect_err("DV incorreto");
    assert!(matches!(
        erro.flatten(),
        EFDError::InvalidCNPJ { cnpj, linha_num: 1, .. } if cnpj == "12.abc.345/01de-34"
    ));
}

#[test]
fn formata_sem_trocar_os_caracteres() {
    let mut buf = String::new();
    Cnpj::format(NUMERICO, &mut buf);
    assert_eq!(buf, "11.222.333/0001-81");
    Cnpj::format(ALFANUMERICO, &mut buf);
    assert_eq!(buf, "12.ABC.345/01DE-35");
    Cnpj::format("12abc34501de35", &mut buf);
    assert_eq!(buf, "12.ABC.345/01DE-35");
}

#[test]
fn formatacao_preserva_valores_fora_do_padrao() {
    let mut buf = String::new();
    for valor in [
        "",
        "123",
        "12.ABC.345/01DE-35",
        "123456789012345",
        "1234567890123é",
    ] {
        Cnpj::format(valor, &mut buf);
        assert_eq!(buf, valor);
    }
}

fn registro_0000(cnpj: &str) -> EFDResult<Registro0000> {
    let campos = [
        "",
        "0000",
        "003",
        "1",
        "",
        "",
        "01012018",
        "31012018",
        "EMPRESA FICTICIA",
        cnpj,
        "SP",
        "3550308",
        "",
        "00",
        "0",
        "",
    ];
    Registro0000::parse_reg(Path::new("ficticio.txt"), 1, &campos)
}

#[test]
fn registro_0000_normaliza_e_extrai_a_raiz() -> EFDResult<()> {
    let registro = registro_0000("12.abc.345/01de-35")?;
    assert_eq!(registro.get_cnpj().as_ref(), ALFANUMERICO);
    assert_eq!(registro.get_cnpj_base().as_ref(), "12ABC345");
    Ok(())
}

#[test]
fn registro_0000_exige_cnpj_valido() {
    let ausente = registro_0000("").expect_err("CNPJ ausente");
    assert!(matches!(ausente.flatten(), EFDError::KeyNotFound(_)));

    for valor in ["CNPJ-INVALIDO", "12ABC34501DE34", "11222333000182"] {
        let erro = registro_0000(valor).expect_err(valor);
        assert!(matches!(erro.flatten(), EFDError::InvalidCNPJ { .. }));
    }
}

#[test]
fn cnpj_struct_expoe_propriedades_e_rejeita_sequencia_repetida() {
    assert!(Cnpj::parse_valido("00000000000000").is_err());
    assert!(Cnpj::parse_valido("11111111111111").is_err());

    let c = Cnpj::parse_valido("12.abc.345/01de-35").unwrap();
    assert_eq!(c.as_str(), "12ABC34501DE35");
    assert_eq!(c.base(), "12ABC345");
    assert_eq!(c.base_formatada(), "12.ABC.345");
    assert_eq!(c.ordem(), "01DE");
    assert_eq!(c.dv(), "35");
    assert_eq!(c.formatado(), "12.ABC.345/01DE-35");

    let json = serde_json::to_string(&c).unwrap();
    assert_eq!(json, r#""12ABC34501DE35""#);
    let back: Cnpj = serde_json::from_str(&json).unwrap();
    assert_eq!(back, c);
}

#[test]
fn cnpj_write_formatted_preserva_validos_e_fora_do_padrao() {
    for valor in [NUMERICO, ALFANUMERICO, "123", ""] {
        let mut via_format = String::new();
        Cnpj::format(valor, &mut via_format);
        let mut via_write = String::new();
        Cnpj::write_formatted(valor, &mut via_write).unwrap();
        assert_eq!(via_write, via_format);
    }
}
