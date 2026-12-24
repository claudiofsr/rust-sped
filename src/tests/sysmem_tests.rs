use super::*;
use std::{io::Write, sync::Arc};

fn arquivo_ficticio(tamanho: usize) -> tempfile::NamedTempFile {
    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    tmp.write_all(&vec![b'0'; tamanho]).unwrap();
    tmp.flush().unwrap();
    tmp
}

#[test]
fn orcamento_nao_inventa_um_gib_quando_disponibilidade_e_menor() {
    let ram = RamDoSistema {
        total: 8 * GIB,
        disponivel: GIB / 4,
    };
    assert_eq!(orcamento_bruto(Some(ram)), GIB / 4);
}

#[test]
fn fallback_sem_deteccao_e_conservador() {
    assert_eq!(orcamento_bruto(None), GIB);
}

#[test]
fn ram_do_sistema_e_coerente() {
    if let Some(ram) = ram_do_sistema() {
        assert!(ram.total > 0);
        assert!(ram.disponivel <= ram.total);
    }
}

#[test]
fn orcamento_utilizavel_respeita_teto_de_90_por_cento() {
    let config = AppConfig {
        max_ram_bytes: 10 * GIB,
        ..Default::default()
    };
    assert_eq!(FRACAO_MAX_RAM_DISPONIVEL, 0.90);
    assert_eq!(orcamento_utilizavel(&config), 9 * GIB);
}

#[test]
fn planejamento_limita_arquivos_a_90_por_cento_sem_estrangular_cpu() {
    // 3 arquivos de 1000 bytes * mem_factor 6 = 6000 bytes cada.
    // 90% de 14_000 bytes = 12_600 bytes -> cabem 2 arquivos (12_000 <= 12_600), não 3 (18_000).
    let a = arquivo_ficticio(1000);
    let b = arquivo_ficticio(1000);
    let c = arquivo_ficticio(1000);
    let files = vec![
        a.path().to_path_buf(),
        b.path().to_path_buf(),
        c.path().to_path_buf(),
    ];

    let config = AppConfig {
        max_ram_bytes: 14_000,
        mem_factor: 6.0,
        jobs: Some(8),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 2);
    // O pool preserva as 8 threads de CPU para processar os 2 arquivos mais rápido.
    assert_eq!(plan.threads_pool, 8);
}

#[test]
fn planejamento_heterogeneo_aproveita_ram_para_arquivos_menores() {
    // 1 arquivo grande (1000 * 6 = 6000) + 3 pequenos (200 * 6 = 1200 cada).
    // 90% de 10_000 = 9_000 -> 6000 + 1200 + 1200 = 8400 <= 9000 (3 simultâneos).
    let grande = arquivo_ficticio(1000);
    let p1 = arquivo_ficticio(200);
    let p2 = arquivo_ficticio(200);
    let p3 = arquivo_ficticio(200);
    let files = vec![
        p1.path().to_path_buf(),
        grande.path().to_path_buf(),
        p2.path().to_path_buf(),
        p3.path().to_path_buf(),
    ];

    let config = AppConfig {
        max_ram_bytes: 10_000,
        mem_factor: 6.0,
        jobs: Some(8),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 3);
    assert_eq!(plan.threads_pool, 8);
}

#[test]
fn planejamento_com_pico_acima_de_90_por_cento_executa_um_por_vez_com_todas_threads() {
    let grande = arquivo_ficticio(2000);
    let outro = arquivo_ficticio(2000);
    let files = vec![grande.path().to_path_buf(), outro.path().to_path_buf()];

    let config = AppConfig {
        max_ram_bytes: 1000,
        mem_factor: 6.0,
        jobs: Some(4),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 1);
    assert_eq!(plan.threads_pool, 4);
}

#[test]
fn processar_arquivos_em_paralelo_limita_concorrencia_e_preserva_ordem() -> EFDResult<()> {
    let tmps: Vec<_> = (1..=6).map(|i| arquivo_ficticio(i * 100)).collect();
    let files: Vec<PathBuf> = tmps.iter().map(|t| t.path().to_path_buf()).collect();
    let pool = criar_pool_rayon(4, "teste")?;

    let ativos = AtomicUsize::new(0);
    let pico_ativos = AtomicUsize::new(0);

    let resultados = processar_arquivos_em_paralelo(&files, &pool, 2, 6.0, |idx, _path| {
        let agora = ativos.fetch_add(1, Ordering::SeqCst) + 1;
        pico_ativos.fetch_max(agora, Ordering::SeqCst);
        thread::sleep(std::time::Duration::from_millis(10));
        ativos.fetch_sub(1, Ordering::SeqCst);
        Ok(idx * 10)
    })?;

    assert!(pico_ativos.load(Ordering::SeqCst) <= 2);
    assert_eq!(resultados, vec![0, 10, 20, 30, 40, 50]);
    Ok(())
}

#[test]
fn processar_arquivos_em_paralelo_propaga_erro() -> EFDResult<()> {
    let tmps: Vec<_> = (0..4).map(|_| arquivo_ficticio(10)).collect();
    let files: Vec<PathBuf> = tmps.iter().map(|t| t.path().to_path_buf()).collect();
    let pool = criar_pool_rayon(4, "teste_erro")?;

    let res = processar_arquivos_em_paralelo(&files, &pool, 2, 6.0, |idx, _| {
        if idx == 2 {
            Err(EFDError::Other("falha simulada".into()))
        } else {
            Ok(idx)
        }
    });

    assert!(res.is_err());
    Ok(())
}

#[test]
fn orcamento_utilizavel_compartilha_o_teto_de_90_por_cento() {
    let config = AppConfig {
        max_ram_bytes: 1_000,
        ..Default::default()
    };
    assert_eq!(limitar_ram(1_000), 900);
    assert_eq!(orcamento_utilizavel(&config), limitar_ram(1_000));
}

/// Executa `f` em outra thread e falha se ela não concluir em 5 segundos.
fn com_tempo_limite(f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        f();
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_secs(5))
        .expect("a admissão por RAM não pode bloquear indefinidamente");
}

/// Regressão: o planejamento estático (tamanho × mem_factor) subestimava o pico
/// real e `-sr 1 8` estourava a RAM. A admissão deve reavaliar a RAM disponível
/// atual até que o pico estimado do próximo arquivo caiba.
#[test]
fn admissao_reavalia_a_ram_ate_o_pico_caber() {
    let consultas = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&consultas);
    com_tempo_limite(move || {
        aguardar_ram(1_000, &AtomicUsize::new(1), || {
            if c.fetch_add(1, Ordering::SeqCst) < 2 {
                0
            } else {
                2_000
            }
        });
    });
    assert!(
        consultas.load(Ordering::SeqCst) >= 3,
        "a RAM disponível deve ser reavaliada até a liberação"
    );
}

#[test]
fn admissao_imediata_quando_o_pico_cabe_na_ram_atual() {
    com_tempo_limite(|| aguardar_ram(900, &AtomicUsize::new(3), || 900));
}

#[test]
fn admissao_com_zero_arquivos_em_voo_garante_progresso() {
    com_tempo_limite(|| aguardar_ram(u64::MAX, &AtomicUsize::new(0), || 0));
}
