//! RAM do sistema e planejamento ótimo de paralelismo (máx. 90% da RAM disponível).
//!
//! Toda a dependência de `sysinfo` e a decisão unificada de quantos arquivos EFD
//! processar em paralelo ficam centralizadas neste arquivo (Deep DRY).

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use sysinfo::System;

use crate::{AppConfig, EFDError, EFDResult};

pub(crate) const KIB: u64 = 1024;
pub(crate) const MIB: u64 = 1024 * KIB;
pub(crate) const GIB: u64 = 1024 * MIB;

/// Fração máxima da RAM disponível que pode ser utilizada (90%).
pub const FRACAO_MAX_RAM_DISPONIVEL: f64 = 0.90;

/// Usado quando a RAM não pode ser detectada (conservador).
const RAM_SEM_DETECCAO: u64 = GIB;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RamDoSistema {
    /// RAM total (limitada pelo cgroup, se houver), em bytes.
    pub total: u64,
    /// RAM disponível agora (inclui cache reclamável), em bytes.
    pub disponivel: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanejamentoParalelo {
    /// Threads do pool Rayon (CPU / `--jobs`), usadas internamente por cada arquivo.
    pub threads_pool: usize,
    /// Nº máximo de arquivos EFD analisados ao mesmo tempo (limitado a 90% da RAM).
    pub arquivos_simultaneos: usize,
}

pub(crate) fn formatar_bytes(bytes: u64) -> String {
    if bytes >= GIB {
        format!("{:.2} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.2} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Lê a RAM do sistema. Em Linux dentro de contêiner (cgroup), respeita o limite do cgroup.
pub fn ram_do_sistema() -> Option<RamDoSistema> {
    let mut sistema = System::new().ok()?;
    sistema.refresh_memory();
    let mut total = sistema.total_memory();
    let mut disponivel = sistema.available_memory();

    // `cgroup_limits` só existe em Linux (retorna None nos demais sistemas).
    if let Some(cgroup) = sistema.cgroup_limits()
        && cgroup.total_memory > 0
    {
        total = total.min(cgroup.total_memory);
        disponivel = disponivel.min(cgroup.free_memory);
    }

    disponivel = disponivel.min(total);
    (total > 0).then_some(RamDoSistema { total, disponivel })
}

/// Orçamento bruto de RAM disponível em bytes. Não eleva uma disponibilidade
/// baixa para 1 GiB: o planejamento posterior deve trabalhar com o limite real.
fn orcamento_bruto(ram: Option<RamDoSistema>) -> u64 {
    ram.map_or(RAM_SEM_DETECCAO, |memoria| {
        memoria.disponivel.min(memoria.total)
    })
}

/// Orçamento de RAM disponível detectada pelo sistema, em bytes
/// (ou 1 GiB conservador se a detecção falhar).
pub fn orcamento_de_ram() -> u64 {
    match ram_do_sistema() {
        Some(ram) => orcamento_bruto(Some(ram)),
        None => {
            log::warn!(
                "Não foi possível detectar a RAM do sistema: usando {} GiB.",
                RAM_SEM_DETECCAO / GIB
            );
            orcamento_bruto(None)
        }
    }
}

/// Limite máximo utilizável de RAM em bytes: 90% da RAM disponível.
pub fn orcamento_utilizavel(config: &AppConfig) -> u64 {
    limitar_ram(config.max_ram_bytes)
}

/// Teto de 90% aplicado a um orçamento de RAM em bytes.
fn limitar_ram(bytes: u64) -> u64 {
    (bytes as f64 * FRACAO_MAX_RAM_DISPONIVEL).floor() as u64
}

/// Orçamento de RAM disponível neste instante (90%), reavaliado a cada chamada.
fn orcamento_atual() -> u64 {
    limitar_ram(orcamento_bruto(ram_do_sistema()))
}

/// Admissão por RAM real: aguarda até que o pico estimado do próximo arquivo
/// caiba no orçamento atual, que já reflete o consumo dos arquivos em voo.
/// Com nenhum arquivo em voo, admite de imediato (um por vez) para garantir progresso.
fn aguardar_ram(pico: u64, em_voo: &AtomicUsize, orcamento: impl Fn() -> u64) {
    while em_voo.load(Ordering::Acquire) > 0 && pico > orcamento() {
        thread::sleep(Duration::from_millis(200));
    }
}

pub(crate) fn tamanho_do_arquivo(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn pico_estimado_arquivo(path: &Path, mem_factor: f64) -> u64 {
    let bytes = tamanho_do_arquivo(path);
    (bytes as f64 * mem_factor.max(1.0)).ceil().max(1.0) as u64
}

/// Decide o nº de threads do pool Rayon e quantos arquivos EFD analisar
/// simultaneamente obedecendo ao limite máximo de 90% da RAM disponível.
///
/// Separar `threads_pool` de `arquivos_simultaneos` evita estrangular o
/// paralelismo interno (`read_and_parse_file`, `SpedContext`, blocos e Excel)
/// quando a RAM restringe o lote a 1 ou poucos arquivos ao mesmo tempo.
pub fn planejar_paralelismo(config: &AppConfig, files: &[PathBuf]) -> PlanejamentoParalelo {
    let threads_pool = config
        .jobs
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |n| n.get()))
        .max(1);

    if files.is_empty() {
        return PlanejamentoParalelo {
            threads_pool,
            arquivos_simultaneos: 1,
        };
    }

    let orcamento = orcamento_utilizavel(config);
    let mut picos_desc: Vec<u64> = files
        .iter()
        .map(|p| pico_estimado_arquivo(p, config.mem_factor))
        .collect();
    picos_desc.sort_unstable_by(|a, b| b.cmp(a));

    log::debug!(
        "RAM: limite de {} (90% de {}); maior pico estimado {}.",
        formatar_bytes(orcamento),
        formatar_bytes(config.max_ram_bytes),
        formatar_bytes(picos_desc[0])
    );

    let limite_arquivos = files.len().min(threads_pool);
    let mut soma_acumulada: u128 = 0;
    let mut por_ram = 0usize;
    for &pico in picos_desc.iter().take(limite_arquivos) {
        soma_acumulada += u128::from(pico);
        if soma_acumulada <= u128::from(orcamento) {
            por_ram += 1;
        } else {
            break;
        }
    }

    if por_ram == 0 {
        log::warn!(
            "Pico estimado do maior arquivo ({}) excede o limite de 90% da RAM ({}): processando um arquivo por vez. Ajuste --mem-factor ou --jobs.",
            formatar_bytes(picos_desc[0]),
            formatar_bytes(orcamento)
        );
        por_ram = 1;
    }

    PlanejamentoParalelo {
        threads_pool,
        arquivos_simultaneos: por_ram,
    }
}

/// Cria um pool Rayon nomeado e limitado a `threads` workers.
pub fn criar_pool_rayon(threads: usize, contexto: &str) -> EFDResult<rayon::ThreadPool> {
    let threads = threads.max(1);
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|erro| {
            EFDError::Other(format!(
                "não foi possível criar pool {contexto} ({threads} workers): {erro}"
            ))
        })
}

/// Processa `files` em paralelo limitando os arquivos simultâneos a `arquivos_simultaneos`,
/// agendando os maiores primeiro (LPT) para maximizar eficiência sem bloquear o pool Rayon,
/// e devolvendo os resultados na ordem original dos índices.
///
/// Cada arquivo só é admitido quando seu pico estimado (tamanho × `mem_factor`) cabe
/// em 90% da RAM disponível atual, reavaliada em tempo de execução: subestimações do
/// planejamento estático não estouram a memória.
pub fn processar_arquivos_em_paralelo<T, F>(
    files: &[PathBuf],
    pool: &rayon::ThreadPool,
    arquivos_simultaneos: usize,
    mem_factor: f64,
    operacao: F,
) -> EFDResult<Vec<T>>
where
    T: Send,
    F: Fn(usize, &Path) -> EFDResult<T> + Sync,
{
    if files.is_empty() {
        return Ok(Vec::new());
    }

    let mut ordem: Vec<usize> = (0..files.len()).collect();
    ordem.sort_unstable_by(|&a, &b| {
        tamanho_do_arquivo(&files[b])
            .cmp(&tamanho_do_arquivo(&files[a]))
            .then_with(|| a.cmp(&b))
    });

    let workers_arquivo = arquivos_simultaneos.min(files.len()).max(1);
    if workers_arquivo == 1 {
        let mut slots: Vec<Option<T>> = (0..files.len()).map(|_| None).collect();
        for idx in ordem {
            let valor = pool.install(|| operacao(idx, &files[idx]))?;
            slots[idx] = Some(valor);
        }
        return Ok(slots.into_iter().flatten().collect());
    }

    let slots: Mutex<Vec<Option<T>>> = Mutex::new((0..files.len()).map(|_| None).collect());
    let proximo = AtomicUsize::new(0);
    let em_voo = AtomicUsize::new(0);
    let abortar = AtomicBool::new(false);
    let primeiro_erro: Mutex<Option<EFDError>> = Mutex::new(None);

    thread::scope(|scope| {
        for _ in 0..workers_arquivo {
            scope.spawn(|| {
                while !abortar.load(Ordering::Relaxed) {
                    let pos = proximo.fetch_add(1, Ordering::Relaxed);
                    let Some(&idx) = ordem.get(pos) else {
                        break;
                    };
                    // Admissão por RAM real (o planejamento estático pode subestimar o pico).
                    aguardar_ram(
                        pico_estimado_arquivo(&files[idx], mem_factor),
                        &em_voo,
                        orcamento_atual,
                    );
                    em_voo.fetch_add(1, Ordering::AcqRel);
                    let resultado = pool.install(|| operacao(idx, &files[idx]));
                    em_voo.fetch_sub(1, Ordering::AcqRel);
                    match resultado {
                        Ok(valor) => {
                            slots
                                .lock()
                                .expect("mutex de slots não deve ser envenenado")[idx] =
                                Some(valor);
                        }
                        Err(erro) => {
                            abortar.store(true, Ordering::Relaxed);
                            let mut guarda = primeiro_erro
                                .lock()
                                .expect("mutex de erro não deve ser envenenado");
                            if guarda.is_none() {
                                *guarda = Some(erro);
                            }
                            break;
                        }
                    }
                }
            });
        }
    });

    if let Some(erro) = primeiro_erro
        .into_inner()
        .expect("mutex de erro não deve ser envenenado")
    {
        return Err(erro);
    }

    Ok(slots
        .into_inner()
        .expect("mutex de slots não deve ser envenenado")
        .into_iter()
        .flatten()
        .collect())
}

#[cfg(test)]
#[path = "tests/sysmem_tests.rs"]
mod sysmem_tests;
