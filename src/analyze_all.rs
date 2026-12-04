use chrono::{Datelike, NaiveDate};
use indicatif::MultiProgress;
use rayon::prelude::*;
use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use crate::{
    AppConfig, BUFFER_CAPACITY, DELIMITER_CHAR, DocsFiscais, EFDError, EFDResult, ExcelExtension,
    Informacoes, ResultExt, TipoDeOperacao, analyze_one_file,
    structures::{analise_dos_creditos, consolidacao_cst},
    write_xlsx,
};

// ============================================================================
// Executar programa
// ============================================================================

pub fn executar_programa(config: &AppConfig, write: &mut dyn Write) -> EFDResult<Vec<DocsFiscais>> {
    // Modo streaming possui planejamento próprio, limitado por RAM e --jobs.
    if config.stream {
        crate::spill::executar_streaming(config, write)?;
        return Ok(Vec::new());
    }

    fs::create_dir_all(&config.output_dir).map_loc(|e| {
        EFDError::DirectoryCreationFailed(config.output_dir.display().to_string(), e)
    })?;

    let planejamento = crate::sysmem::planejar_paralelismo(config, &config.all_files);
    let pool = crate::sysmem::criar_pool_rayon(planejamento.threads_pool, "não-streaming")?;
    log::debug!(
        "Paralelismo não-streaming: {} arquivo(s) simultâneo(s), {} workers Rayon.",
        planejamento.arquivos_simultaneos,
        pool.current_num_threads()
    );

    let (pa_total, all_lines) =
        analyze_all_files(config, write, &pool, planejamento.arquivos_simultaneos)?;
    imprimir_resumo_periodo(&pa_total, write)?;

    let print_table = pa_total.len() > 1;
    let (consolidacao_cst, consolidacao_nat) =
        consolidar_resultados(config, &all_lines, print_table, write, &pool)?;

    // Sem flags de filtro, evita alocar e mover para um segundo Vec<DocsFiscais>.
    let filtered_lines: Vec<DocsFiscais> =
        if !config.excluir_saidas && !config.operacoes_de_creditos {
            all_lines
        } else {
            pool.install(|| {
                all_lines
                    .into_par_iter()
                    .filter(|doc| should_keep_record(doc, config))
                    .collect()
            })
        };

    let path_csv = config.path_csv();
    let path_xlsx = config.path_xlsx();
    if !config.no_excel {
        writeln!(write, "Write Excel xlsx file: {:?}\n", path_xlsx.display())?;
    }
    if config.print_csv {
        writeln!(write, "Write csv file: {:?}\n", path_csv.display())?;
    }

    // Em LowMemory/ConstantMemory, write_xlsx usa apenas 1 thread na maior parte do tempo;
    // executar write_csv (limitado a ~80 MiB de buffer) nos workers ociosos oculta o tempo do CSV.
    let paralelo_xlsx_csv = !config.no_excel
        && config.print_csv
        && config.memory_mode != crate::ExcelMemoryMode::InMemory
        && pool.current_num_threads() >= 2;

    let (res_xlsx, res_csv) = if paralelo_xlsx_csv {
        std::thread::scope(|scope| {
            let handle_csv = scope.spawn(|| {
                let inicio = std::time::Instant::now();
                let res = pool.install(|| write_csv(&path_csv, &filtered_lines));
                log::debug!("Geração CSV: {:?}.", inicio.elapsed());
                res
            });

            let inicio_xlsx = std::time::Instant::now();
            let res_xlsx = pool.install(|| {
                write_xlsx(
                    &path_xlsx,
                    &filtered_lines,
                    &consolidacao_cst,
                    &consolidacao_nat,
                    config.memory_mode,
                )
            });
            log::debug!("Geração XLSX: {:?}.", inicio_xlsx.elapsed());

            let res_csv = handle_csv
                .join()
                .unwrap_or_else(|_| Err(EFDError::Other("falha na thread de escrita CSV".into())));
            (res_xlsx, res_csv)
        })
    } else {
        let inicio_xlsx = std::time::Instant::now();
        let res_xlsx = if config.no_excel {
            Ok(())
        } else {
            pool.install(|| {
                write_xlsx(
                    &path_xlsx,
                    &filtered_lines,
                    &consolidacao_cst,
                    &consolidacao_nat,
                    config.memory_mode,
                )
            })
        };
        if !config.no_excel {
            log::debug!("Geração XLSX: {:?}.", inicio_xlsx.elapsed());
        }

        drop(consolidacao_cst);
        drop(consolidacao_nat);

        let inicio_csv = std::time::Instant::now();
        let res_csv = if config.print_csv {
            pool.install(|| write_csv(&path_csv, &filtered_lines))
        } else {
            Ok(())
        };
        if config.print_csv {
            log::debug!("Geração CSV: {:?}.", inicio_csv.elapsed());
        }
        (res_xlsx, res_csv)
    };

    res_xlsx?;
    res_csv?;
    Ok(filtered_lines)
}

