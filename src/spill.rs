//! Modo streaming (`--stream`): processa um número ilimitado de arquivos EFD
//! com memória limitada.
//!
//! MAP (paralelo): para cada arquivo -> análise -> CSV de detalhe (`-p`) ->
//! acumuladores (somas por chave) -> temporário `.agg` em `novo/spill` -> descarta tudo.
//!
//! REDUCE: funde os acumuladores, aplica as etapas derivadas (`finalizar_*`)
//! e escreve tabelas/Excel de consolidação (único por padrão, ou por CNPJ base
//! se exceder a RAM disponível).
//!
//! Formato do `.agg`: linha 1 = cabeçalho JSON (curto); linha 2 = corpo JSON.
//! As chaves de consolidação (`Keys` e `Chaves`) serializam sem perda diretamente.

use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use chrono::{Datelike, NaiveDate};
use indicatif::MultiProgress;
use serde::{Deserialize, Serialize};

use crate::{
    AppConfig, BUFFER_CAPACITY, DELIMITER_CHAR, DocsFiscais, EFDError, EFDResult, ExcelExtension,
    ResultExt,
    analyze_all::{
        escrever_cabecalho, escrever_tabelas, finalizar_consolidacao, imprimir_resumo_periodo,
        print_arquivos_selecionados, should_keep_record, write_csv,
    },
    analyze_one_file,
    structures::{
        analise_dos_creditos::{AcumuladoNatureza, Chaves, Rateio, Valores, acumular_natureza},
        consolidacao_cst::{AcumuladoCST, Keys, Values, acumular_cst, mesclar_cst},
    },
    sysmem::{
        PlanejamentoParalelo, criar_pool_rayon, formatar_bytes, orcamento_utilizavel,
        planejar_paralelismo, processar_arquivos_em_paralelo, tamanho_do_arquivo,
    },
    write_xlsx, write_xlsx_com_progresso,
};

