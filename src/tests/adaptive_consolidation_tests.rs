use super::decidir_consolidacao_paralela;
use crate::sysmem::{GIB, RamDoSistema};

#[test]
fn permite_paralelismo_com_orcamento_suficiente() {
    let ram = Some(RamDoSistema {
        total: 64 * GIB,
        disponivel: 32 * GIB,
    });
    let (_, bytes, disponivel, orcamento, estimativa) =
        decidir_consolidacao_paralela(ram, 40 * GIB, Some(4 * GIB), 4).unwrap();

    assert_eq!(bytes, 4 * GIB);
    assert_eq!(disponivel, 32 * GIB);
    assert_eq!(orcamento, ((32 * GIB) as f64 * 0.90) as u64);
    assert_eq!(estimativa, 4 * GIB);
    assert!(estimativa <= orcamento);
}

#[test]
fn usa_consolidacao_sequencial_quando_estimativa_excede_orcamento() {
    let ram = Some(RamDoSistema {
        total: 64 * GIB,
        disponivel: 4 * GIB,
    });
    let (paralelo, _, _, orcamento, estimativa) =
        decidir_consolidacao_paralela(ram, 40 * GIB, Some(8 * GIB), 4).unwrap();

    assert!(!paralelo);
    assert!(estimativa > orcamento);
}

#[test]
fn nao_paraleliza_com_um_worker() {
    let ram = Some(RamDoSistema {
        total: 64 * GIB,
        disponivel: 32 * GIB,
    });
    let (paralelo, ..) = decidir_consolidacao_paralela(ram, 40 * GIB, Some(GIB), 1).unwrap();

    assert!(!paralelo);
}

#[test]
fn limita_orcamento_a_90_por_cento_da_ram_total_e_disponivel() {
    let ram = Some(RamDoSistema {
        total: 64 * GIB,
        disponivel: 64 * GIB,
    });
    let (_, _, disponivel, orcamento, _) =
        decidir_consolidacao_paralela(ram, 64 * GIB, Some(GIB), 4).unwrap();

    assert_eq!(disponivel, 64 * GIB);
    assert_eq!(orcamento, ((64 * GIB) as f64 * 0.90) as u64);
}

#[test]
fn usa_o_menor_valor_entre_ram_atual_e_disponibilidade_inicial() {
    let ram = Some(RamDoSistema {
        total: 64 * GIB,
        disponivel: 32 * GIB,
    });
    let (_, _, disponivel, _, _) =
        decidir_consolidacao_paralela(ram, 8 * GIB, Some(GIB), 4).unwrap();

    assert_eq!(disponivel, 8 * GIB);
}

#[test]
fn nao_paraleliza_sem_deteccao_ou_estimativa_confiavel() {
    assert!(decidir_consolidacao_paralela(None, 8 * GIB, Some(GIB), 4).is_none());

    let ram = Some(RamDoSistema {
        total: 64 * GIB,
        disponivel: 32 * GIB,
    });
    assert!(decidir_consolidacao_paralela(ram, 8 * GIB, None, 4).is_none());
}
