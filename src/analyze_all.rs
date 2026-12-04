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
mod tests_analyze_all {
    use super::*;
    use crate::OUTPUT_DIRECTORY;
    use claudiofsr_lib::{blake3_hash, my_print};
    use rust_decimal_macros::dec;

    // cargo test -- --help
    // cargo test -- --nocapture
    // cargo test -- --show-output test_executar_programa

    #[test]
    fn test_executar_programa() -> EFDResult<()> {
        let filename: &str = "examples/efd_data_random";
        let arquivo: PathBuf = PathBuf::from(filename);

        let mut write_buffer: Vec<u8> = vec![];

        let config = AppConfig {
            app_name: "efd_contribuicoes".to_string(),
            all_files: vec![arquivo.clone()],
            print_csv: true,
            ..Default::default()
        };

        let all_lines: Vec<DocsFiscais> = executar_programa(&config, &mut write_buffer)?;

        // Imprimir todos os registros.
        // println!("all_lines:\n{all_lines:#?}");

        // Imprimir os primeiros 5 registros de cada bloco.
        // chunk_by agrupa elementos consecutivos que satisfazem a condição.
        all_lines
            .chunk_by(|a, b| {
                // Otimização: comparar o primeiro byte é mais rápido que chars().next()
                a.registro.as_bytes().first() == b.registro.as_bytes().first()
            })
            .for_each(|chunk| {
                // Como o chunk não é vazio, pegamos o caractere do primeiro item
                let bloco = chunk[0].bloco();

                println!("=== Bloco {bloco} ===");

                // Esta parte interna é a forma mais idiomática de limitar os itens
                chunk
                    .iter()
                    .take(5)
                    .enumerate()
                    .for_each(|(i, doc)| println!("  {}. {:#?}", i + 1, doc));

                if chunk.len() > 5 {
                    println!("  ... e mais {} registros", chunk.len() - 5);
                }
            });

        let output_name = [&config.app_name, "-output.txt"].concat();
        let output_file: PathBuf = PathBuf::from(output_name);

        my_print(&write_buffer, &output_file)?;

        let csv_file: PathBuf = [
            OUTPUT_DIRECTORY,
            "Info do Contribuinte EFD Contribuicoes.csv",
        ]
        .iter()
        .collect();

        let arq_file_hash = blake3_hash(&arquivo)?;
        let csv_text = std::fs::read_to_string(&csv_file)?;

        assert_eq!(all_lines[0].descr_item, "MANTER DE 50ºC À 90ºC".into());
        assert_eq!(
            all_lines[1].descr_item,
            "“ASPAS”, SÍMBOLO EUROPEU (€) E TRAÇOS FANTASIA (– E —)".into()
        );
        assert_eq!(all_lines[22].num_linha_efd, Some(121));
        assert_eq!(all_lines[22].registro, "C170".into());
        assert_eq!(
            all_lines[22].chave_doc,
            "74-3014-23.125.825/8364-49-12-016-867.204.387-416.648.086-8".into()
        );
        assert!(all_lines[22].valor_item.is_some_and(|v| v == dec!(27256.0)));
        assert_eq!(all_lines[45].num_linha_efd, Some(193));
        assert!(all_lines[45].valor_item.is_some_and(|v| v == dec!(58051.0)));
        assert_eq!(
            "2612118ea298d2365a30808e9e2227a7c210d9e91e6580ec3efc6ef875ca35c7",
            arq_file_hash
        );
        assert!(csv_text.contains("MANTER DE 50ºC À 90ºC"));
        assert!(csv_text.contains("“ASPAS”, SÍMBOLO EUROPEU (€) E TRAÇOS FANTASIA (– E —)"));
        assert!(csv_text.contains("27256"));

        Ok(())
    }

    #[test]
    fn write_csv_paralelo_em_ondas_produz_saida_identica_ao_sequencial() -> EFDResult<()> {
        use std::sync::Arc;
        let base = std::env::temp_dir().join(format!("efd_csv_wave_{}", std::process::id()));
        std::fs::create_dir_all(&base)?;

        let docs: Vec<DocsFiscais> = (0..10_000)
            .map(|i| DocsFiscais {
                linhas: i + 2,
                arquivo_efd: Arc::from("ficticio.txt"),
                estabelecimento_cnpj: Arc::from("00.000.000/0001-91"),
                estabelecimento_nome: Arc::from("EMPRESA FICTICIA"),
                descr_item: Arc::from(format!("ITEM {i} COM | PIPE")),
                valor_item: Some(dec!(123.45)),
                valor_iss: Some(rust_decimal::Decimal::ZERO),
                ..Default::default()
            })
            .collect();

        let path_paralelo = base.join("paralelo.csv");
        write_csv(&path_paralelo, &docs)?;

        let path_seq = base.join("sequencial.csv");
        {
            let file = File::create(&path_seq)?;
            let mut wtr = csv::WriterBuilder::new()
                .delimiter(DELIMITER_CHAR as u8)
                .has_headers(true)
                .quote_style(csv::QuoteStyle::NonNumeric)
                .from_writer(BufWriter::new(file));
            wtr.write_record(&DocsFiscais::header_record())?;
            for doc in &docs {
                wtr.write_record(doc.get_values())?;
            }
            wtr.flush()?;
        }

        let bytes_par = std::fs::read(&path_paralelo)?;
        let bytes_seq = std::fs::read(&path_seq)?;
        let _ = std::fs::remove_dir_all(&base);

        assert_eq!(bytes_par, bytes_seq);
        Ok(())
    }
}

#[cfg(test)]
mod tests_adaptive_consolidation {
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
}