// ============================================================================
// Helpers & Predicados
// ============================================================================

/// Decide se um registro deve ser mantido com base nos argumentos de CLI.
/// Combina a lógica de exclusão de saídas e operações de crédito.
#[inline]
pub(crate) fn should_keep_record(doc: &DocsFiscais, config: &AppConfig) -> bool {
    // Se NÃO for operação de entrada/saída, aprovamos direto (Early Return com TRUE), mantemos DocsFiscais.
    if !doc.operacoes_de_entrada_ou_saida() {
        return true; // Note o "true" (MANTER)
    }

    // Regra 1: Se a flag estiver ativa E for operação de saída, removemos.
    if config.excluir_saidas && doc.tipo_de_operacao == Some(TipoDeOperacao::Saida) {
        return false;
    }

    // Regra 2: Se a flag estiver ativa E a natureza for None, removemos.
    if config.operacoes_de_creditos && doc.natureza_bc.is_none() {
        return false;
    }

    // Se sobreviveu aos filtros, mantém.
    true
}

/// Imprime o resumo do período de apuração total.
/// Otimização: Usa min/max (O(N)) em vez de sort (O(N log N)).
pub(crate) fn imprimir_resumo_periodo(dates: &[NaiveDate], write: &mut dyn Write) -> EFDResult<()> {
    // Só imprime se houver mais de um arquivo/data, conforme lógica original
    if dates.len() <= 1 {
        return Ok(());
    }

    // Encontra min e max em uma única periodossagem (ou duas O(N), muito mais rápido que sort)
    let min_date = dates.iter().min();
    let max_date = dates.iter().max();

    if let (Some(first), Some(last)) = (min_date, max_date) {
        writeln!(
            write,
            "Período de Apuração Total ({} arquivos): {:02}/{} a {:02}/{}\n",
            dates.len(),
            first.month(),
            first.year(),
            last.month(),
            last.year()
        )?;
    }

    Ok(())
}

// ============================================================================
// Analyze all Sped EFD files
// ============================================================================

fn analyze_all_files(
    config: &AppConfig,
    write: &mut dyn Write,
    pool: &rayon::ThreadPool,
    arquivos_simultaneos: usize,
) -> EFDResult<(Vec<NaiveDate>, Vec<DocsFiscais>)> {
    let arquivos_efd: &[PathBuf] = &config.all_files;
    print_arquivos_selecionados(arquivos_efd, write)?;

    // indicatif ProgressBar + rayon
    let total_files_count: usize = arquivos_efd.len();
    let multiprogressbar: MultiProgress = MultiProgress::new();

    // 1. Parsing e Análise limitados por 90% da RAM (LPT) usando todas as threads do pool.
    let inicio_analise = std::time::Instant::now();
    let mut all_info: Vec<Informacoes> = crate::sysmem::processar_arquivos_em_paralelo(
        arquivos_efd,
        pool,
        arquivos_simultaneos,
        |index, arquivo| {
            let info = analyze_one_file(&multiprogressbar, arquivo, index, total_files_count)
                .map_loc(|error| EFDError::AnalyzeFileError {
                    source: Box::new(error),
                    arquivo: arquivo.to_path_buf(),
                })?;
            Ok((!info.all_docs.is_empty()).then_some(info))
        },
    )?
    .into_iter()
    .flatten()
    .collect();
    log::debug!(
        "Análise de {} arquivos: {:?}.",
        total_files_count,
        inicio_analise.elapsed()
    );

    // Raiz textual de 8 caracteres: ordena números e letras sem converter para inteiro.
    pool.install(|| {
        all_info.par_sort_by_key(|info| {
            (
                info.cnpj_base.clone(),
                info.periodo_de_apuracao.year(),
                info.periodo_de_apuracao.month(),
            )
        });
    });

    // Não reservar antecipadamente a capacidade total: all_info ainda mantém as
    // alocações de cada arquivo. O append move os documentos e libera cada origem.
    let (pa_total, mut all_data) = all_info.into_iter().enumerate().try_fold(
        (Vec::with_capacity(total_files_count), Vec::new()),
        |(mut periodos, mut docs), (index, mut info)| -> EFDResult<_> {
            // Escreve o cabeçalho do arquivo atual diretamente no log de saída
            writeln!(
                write,
                "EFD {:02}: {}",
                index + 1,
                info.all_docs[0].arquivo_efd
            )?;
            writeln!(
                write,
                "Período de Apuração: {:02}/{}\n",
                info.periodo_de_apuracao.month(),
                info.periodo_de_apuracao.year()
            )?;

            write.write_all(info.messages.as_bytes())?;

            // Consolidação individual por arquivo
            consolidar_resultados(config, &info.all_docs, true, write, pool)?;

            // Acumula os dados
            periodos.push(info.periodo_de_apuracao);

            // Otimização: 'append' move os elementos do vetor de origem para o destino.
            // Como 'info' será descartado, append é mais eficiente que 'extend'.
            docs.append(&mut info.all_docs);

            Ok((periodos, docs))
        },
    )?;

    // 4. PARALELO: Atualização final (O(N) rápido)
    pool.install(|| update_line_counter(&mut all_data));

    Ok((pa_total, all_data))
}

