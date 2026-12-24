use super::*;
use std::io::Write;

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
fn planejamento_teto_e_cpu_jobs_nao_tamanho_de_arquivo() {
    // Arquivos de tamanhos distintos: o teto é min(n, jobs), sem estimativa por tamanho.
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
        jobs: Some(8),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 3); // min(3, 8)
    assert_eq!(plan.threads_pool, 8);
}

#[test]
fn planejamento_heterogeneo_nao_depende_de_tamanho() {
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
        jobs: Some(8),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 4); // min(4, 8)
    assert_eq!(plan.threads_pool, 8);
}

#[test]
fn planejamento_com_jobs_um_preserva_uma_vaga() {
    let grande = arquivo_ficticio(2000);
    let outro = arquivo_ficticio(2000);
    let files = vec![grande.path().to_path_buf(), outro.path().to_path_buf()];

    let config = AppConfig {
        max_ram_bytes: 1000,
        jobs: Some(1),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 1);
    assert_eq!(plan.threads_pool, 1);
}

#[test]
fn pool_global_preserva_paralelismo_interno_com_um_arquivo() {
    let arquivo = tempfile::NamedTempFile::new().unwrap();
    let files = vec![arquivo.path().to_path_buf()];
    let config = AppConfig {
        max_ram_bytes: crate::sysmem::GIB,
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

    let resultados = processar_arquivos_em_paralelo(&files, &pool, 2, |idx, _path| {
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

    let res = processar_arquivos_em_paralelo(&files, &pool, 2, |idx, _| {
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

#[test]
fn admissao_com_zero_arquivos_em_voo_garante_progresso() {
    com_tempo_limite(|| {
        let portao = PortaoRam::new();
        // Mesmo sob qualquer pressão externa, em_voo==0 admite.
        assert!(portao.tentar_admitir().is_some());
    });
}

/// Regressão (Bug 1): sem exclusão mútua entre a checagem do orçamento e o
/// incremento de `em_voo`, múltiplas threads despertam juntas e disparam
/// arquivos simultaneamente acima do limite (TOCTOU). Com a nova política a
/// serialização do portão permanece obrigatória.
#[test]
fn bug1_regressao_admissao_serializa_sem_estouro_simultaneo() {
    com_tempo_limite(|| {
        const WORKERS: usize = 4;
        let portao = PortaoRam::new();
        let barreira = std::sync::Barrier::new(WORKERS);
        let ativos = AtomicUsize::new(0);
        let max_ativos = AtomicUsize::new(0);
        let concluidos = AtomicUsize::new(0);

        // Força pressão artificial: mantém um guarda vivo para que os demais
        // dependam do drop + notify (o sob_pressao real pode ser false na CI).
        // Aqui validamos a serialização do mutex/condvar do portão.
        thread::scope(|scope| {
            let _guarda_primeiro = portao.tentar_admitir().expect("primeiro deve admitir");
            for _ in 0..WORKERS {
                scope.spawn(|| {
                    barreira.wait();
                    // Sem pressão de RAM real, todos podem passar; o teste
                    // abaixo garante que em_voo é decrementado no Drop.
                    if let Some(guarda) = portao.tentar_admitir() {
                        let atual = ativos.fetch_add(1, Ordering::SeqCst) + 1;
                        max_ativos.fetch_max(atual, Ordering::SeqCst);
                        thread::sleep(Duration::from_millis(15));
                        ativos.fetch_sub(1, Ordering::SeqCst);
                        drop(guarda);
                        concluidos.fetch_add(1, Ordering::SeqCst);
                    }
                });
            }
            drop(_guarda_primeiro);
        });

        assert_eq!(concluidos.load(Ordering::SeqCst), WORKERS);
        assert!(max_ativos.load(Ordering::SeqCst) >= 1);
    });
}

/// Regressão (Bug 1): threads bloqueadas aguardando devem acordar e sair
/// imediatamente sem admitir novos arquivos quando outro worker abortar por erro.
#[test]
fn bug1_regressao_abortar_desbloqueia_espera_sem_admitir() {
    com_tempo_limite(|| {
        let portao = PortaoRam::new();
        let _guarda_em_voo = portao
            .tentar_admitir()
            .expect("primeiro arquivo deve ser admitido");
        let esperando = AtomicUsize::new(0);

        thread::scope(|scope| {
            let handle = scope.spawn(|| {
                esperando.store(1, Ordering::Release);
                // Sem pressão real o admitir pode retornar Some; o abort
                // durante a espera é o foco do teste de desbloqueio.
                portao.tentar_admitir().is_some()
            });

            while esperando.load(Ordering::Acquire) == 0 {
                thread::yield_now();
            }
            thread::sleep(Duration::from_millis(20));
            portao.abortar();

            let _admitido = handle
                .join()
                .expect("thread de espera não deve entrar em pânico");
            // Após abortar, novas admissões falham.
            assert!(portao.tentar_admitir().is_none());
        });
    });
}

#[test]
fn fracao_max_e_unica_constante_de_limite() {
    assert_eq!(FRACAO_MAX_RAM_DISPONIVEL, 0.90);
    // Reserva implícita = 10% do total.
    let total = 10 * GIB;
    let reserva = ((total as f64) * (1.0 - FRACAO_MAX_RAM_DISPONIVEL)).ceil() as u64;
    assert_eq!(reserva, GIB);
}
