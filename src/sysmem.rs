//! RAM do sistema e planejamento ótimo de paralelismo (máx. 90% da RAM disponível).
//!
//! Toda a dependência de `sysinfo` e a decisão unificada de quantos arquivos EFD
//! processar em paralelo ficam centralizadas neste arquivo (Deep DRY).
//!
//! Política de RAM (única constante de limite):
//! `FRACAO_MAX_RAM_DISPONIVEL` — reserva = total × (1 − fração); sob pressão quando
//! `available < reserva`. Sem estimativa por tamanho de arquivo e sem fator multiplicativo.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex,
        atomic::{AtomicUsize, Ordering},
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
///
/// Única autoridade de limite de RAM do projeto. A reserva implícita é
/// `total × (1 − FRACAO_MAX_RAM_DISPONIVEL)` (10% da RAM total).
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
    /// Nº máximo de arquivos EFD analisados ao mesmo tempo (teto CPU/`--jobs`).
    /// A admissão efetiva ainda obedece à pressão de RAM em tempo de execução.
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
#[allow(dead_code)]
fn orcamento_atual() -> u64 {
    limitar_ram(orcamento_bruto(ram_do_sistema()))
}

/// Sob pressão quando a RAM disponível cai abaixo da reserva implícita:
/// `total × (1 − FRACAO_MAX_RAM_DISPONIVEL)`.
///
/// Única regra de pressão; não há piso absoluto adicional.
fn sob_pressao_ram() -> bool {
    match ram_do_sistema() {
        Some(ram) if ram.total > 0 => {
            let reserva = ((ram.total as f64) * (1.0 - FRACAO_MAX_RAM_DISPONIVEL)).ceil() as u64;
            ram.disponivel < reserva
        }
        // Sem detecção: não bloqueia por RAM (o teto de arquivos simultâneos
        // continua limitado por CPU/`--jobs`).
        _ => false,
    }
}

struct EstadoAdmissao {
    em_voo: usize,
    abortar: bool,
}

/// Portão de admissão por RAM: serializa a checagem de orçamento com o incremento
/// de `em_voo` (evita corrida TOCTOU) e acorda threads em espera imediatamente
/// ao concluir um arquivo ou abortar por erro.
struct PortaoRam {
    estado: Mutex<EstadoAdmissao>,
    condvar: Condvar,
}

struct GuardaEmVoo<'a> {
    portao: &'a PortaoRam,
}

impl Drop for GuardaEmVoo<'_> {
    fn drop(&mut self) {
        let mut estado = self
            .portao
            .estado
            .lock()
            .expect("mutex de admissão não deve ser envenenado");
        estado.em_voo = estado.em_voo.saturating_sub(1);
        self.portao.condvar.notify_all();
    }
}

impl PortaoRam {
    fn new() -> Self {
        Self {
            estado: Mutex::new(EstadoAdmissao {
                em_voo: 0,
                abortar: false,
            }),
            condvar: Condvar::new(),
        }
    }

    fn esta_abortado(&self) -> bool {
        self.estado
            .lock()
            .expect("mutex de admissão não deve ser envenenado")
            .abortar
    }

    fn abortar(&self) {
        let mut estado = self
            .estado
            .lock()
            .expect("mutex de admissão não deve ser envenenado");
        estado.abortar = true;
        self.condvar.notify_all();
    }

    /// Aguarda enquanto houver arquivos em voo e a RAM estiver sob pressão
    /// (`available < total × (1 − FRACAO_MAX_RAM_DISPONIVEL)`).
    /// Com `em_voo == 0` admite sempre (progresso garantido).
    fn tentar_admitir(&self) -> Option<GuardaEmVoo<'_>> {
        let mut estado = self
            .estado
            .lock()
            .expect("mutex de admissão não deve ser envenenado");

        while !estado.abortar && estado.em_voo > 0 && sob_pressao_ram() {
            let (guard, _) = self
                .condvar
                .wait_timeout(estado, Duration::from_millis(200))
                .expect("mutex de admissão não deve ser envenenado");
            estado = guard;
        }

        if estado.abortar {
            return None;
        }

        estado.em_voo += 1;
        Some(GuardaEmVoo { portao: self })
    }
}

pub(crate) fn tamanho_do_arquivo(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Decide o nº de threads do pool Rayon e o teto de arquivos simultâneos.
///
/// O teto de arquivos é `min(n_arquivos, threads_pool)` — limitado por CPU/`--jobs`.
/// A admissão efetiva em tempo de execução ainda respeita a pressão de RAM
/// (`FRACAO_MAX_RAM_DISPONIVEL`), sem estimativa por tamanho de arquivo.
pub fn planejar_paralelismo(config: &AppConfig, files: &[PathBuf]) -> PlanejamentoParalelo {
    let threads_pool = config
        .jobs
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |n| n.get()))
        .max(1);

    let arquivos_simultaneos = files.len().min(threads_pool).max(1);

    if let Some(ram) = ram_do_sistema() {
        log::debug!(
            "RAM: total {}, disponível {}; reserva implícita {} (1 − {:.0}%). \
             Paralelismo: {} arquivo(s) simultâneo(s) (teto CPU/jobs), {} threads Rayon.",
            formatar_bytes(ram.total),
            formatar_bytes(ram.disponivel),
            formatar_bytes(((ram.total as f64) * (1.0 - FRACAO_MAX_RAM_DISPONIVEL)).ceil() as u64),
            FRACAO_MAX_RAM_DISPONIVEL * 100.0,
            arquivos_simultaneos,
            threads_pool
        );
    } else {
        log::debug!(
            "Paralelismo: {} arquivo(s) simultâneo(s), {} threads Rayon \
             (RAM não detectada; admissão sem bloqueio por pressão).",
            arquivos_simultaneos,
            threads_pool
        );
    }

    PlanejamentoParalelo {
        threads_pool,
        arquivos_simultaneos,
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
/// Cada arquivo só é admitido quando não há pressão de RAM
/// (`available >= total × (1 − FRACAO_MAX_RAM_DISPONIVEL)`), reavaliada em tempo de
/// execução. Com zero arquivos em voo a admissão é imediata (progresso garantido).
pub fn processar_arquivos_em_paralelo<T, F>(
    files: &[PathBuf],
    pool: &rayon::ThreadPool,
    arquivos_simultaneos: usize,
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
    let portao = PortaoRam::new();
    let primeiro_erro: Mutex<Option<EFDError>> = Mutex::new(None);

    thread::scope(|scope| {
        for _ in 0..workers_arquivo {
            scope.spawn(|| {
                while !portao.esta_abortado() {
                    let pos = proximo.fetch_add(1, Ordering::Relaxed);
                    let Some(&idx) = ordem.get(pos) else {
                        break;
                    };
                    // Admissão atômica por pressão de RAM real.
                    let Some(em_voo) = portao.tentar_admitir() else {
                        break;
                    };
                    let resultado = pool.install(|| operacao(idx, &files[idx]));
                    drop(em_voo);
                    match resultado {
                        Ok(valor) => {
                            slots
                                .lock()
                                .expect("mutex de slots não deve ser envenenado")[idx] =
                                Some(valor);
                        }
                        Err(erro) => {
                            portao.abortar();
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