// ============================================================================
// Funções Auxiliares (Helpers Funcionais)
// ============================================================================

/// Atualizar globalmente o contador de nº das linhas
fn update_line_counter(all_lines: &mut [DocsFiscais]) {
    all_lines
        .par_iter_mut() // rayon: parallel iterator
        .enumerate()
        .for_each(|(j, docs_fiscais)| {
            docs_fiscais.linhas = j + 2;
        });
}

pub(crate) fn print_arquivos_selecionados(
    arquivos: &[PathBuf],
    write: &mut dyn Write,
) -> EFDResult<()> {
    let number_of_files = arquivos.len();

    writeln!(write)?;

    if number_of_files == 1 {
        writeln!(write, "Analisar o arquivo SPED EFD:\n")?;
    } else {
        writeln!(write, "Analisar os {number_of_files} arquivos SPED EFD:\n")?;
    }

    for arquivo in arquivos {
        writeln!(write, "   {}", arquivo.display())?;
    }

    writeln!(write)?;

    Ok(())
}

// Estimativa heurística calibrada na massa grande; não é limite rígido de RSS.
const CONSOLIDATION_EXTRA_RAM_FACTOR: f64 = 1.0;

fn decidir_consolidacao_paralela(
    ram: Option<crate::sysmem::RamDoSistema>,
    ram_disponivel_inicial: u64,
    bytes_entrada: Option<u64>,
    workers: usize,
) -> Option<(bool, u64, u64, u64, u64)> {
    let ram = ram?;
    let bytes_entrada = bytes_entrada?;
    let disponivel = ram.disponivel.min(ram_disponivel_inicial).min(ram.total);
    let orcamento = (disponivel as f64 * crate::sysmem::FRACAO_MAX_RAM_DISPONIVEL) as u64;
    let estimativa_extra = (bytes_entrada as f64 * CONSOLIDATION_EXTRA_RAM_FACTOR).ceil() as u64;
    let paralelo = workers >= 2 && bytes_entrada > 0 && estimativa_extra <= orcamento;

    Some((
        paralelo,
        bytes_entrada,
        disponivel,
        orcamento,
        estimativa_extra,
    ))
}

fn consolidar_resultados(
    config: &AppConfig,
    database: &[DocsFiscais],
    print_table: bool,
    write: &mut dyn Write,
    pool: &rayon::ThreadPool,
) -> EFDResult<(
    Vec<consolidacao_cst::ConsolidacaoCST>,
    Vec<analise_dos_creditos::AnaliseDosCreditos>,
)> {
    let workers = pool.current_num_threads();
    let bytes_entrada = config.all_files.iter().try_fold(0_u64, |total, path| {
        total.checked_add(fs::metadata(path).ok()?.len())
    });
    let decisao = decidir_consolidacao_paralela(
        crate::sysmem::ram_do_sistema(),
        config.max_ram_bytes,
        bytes_entrada,
        workers,
    );
    let (paralelo, bytes, disponivel, orcamento, estimativa) =
        decisao.unwrap_or((false, 0, 0, 0, 0));
    const MIB: u64 = 1024 * 1024;

    log::debug!(
        "consolidação: estratégia={}, workers={}, entrada={} MiB, RAM disponível={} MiB, orçamento={} MiB, estimativa adicional={} MiB.",
        if paralelo { "paralela" } else { "sequencial" },
        workers,
        bytes / MIB,
        disponivel / MIB,
        orcamento / MIB,
        estimativa / MIB,
    );

    let (cst_result, nat_result) = if paralelo {
        pool.install(|| {
            rayon::join(
                || consolidacao_cst::consolidar_operacoes_por_cst(database),
                || analise_dos_creditos::consolidar_natureza_da_base_de_calculo(config, database),
            )
        })
    } else {
        let cst = pool.install(|| consolidacao_cst::consolidar_operacoes_por_cst(database));
        let nat = pool.install(|| {
            analise_dos_creditos::consolidar_natureza_da_base_de_calculo(config, database)
        });
        (cst, nat)
    };

    let (tabela_cst, consolidacao_cst) = cst_result?;
    let (tabela_nat, tabela_rb, consolidacao_nat) = nat_result?;

    if print_table {
        escrever_tabelas(write, tabela_rb, tabela_cst, tabela_nat)?;
    }

    Ok((consolidacao_cst, consolidacao_nat))
}