// ============================================================================
// Formato dos checkpoints
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CabecalhoShard {
    cnpj_base: String,
    ano: i32,
    mes: u32,
    /// Nº de documentos fiscais extraídos ANTES do filtro de saída (0 = ignorado).
    documentos: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct CorpoShard {
    arquivo: String,
    mensagens: String,
    cst: Vec<(Keys, Values)>,
    nat: NatShard,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct NatShard {
    base: Vec<(Chaves, Valores)>,
    rateio: Vec<(Chaves, Rateio)>,
    ajustes: Vec<(Chaves, Valores)>,
    descontos: Vec<(Chaves, Valores)>,
}

/// Coleta o acumulador em ordem determinística de chave: o `.agg` precisa ser
/// byte a byte estável entre execuções, para auditoria por b3sum.
fn ordenar_por_chave<K: Ord, V>(mapa: HashMap<K, V>) -> Vec<(K, V)> {
    let mut itens: Vec<(K, V)> = mapa.into_iter().collect();
    itens.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    itens
}

impl From<AcumuladoNatureza> for NatShard {
    fn from(a: AcumuladoNatureza) -> Self {
        Self {
            base: ordenar_por_chave(a.base),
            rateio: ordenar_por_chave(a.rateio),
            ajustes: ordenar_por_chave(a.ajustes),
            descontos: ordenar_por_chave(a.descontos),
        }
    }
}

impl From<NatShard> for AcumuladoNatureza {
    fn from(s: NatShard) -> Self {
        Self {
            base: s.base.into_iter().collect(),
            rateio: s.rateio.into_iter().collect(),
            ajustes: s.ajustes.into_iter().collect(),
            descontos: s.descontos.into_iter().collect(),
        }
    }
}

// ============================================================================
// Arquivos auxiliares (checkpoint, nomes)
// ============================================================================

fn invalid_data<E: std::error::Error + Send + Sync + 'static>(e: E) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

fn com_caminho(e: io::Error, path: &Path) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

/// Nome-base estável do checkpoint: `<nome do arquivo>-<8 hex do hash do caminho>`.
fn nome_base(arquivo: &Path) -> String {
    let stem = arquivo
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "efd".to_string());
    let hash = blake3::hash(arquivo.to_string_lossy().as_bytes()).to_hex();
    format!("{stem}-{}", &hash.as_str()[..8])
}

struct CaminhosShard {
    agg: PathBuf,
    csv: PathBuf,
    xlsx: PathBuf,
}

fn caminhos_do_shard(spill_dir: &Path, arquivo: &Path) -> CaminhosShard {
    let base = nome_base(arquivo);
    CaminhosShard {
        agg: spill_dir.join(format!("{base}.agg")),
        csv: spill_dir.join(format!("{base}.csv")),
        xlsx: spill_dir.join(format!("{base}.xlsx")),
    }
}

fn ler_cabecalho(path: &Path) -> Option<CabecalhoShard> {
    let file = File::open(path).ok()?;
    let mut linha = String::new();
    BufReader::new(file).read_line(&mut linha).ok()?;
    serde_json::from_str(linha.trim_end()).ok()
}

fn ler_corpo(path: &Path) -> io::Result<CorpoShard> {
    let file = File::open(path).map_err(|e| com_caminho(e, path))?;
    let mut leitor = BufReader::new(file);
    let mut cabecalho = String::new();
    leitor.read_line(&mut cabecalho)?;
    serde_json::from_reader(leitor).map_err(|e| com_caminho(invalid_data(e), path))
}

/// Escrita atômica: grava em `.tmp` e renomeia (o `.agg` é o marcador de "concluído").
fn gravar_shard(path: &Path, cab: &CabecalhoShard, corpo: &CorpoShard) -> io::Result<()> {
    let tmp = path.with_extension("agg.tmp");
    {
        let mut w = BufWriter::new(File::create(&tmp).map_err(|e| com_caminho(e, &tmp))?);
        serde_json::to_writer(&mut w, cab).map_err(invalid_data)?;
        w.write_all(b"\n")?;
        serde_json::to_writer(&mut w, corpo).map_err(invalid_data)?;
        w.write_all(b"\n")?;
        w.flush()?;
    }
    fs::rename(&tmp, path)
}

fn limpar_spill(dir: &Path) -> io::Result<()> {
    for entrada in fs::read_dir(dir)? {
        let path = entrada?.path();
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if path.is_file() && matches!(ext, "agg" | "csv" | "xlsx" | "tmp") {
            fs::remove_file(path)?;
        }
    }
    Ok(())
}

// ============================================================================
// Planejamento delegado a crate::sysmem (90% RAM + pool CPU completo)
// ============================================================================

// ============================================================================
// MAP: um arquivo
// ============================================================================

fn processar_arquivo(
    config: &AppConfig,
    spill_dir: &Path,
    multi: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<()> {
    let paths = caminhos_do_shard(spill_dir, arquivo);

    let mut info = match analyze_one_file(multi, arquivo, index, total) {
        Ok(info) => info,
        Err(error) => {
            return Err(EFDError::AnalyzeFileError {
                source: Box::new(error),
                arquivo: arquivo.to_path_buf(),
            })
            .loc();
        }
    };

    let documentos = info.all_docs.len();

    // Numeração local ao arquivo; `concatenar_csv_global` a desloca para a numeração global.
    for (j, doc) in info.all_docs.iter_mut().enumerate() {
        doc.linhas = j + 2;
    }

    // Acumuladores sobre TODAS as linhas (o filtro de saída vem depois).
    let cst = acumular_cst(&info.all_docs);
    let nat = acumular_natureza(&info.all_docs);

    if documentos > 0 && (config.print_csv || config.xlsx_mensal) {
        let consolidacao_mensal = if config.xlsx_mensal {
            let consolidacao = finalizar_consolidacao(config, cst.clone(), nat.clone())?;
            Some((consolidacao.cst, consolidacao.nat))
        } else {
            None
        };

        info.all_docs.retain(|doc| should_keep_record(doc, config));

        if config.print_csv {
            let tmp = paths.csv.with_extension("csv.tmp");
            write_csv(&tmp, &info.all_docs)?;
            fs::rename(&tmp, &paths.csv)?;
        }

        if let Some((consolidacao_cst, consolidacao_nat)) = consolidacao_mensal {
            let tmp = paths.xlsx.with_extension("xlsx.tmp");
            write_xlsx_com_progresso(
                &tmp,
                &info.all_docs,
                &consolidacao_cst,
                &consolidacao_nat,
                config.memory_mode,
                multi,
            )?;
            fs::rename(&tmp, &paths.xlsx)?;
        }
    }

    let cab = CabecalhoShard {
        cnpj_base: info.cnpj_base.to_string(),
        ano: info.periodo_de_apuracao.year(),
        mes: info.periodo_de_apuracao.month(),
        documentos,
    };

    let corpo = CorpoShard {
        arquivo: arquivo.display().to_string(),
        mensagens: info.messages,
        cst: ordenar_por_chave(cst),
        nat: NatShard::from(nat),
    };

    gravar_shard(&paths.agg, &cab, &corpo)?;
    Ok(())
}

fn mapear(
    config: &AppConfig,
    spill_dir: &Path,
    files: &[PathBuf],
    planejamento: PlanejamentoParalelo,
) -> EFDResult<()> {
    let total = files.len();
    let multi = MultiProgress::new();
    let pool = criar_pool_rayon(planejamento.threads_pool, "streaming")?;

    let inicio = Instant::now();
    processar_arquivos_em_paralelo(
        files,
        &pool,
        planejamento.arquivos_simultaneos,
        config.mem_factor,
        |index, arquivo| processar_arquivo(config, spill_dir, &multi, arquivo, index, total),
    )?;
    log::debug!(
        "MAP streaming: {} arquivos, {} simultâneo(s), {} threads Rayon, {:?}.",
        files.len(),
        planejamento.arquivos_simultaneos,
        planejamento.threads_pool,
        inicio.elapsed()
    );
    Ok(())
}

// ============================================================================
// REDUCE: por CNPJ base
// ============================================================================

struct ItemShard {
    index: usize,
    cab: CabecalhoShard,
    agg: PathBuf,
    csv: PathBuf,
}

fn numero_de_linha(campo: &[u8]) -> io::Result<usize> {
    std::str::from_utf8(campo)
        .ok()
        .and_then(|texto| texto.parse::<usize>().ok())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "valor inválido na coluna \"Linhas\": {:?}",
                    String::from_utf8_lossy(campo)
                ),
            )
        })
}