/// Imprime as tabelas de consolidação (Receita Bruta, CST e Natureza).
pub(crate) fn escrever_tabelas(
    write: &mut dyn Write,
    tabela_rb: Option<String>,
    tabela_cst: Option<String>,
    tabela_nat: Option<String>,
) -> EFDResult<()> {
    if let Some(tabela) = tabela_rb {
        let title =
            "Receita Bruta Apurada e Segregada Conforme CST para Fins de Rateio dos Créditos";
        writeln!(write, "{title}")?;
        writeln!(write, "{tabela}\n")?;
    }

    if let Some(tabela) = tabela_cst {
        let title = "REGISTROS FISCAIS - CONSOLIDAÇÃO DAS OPERAÇÕES POR CST:";
        writeln!(write, "{title}")?;
        writeln!(write, "{tabela}\n")?;
    }

    if let Some(tabela) = tabela_nat {
        let title = "Natureza da Base de Cálculo dos Créditos - CONSOLIDAÇÃO DAS OPERAÇÕES por Tipo de Crédito, CST e Alíquotas das Contribuições:";
        writeln!(write, "{title}")?;
        writeln!(write, "{tabela}\n")?;
    }

    Ok(())
}

fn formatar_chunk_csv(chunk: &[DocsFiscais]) -> EFDResult<Vec<u8>> {
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(DELIMITER_CHAR as u8)
        .has_headers(false)
        .quote_style(csv::QuoteStyle::NonNumeric)
        .from_writer(Vec::with_capacity(chunk.len() * 512));

    let mut record = csv::StringRecord::new();
    let mut buf = String::with_capacity(128);
    for doc in chunk {
        doc.preencher_registro_csv(&mut record, &mut buf);
        wtr.write_record(&record)?;
    }

    wtr.into_inner().map_err(|e| EFDError::Io(e.into_error()))
}

/// Imprimir CSV com formatação paralela em ondas (~80 MiB de buffer máx.) e IO bufferizado.
pub(crate) fn write_csv(path_csv: &Path, data: &[DocsFiscais]) -> EFDResult<()> {
    const CSV_CHUNK_ROWS: usize = 4_096;
    const CSV_WAVE_ROWS: usize = 131_072;

    let file = File::create(path_csv).map_loc(|e| EFDError::InOut {
        source: e,
        path: path_csv.to_path_buf(),
    })?;

    let mut writer = BufWriter::with_capacity(BUFFER_CAPACITY, file);

    let mut header_wtr = csv::WriterBuilder::new()
        .delimiter(DELIMITER_CHAR as u8)
        .has_headers(true)
        .quote_style(csv::QuoteStyle::NonNumeric)
        .from_writer(&mut writer);
    let header_names = DocsFiscais::header_record();
    header_wtr.write_record(&header_names)?;

    if data.len() < CSV_CHUNK_ROWS * 2 {
        let mut record = csv::StringRecord::new();
        let mut buf = String::with_capacity(128);
        for doc in data {
            doc.preencher_registro_csv(&mut record, &mut buf);
            header_wtr.write_record(&record)?;
        }
        header_wtr.flush()?;
        return Ok(());
    }

    header_wtr.flush()?;
    drop(header_wtr);

    for wave in data.chunks(CSV_WAVE_ROWS) {
        let buffers = wave
            .par_chunks(CSV_CHUNK_ROWS)
            .map(formatar_chunk_csv)
            .collect::<EFDResult<Vec<Vec<u8>>>>()?;

        for chunk_bytes in buffers {
            writer.write_all(&chunk_bytes)?;
        }
    }

    writer.flush()?;
    Ok(())
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//
//
// cargo test -- --help
// cargo test -- --nocapture
// cargo test -- --show-output

/// Run tests with:
/// cargo test -- --show-output analyze_all
#[cfg(test)]
#[path = "tests/analyze_all_tests.rs"]
mod analyze_all_tests;

#[cfg(test)]
#[path = "tests/adaptive_consolidation_tests.rs"]
mod adaptive_consolidation_tests;