/// CSV final único, BYTE A BYTE igual ao do modo global original:
/// * mesma ordem das linhas: (cnpj, ano, mês, ordem dos arquivos);
/// * mesmo formato (delimitador, aspas `NonNumeric`, cabeçalho);
/// * coluna "Linhas" renumerada globalmente: cada arquivo é deslocado pelo nº de
///   documentos (ANTES do filtro de saída) dos arquivos anteriores, como em
///   `update_line_counter` (as linhas filtradas deixam "buracos" na numeração).
///
/// `itens` deve estar na ordem global. É erro faltar o CSV de algum arquivo.
fn concatenar_csv_global(destino: &Path, itens: &[&ItemShard]) -> EFDResult<()> {
    let cabecalho = DocsFiscais::header_record();

    let col_linhas = cabecalho
        .iter()
        .position(|nome| nome == "Linhas")
        .map_loc(|_| EFDError::Other("coluna \"Linhas\" ausente no cabeçalho".into()))?;

    let arquivo = File::create(destino).map_err(|e| com_caminho(e, destino))?;
    let buffer = BufWriter::with_capacity(BUFFER_CAPACITY, arquivo);

    // Mesmas opções de `write_csv` (analyze_all.rs).
    let mut saida = csv::WriterBuilder::new()
        .delimiter(DELIMITER_CHAR as u8)
        .has_headers(true)
        .quote_style(csv::QuoteStyle::NonNumeric)
        .from_writer(buffer);

    saida.write_record(&cabecalho)?;

    let mut deslocamento: usize = 0;
    let mut registro = csv::ByteRecord::new();
    let mut novo = csv::ByteRecord::new();
    let mut linha_buf = String::with_capacity(16);

    for item in itens {
        let arquivo = File::open(&item.csv).map_err(|e| com_caminho(e, &item.csv))?;

        // has_headers(true): o cabeçalho de cada CSV por arquivo é descartado.
        let mut leitor = csv::ReaderBuilder::new()
            .delimiter(DELIMITER_CHAR as u8)
            .has_headers(true)
            .from_reader(BufReader::with_capacity(BUFFER_CAPACITY, arquivo));

        while leitor.read_byte_record(&mut registro)? {
            novo.clear();
            for (i, campo) in registro.iter().enumerate() {
                if i == col_linhas {
                    let global = numero_de_linha(campo)? + deslocamento;
                    linha_buf.clear();
                    let _ = std::fmt::Write::write_fmt(&mut linha_buf, format_args!("{global}"));
                    novo.push_field(linha_buf.as_bytes());
                } else {
                    novo.push_field(campo);
                }
            }
            saida.write_byte_record(&novo)?;
        }

        deslocamento += item.cab.documentos;
    }

    saida.flush()?;
    Ok(())
}

/// Estimativa HEURÍSTICA: RAM ~ tamanho dos .agg (JSON) x fator. O JSON repete
/// nomes de campos e grava decimais como texto (maior que a RAM por chave), mas
/// `finalizar_*` cria vários mapas derivados e tabelas de texto. Calibre no 1º lote.
const AGG_RAM_FACTOR: f64 = 6.0;

/// Funde os checkpoints de `itens` (já na ordem global), finaliza a consolidação
/// e escreve Excel em `dir_saida`. O texto enviado a `write` reproduz o do modo
/// normal: por arquivo (cabeçalho, mensagens e tabelas), resumo do período e,
/// com mais de um arquivo, as tabelas globais.
fn consolidar_itens(
    config: &AppConfig,
    itens: &[&ItemShard],
    dir_saida: &Path,
    write: &mut dyn Write,
) -> EFDResult<()> {
    let mut cst: AcumuladoCST = HashMap::new();
    let mut nat = AcumuladoNatureza::default();
    let mut periodos: Vec<NaiveDate> = Vec::with_capacity(itens.len());

    for (n, item) in itens.iter().enumerate() {
        let corpo = ler_corpo(&item.agg)?;

        escrever_cabecalho(
            write,
            n + 1,
            &corpo.arquivo,
            item.cab.mes,
            item.cab.ano,
            &corpo.mensagens,
        )?;

        let cst_arquivo: AcumuladoCST = corpo.cst.into_iter().collect();
        let nat_arquivo: AcumuladoNatureza = corpo.nat.into();

        // Consolidação individual por arquivo (sempre impressa, como no modo normal).
        let consolidacao =
            finalizar_consolidacao(config, cst_arquivo.clone(), nat_arquivo.clone())?;
        escrever_tabelas(write, &consolidacao)?;

        mesclar_cst(&mut cst, cst_arquivo);
        nat.mesclar(nat_arquivo);

        if let Some(data) = NaiveDate::from_ymd_opt(item.cab.ano, item.cab.mes, 1) {
            periodos.push(data);
        }
    }

    imprimir_resumo_periodo(&periodos, write)?;

    let consolidacao = finalizar_consolidacao(config, cst, nat)?;

    // Tabelas globais somente com mais de um arquivo (como no modo normal).
    if itens.len() > 1 {
        escrever_tabelas(write, &consolidacao)?;
    }

    fs::create_dir_all(dir_saida)?;

    if !config.no_excel {
        let path_xlsx = dir_saida.join(&config.base_name).with_extension("xlsx");
        writeln!(write, "Write Excel xlsx file: {:?}\n", path_xlsx.display())?;

        // Somente as abas de consolidação: o detalhe fica nos CSV por arquivo.
        write_xlsx(
            &path_xlsx,
            &[],
            &consolidacao.cst,
            &consolidacao.nat,
            config.memory_mode,
        )?;
    }

    Ok(())
}

/// Checagem definitiva (exata nos .agg, heurística no fator): decide entre
/// consolidação global única ou fallback automático por CNPJ base.
fn cabe_no_orcamento_global(config: &AppConfig, itens: &[&ItemShard]) -> bool {
    let bytes_agg: u64 = itens.iter().map(|i| tamanho_do_arquivo(&i.agg)).sum();
    let estimado = (bytes_agg as f64 * AGG_RAM_FACTOR) as u64;
    let orcamento = orcamento_utilizavel(config);

    log::debug!(
        "Consolidação global: {} checkpoints ({} em disco); RAM estimada {}; \
         orçamento {} (estimativa heurística, fator {AGG_RAM_FACTOR}).",
        itens.len(),
        formatar_bytes(bytes_agg),
        formatar_bytes(estimado),
        formatar_bytes(orcamento)
    );

    if estimado > orcamento {
        log::warn!(
            "RAM estimada para consolidação global ({}) excede o orçamento ({}): \
             gerando um Excel por CNPJ base (fallback automático).",
            formatar_bytes(estimado),
            formatar_bytes(orcamento)
        );
        return false;
    }

    true
}

fn consolidar_por_cnpj(
    config: &AppConfig,
    spill_dir: &Path,
    files: &[PathBuf],
    write: &mut dyn Write,
) -> EFDResult<()> {
    // 1. Agrupar temporários por CNPJ base (lê só a 1a linha de cada .agg).
    let mut grupos: BTreeMap<String, Vec<ItemShard>> = BTreeMap::new();

    for (index, arquivo) in files.iter().enumerate() {
        let paths = caminhos_do_shard(spill_dir, arquivo);
        let Some(cab) = ler_cabecalho(&paths.agg) else {
            log::warn!("Sem arquivo temporário para {}", arquivo.display());
            continue;
        };
        if cab.documentos == 0 {
            continue;
        }
        grupos
            .entry(cab.cnpj_base.clone())
            .or_default()
            .push(ItemShard {
                index,
                cab,
                agg: paths.agg,
                csv: paths.csv,
            });
    }

    // Mesma ordem do modo global: (cnpj, ano, mês), estável pela ordem dos arquivos.
    for itens in grupos.values_mut() {
        itens.sort_by_key(|i| (i.cab.ano, i.cab.mes, i.index));
    }

    let total_grupos = grupos.len();
    let todos: Vec<&ItemShard> = grupos.values().flatten().collect();

    if cabe_no_orcamento_global(config, &todos) {
        // 2a. Padrão: uma única consolidação (idêntica ao modo global original).
        consolidar_itens(config, &todos, &config.output_dir, write)?;
    } else {
        // 2b. Fallback por falta de RAM: um CNPJ por vez (O(chaves de um CNPJ)).
        for (cnpj, itens) in &grupos {
            writeln!(write, "CNPJ base {cnpj}: {} arquivos\n", itens.len())?;
            let refs: Vec<&ItemShard> = itens.iter().collect();
            let dir_cnpj = config.output_dir.join(cnpj);
            consolidar_itens(config, &refs, &dir_cnpj, write)?;
        }
    }

    if config.print_csv && config.concat_csv {
        let destino = config.path_csv();
        writeln!(write, "Write csv file: {:?}\n", destino.display())?;
        concatenar_csv_global(&destino, &todos)?;
    }

    log::debug!(
        "Modo streaming concluído: {total_grupos} CNPJ base. CSV por arquivo em: {}",
        spill_dir.display()
    );

    Ok(())
}

// ============================================================================
// Ponto de entrada
// ============================================================================

pub(crate) fn executar_streaming(config: &AppConfig, write: &mut dyn Write) -> EFDResult<()> {
    let spill_dir = config.spill_dir();
    for dir in [&config.output_dir, &spill_dir] {
        fs::create_dir_all(dir)
            .map_loc(|e| EFDError::DirectoryCreationFailed(dir.display().to_string(), e))?;
    }

    limpar_spill(&spill_dir)?;

    let files: &[PathBuf] = &config.all_files;
    let planejamento = planejar_paralelismo(config, files);

    // Mesmo texto inicial do modo normal (lista dos arquivos selecionados).
    print_arquivos_selecionados(files, write)?;

    log::debug!(
        "Modo streaming: {} arquivos, {} simultâneo(s), {} threads Rayon. Spill: {}",
        files.len(),
        planejamento.arquivos_simultaneos,
        planejamento.threads_pool,
        spill_dir.display()
    );

    mapear(config, &spill_dir, files, planejamento)?;
    consolidar_por_cnpj(config, &spill_dir, files, write)
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//

/// Run tests with:
/// cargo test -- --show-output spill_tests
#[cfg(test)]
#[path = "tests/spill_tests.rs"]
mod spill_tests;
