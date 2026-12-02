//! # Excel Worksheet Generation Module
//!
//! This module provides high-performance Excel generation utilities for fiscal documents (EFD).
//! It supports multiple memory allocation strategies (In-Memory parallel rendering, Low-Memory sharing,
//! and Constant-Memory streaming) to balance processing throughput and system resource constraints.
//!
//! Key performance features include:
//! - Parallel worksheet generation using Rayon scopes.
//! - Parallel column-width auto-fitting using lock-free atomic maximum operations (`AtomicU64`).
//! - Structured serialization driving automated table formatting.

use clap::ValueEnum;
use claudiofsr_lib::get_style;
use indicatif::{MultiProgress, ProgressBar};
use rayon::prelude::*;
use rust_xlsxwriter::{Table, Worksheet, workbook::Workbook};
use serde::{
    Deserialize, Serialize,
    ser::{self, SerializeSeq, SerializeStruct, Serializer},
};
use std::{
    fs::File,
    io::BufWriter,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use crate::{
    AnaliseDosCreditos, BUFFER_CAPACITY, ConsolidacaoCST, DocsFiscais, EFDError, EFDResult,
    ResultExt, excel_format::*,
};

/// Memory consumption strategies for Excel file generation.
#[derive(Default, ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExcelMemoryMode {
    /// Constant memory profile that writes row data progressively to disk.
    /// Best for processing very large files under tight system memory constraints.
    ConstantMemory,
    /// Low memory profile focused on compact structures utilizing shared strings.
    #[default]
    LowMemory,
    /// Fully buffered in-memory structure processed in parallel via Rayon.
    /// Offers the highest throughput at the cost of transient memory usage.
    InMemory,
}

/// A unified context structure grouping the core datasets required for Excel processing.
///
/// This container holds borrow-slices of the raw data. It decouples high-level
/// orchestration from data ownership, allowing worksheet generation routines
/// to be attached as domain-specific methods.
pub struct AllData<'a> {
    /// Detailed list of fiscal documents and their items.
    pub efd: &'a [DocsFiscais],
    /// Consolidated records grouped by CST.
    pub cst: &'a [ConsolidacaoCST],
    /// Credit analysis data categorized by core calculations.
    pub nat: &'a [AnaliseDosCreditos],
}

impl<'a> AllData<'a> {
    /// Constructs a new `AllData` container from borrows of the input datasets.
    pub fn new(
        efd: &'a [DocsFiscais],
        cst: &'a [ConsolidacaoCST],
        nat: &'a [AnaliseDosCreditos],
    ) -> Self {
        Self { efd, cst, nat }
    }

    /// Generates all worksheets concurrently using a structured Rayon scope.
    ///
    /// This method uses concurrent worker scopes to split the rendering load
    /// of each sheet category across the CPU thread pool. The results are collected
    /// dynamically before propagating up.
    pub fn generate_worksheets_in_parallel(
        &self,
        registry: &Arc<FormatRegistry>,
        multiprogressbar: &MultiProgress,
    ) -> EFDResult<Vec<Worksheet>> {
        let mut res_efd: EFDResult<Vec<Worksheet>> = Ok(Vec::new());
        let mut res_cst: EFDResult<Vec<Worksheet>> = Ok(Vec::new());
        let mut res_nat: EFDResult<Vec<Worksheet>> = Ok(Vec::new());

        // We use a Rayon scope to spawn detached logical tasks on separate threads.
        // This ensures the main thread coordinates thread-safety barriers.
        rayon::scope(|s| {
            s.spawn(|_| {
                res_efd = process_sheet_type(
                    self.efd,
                    SheetType::ItensDocsFiscais,
                    registry,
                    multiprogressbar,
                    0,
                );
            });
            s.spawn(|_| {
                res_cst = process_sheet_type(
                    self.cst,
                    SheetType::ConsolidacaoCST,
                    registry,
                    multiprogressbar,
                    1,
                );
            });
            s.spawn(|_| {
                res_nat = process_sheet_type(
                    self.nat,
                    SheetType::AnaliseCreditos,
                    registry,
                    multiprogressbar,
                    2,
                );
            });
        });

        // Safely propagate first-occurring thread errors and assemble the resulting sequence.
        let mut worksheets = res_efd?;
        worksheets.extend(res_cst?);
        worksheets.extend(res_nat?);

        Ok(worksheets)
    }

    /// Sequentially renders worksheet blocks directly into the target workbook.
    ///
    /// Intended for low-memory environments, this method processes each dataset segment
    /// sequentially, writing rows directly to streaming file targets to avoid holding
    /// fully serialized sheets in memory.
    pub fn write_sequentially_to_workbook(
        &self,
        workbook: &mut Workbook,
        registry: &Arc<FormatRegistry>,
        multiprogressbar: &MultiProgress,
        memory_mode: ExcelMemoryMode,
    ) -> EFDResult<()> {
        process_sheet_type_sequential(
            workbook,
            self.efd,
            SheetType::ItensDocsFiscais,
            registry,
            multiprogressbar,
            0,
            memory_mode,
        )?;
        process_sheet_type_sequential(
            workbook,
            self.cst,
            SheetType::ConsolidacaoCST,
            registry,
            multiprogressbar,
            1,
            memory_mode,
        )?;
        process_sheet_type_sequential(
            workbook,
            self.nat,
            SheetType::AnaliseCreditos,
            registry,
            multiprogressbar,
            2,
            memory_mode,
        )?;
        Ok(())
    }
}

// --- Core Execution Logic ---

/// Entrypoint to generate the principal Excel document.
///
/// Bundles input slices into an `AllData` context, builds physical workbook references,
/// and delegates performance pipelines depending on the requested memory profile.
pub fn write_xlsx(
    path_xlsx: &Path,
    data_efd: &[DocsFiscais],
    data_cst: &[ConsolidacaoCST],
    data_nat: &[AnaliseDosCreditos],
    memory_mode: ExcelMemoryMode,
) -> EFDResult<()> {
    let multiprogressbar = MultiProgress::new();
    write_xlsx_com_progresso(
        path_xlsx,
        data_efd,
        data_cst,
        data_nat,
        memory_mode,
        &multiprogressbar,
    )
}

/// Versão interna que reutiliza um `MultiProgress` já existente (ex.: modo `--stream`).
pub(crate) fn write_xlsx_com_progresso(
    path_xlsx: &Path,
    data_efd: &[DocsFiscais],
    data_cst: &[ConsolidacaoCST],
    data_nat: &[AnaliseDosCreditos],
    memory_mode: ExcelMemoryMode,
    multiprogressbar: &MultiProgress,
) -> EFDResult<()> {
    let file = File::create(path_xlsx).map_loc(|e| EFDError::InOut {
        source: e,
        path: path_xlsx.to_path_buf(),
    })?;

    // Instantiate our unified data context
    let all_data = AllData::new(data_efd, data_cst, data_nat);

    let buffer = BufWriter::with_capacity(BUFFER_CAPACITY, file);
    let mut workbook = Workbook::new();
    workbook.set_properties(&get_properties()?);

    let registry = Arc::new(FormatRegistry::new());

    // Clean, idiomatic dispatch of the generation strategy.
    // In-memory layouts are parallelized, whereas streaming variants render sequentially.
    match memory_mode {
        ExcelMemoryMode::InMemory => {
            all_data
                .generate_worksheets_in_parallel(&registry, multiprogressbar)?
                .into_iter()
                .for_each(|worksheet| {
                    workbook.push_worksheet(worksheet);
                });
        }
        mode => {
            all_data.write_sequentially_to_workbook(
                &mut workbook,
                &registry,
                multiprogressbar,
                mode,
            )?;
        }
    }

    workbook.save_to_writer(buffer)?;
    Ok(())
}

/// Processes a slice of structured data into formatted Excel worksheets in parallel.
///
/// Divides massive data arrays into standard chunks defined by the engine limits,
/// utilizing parallel chunk processing to build worksheets concurrently.
pub fn process_sheet_type<'de, T>(
    lines: &[T],
    sheet_type: SheetType,
    registry: &Arc<FormatRegistry>,
    multiprogressbar: &MultiProgress,
    index: usize,
) -> EFDResult<Vec<Worksheet>>
where
    T: Serialize + Deserialize<'de> + ExcelExtension + Sync + Send,
{
    if lines.is_empty() {
        return Ok(Vec::new());
    }

    let progressbar = multiprogressbar.insert(index, ProgressBar::new(lines.len() as u64));
    progressbar.set_style(get_style(0, 0, 33)?);
    progressbar.set_message(format!("Excel: {}", sheet_type.as_str()));

    // par_chunks splits processing tasks safely across Rayon's thread pool
    let worksheets = lines
        .par_chunks(MAX_NUMBER_OF_ROWS)
        .enumerate()
        .map(|(k, data)| {
            let name = obter_nome_da_aba(sheet_type, k);
            generate_worksheet(data, sheet_type, &name, registry, &progressbar)
        })
        .collect::<EFDResult<Vec<_>>>()?;

    progressbar.finish();
    Ok(worksheets)
}

/// Standardized naming convention for worksheets divided into sequential blocks.
///
/// A pure, predictable function naming first sheets with standard labels and appending
/// a index count for overflow segments.
#[inline]
pub fn obter_nome_da_aba(sheet_type: SheetType, k: usize) -> String {
    if k == 0 {
        sheet_type.as_str().to_string()
    } else {
        format!("{} {}", sheet_type.as_str(), k + 1)
    }
}

/// Standardized worksheet initialization, data serialization, and post-processing.
fn generate_worksheet<'de, T>(
    lines: &[T],
    sheet_type: SheetType,
    sheet_name: &str,
    registry: &FormatRegistry,
    progressbar: &ProgressBar,
) -> EFDResult<Worksheet>
where
    T: Serialize + Deserialize<'de> + ExcelExtension + Sync,
{
    let mut worksheet = Worksheet::new();
    worksheet.set_name(sheet_name)?;

    populate_worksheet_data(&mut worksheet, lines, sheet_type, registry, progressbar)?;

    Ok(worksheet)
}

/// Populates structural cells inside a worksheet, applying localized visual formats.
///
/// Designed to balance speed and structure:
/// 1. Extracts layouts and establishes basic formatting parameters.
/// 2. Iteratively serializes records using custom row styles.
/// 3. Safely reports completion progress.
fn populate_worksheet_data<'de, T>(
    worksheet: &mut Worksheet,
    lines: &[T],
    sheet_type: SheetType,
    registry: &FormatRegistry,
    progressbar: &ProgressBar,
) -> EFDResult<()>
where
    T: Serialize + Deserialize<'de> + ExcelExtension + Sync,
{
    let headers = T::get_headers();

    // Pre-calculate column configurations once per worksheet chunk
    let col_configs: Vec<(u16, FormatKey)> = headers
        .iter()
        .enumerate()
        .map(|(i, &name)| (i as u16, get_format_key(name, sheet_type)))
        .collect();

    let num_cols = headers.len();
    let num_lines = lines.len();

    setup_worksheet(
        worksheet,
        num_cols as u16,
        num_lines as u32,
        &col_configs,
        registry,
    )?;

    // Writes headers and default column formats
    worksheet.deserialize_headers::<T>(0, 0)?;

    // Update progress bar at set intervals (e.g., every 1%) to reduce visual overhead
    let delta: usize = (num_lines / 100).max(1);
    let delta_u64: u64 = delta.try_into()?;

    // Functional traversal of lines to stream and style row contents
    lines
        .iter()
        .enumerate()
        .try_for_each(|(idx, line)| -> EFDResult<()> {
            let row_idx = (idx + 1) as u32;
            let style = line.row_style();

            // 1. Core serialization step
            worksheet.serialize(line)?;

            // 2. Format row override styling only if different from normal (Optimization)
            if style != RowStyle::Default {
                for (col_idx, f_key) in &col_configs {
                    if let Some(fmt) = registry.get_format(*f_key, style) {
                        worksheet.set_cell_format(row_idx, *col_idx, fmt)?;
                    }
                }
            }

            // Atualização incremental da barra de progresso
            if idx.is_multiple_of(delta) {
                progressbar.inc(delta_u64);
            }

            Ok(())
        })?;

    auto_fit(worksheet, lines, headers, &col_configs)?;

    Ok(())
}

/// Evaluates the workbook allocation strategy and registers sequential worksheets.
///
/// Avoids general in-memory buffering by using low-memory or constant-memory
/// constructs tailored specifically to disk-streaming workflows.
fn process_sheet_type_sequential<'de, T>(
    workbook: &mut Workbook,
    lines: &[T],
    sheet_type: SheetType,
    registry: &FormatRegistry,
    multiprogressbar: &MultiProgress,
    index: usize,
    memory_mode: ExcelMemoryMode,
) -> EFDResult<()>
where
    T: Serialize + Deserialize<'de> + ExcelExtension + Sync,
{
    if lines.is_empty() {
        return Ok(());
    }

    let progressbar = multiprogressbar.insert(index, ProgressBar::new(lines.len() as u64));
    progressbar.set_style(get_style(0, 0, 33)?);
    progressbar.set_message(format!("Excel: {}", sheet_type.as_str()));

    for (k, chunk) in lines.chunks(MAX_NUMBER_OF_ROWS).enumerate() {
        let name = obter_nome_da_aba(sheet_type, k);

        // Instantiates specialized low-allocation worksheets depending on streaming configuration
        let worksheet = match memory_mode {
            ExcelMemoryMode::ConstantMemory => workbook.add_worksheet_with_constant_memory()?,
            ExcelMemoryMode::LowMemory => workbook.add_worksheet_with_low_memory()?,
            ExcelMemoryMode::InMemory => workbook.add_worksheet(),
        };

        worksheet.set_name(&name)?;
        populate_worksheet_data(worksheet, chunk, sheet_type, registry, &progressbar)?;
    }

    progressbar.finish();
    Ok(())
}

/// Sets up structural visual configurations for a worksheet.
///
/// Configures top header row dimensions, sets frozen navigation panes,
/// applies base column styling, and attaches an overall filterable Excel table.
fn setup_worksheet(
    worksheet: &mut Worksheet,
    num_cols: u16,
    num_lines: u32,
    configs: &[(u16, FormatKey)],
    registry: &FormatRegistry,
) -> EFDResult<()> {
    worksheet
        .set_row_height(0, 64)?
        .set_row_format(0, &FormatRegistry::header())?
        .set_freeze_panes(1, 0)?;

    for (i, f_key) in configs {
        if let Some(fmt) = registry.get_format(*f_key, RowStyle::Default) {
            worksheet.set_column_format(*i, fmt)?;
        }
    }

    let table = Table::new().set_autofilter(true);
    worksheet.add_table(0, 0, num_lines, num_cols.saturating_sub(1), &table)?;

    Ok(())
}

/// Espaçamento entre caracteres visíveis (tracking), em unidades do dígito "0".
const TRACKING: f64 = 0.05;
/// Linhas em que o cabeçalho pode quebrar (ver `set_row_height(0, 64)`).
const LINHAS_DO_CABECALHO: f64 = 4.0;

/// Ajusta a largura de cada coluna ao conteúdo exibido.
///
/// As células são medidas em paralelo diretamente via `Serialize` (sem `Iterable`,
/// sem `dyn Any` e sem alocações por célula). O máximo de cada coluna é mantido em
/// `AtomicU64` com os bits do `f64` (para não negativos, `fetch_max` preserva a ordem).
fn auto_fit<T>(
    worksheet: &mut Worksheet,
    lines: &[T],
    headers: &[&str],
    configs: &[(u16, FormatKey)],
) -> EFDResult<()>
where
    T: Serialize + Sync,
{
    // O Excel admite no máximo COLUNAS_MAX_EXCEL colunas; acima disso, o índice u16 truncaria.
    if headers.len() > COLUNAS_MAX_EXCEL {
        return Err(EFDError::Other(format!(
            "auto_fit: {} colunas excedem o limite de {COLUNAS_MAX_EXCEL} do Excel.",
            headers.len()
        )));
    }

    let larguras = medir_larguras(lines, headers, configs);

    for (i, largura) in larguras.into_iter().enumerate() {
        worksheet.set_column_width(i as u16, largura)?;
    }
    Ok(())
}

/// Largura final de cada coluna, em unidades do Excel (sem efeito colateral).
fn medir_larguras<T>(lines: &[T], headers: &[&str], configs: &[(u16, FormatKey)]) -> Vec<f64>
where
    T: Serialize + Sync,
{
    let maximos: Vec<AtomicU64> = headers.iter().map(|_| AtomicU64::new(0)).collect();

    lines.par_iter().for_each(|line| {
        let _ = line.serialize(LarguraLinha {
            configs,
            maximos: &maximos,
            col: 0,
        });
    });

    headers
        .iter()
        .zip(maximos)
        .map(|(nome, maximo)| largura_da_coluna(f64::from_bits(maximo.into_inner()), nome))
        .collect()
}

/// Escala de uma fonte em relação à fonte padrão do Excel.
///
/// O Excel desenha cada dígito com um número inteiro de pixels: na fonte 14 o dígito
/// ocupa 9 pixels (e não 8,9), diferença que se acumula nas chaves de 44 dígitos.
#[inline]
fn escala_da_fonte(tamanho: f64) -> f64 {
    (PIXELS_DO_DIGITO_PADRAO * tamanho / FONTE_PADRAO).round() / PIXELS_DO_DIGITO_PADRAO
}

/// Largura de um caractere, em múltiplos do dígito "0" (aproximação da fonte Calibri).
#[inline]
fn largura_caractere(c: char) -> f64 {
    match c {
        ' ' => 0.45,
        '.' | ',' | ':' | ';' | '!' | '|' | '\'' | 'i' | 'j' | 'l' | 'I' => 0.5,
        '(' | ')' | '[' | ']' | '-' | '/' | 'f' | 'r' | 't' => 0.6,
        'w' => 1.1,
        'm' => 1.5,
        'M' | 'W' => 1.45,
        // Acentos combinantes (NFD) e caracteres de largura zero não ocupam espaço.
        '\u{0300}'..='\u{036F}' | '\u{200B}'..='\u{200D}' | '\u{FEFF}' => 0.0,
        // Ideogramas e caracteres de largura total ocupam duas células.
        c if (c as u32) >= 0x2E80 => 2.0,
        c if c.is_uppercase() => 1.15,
        _ => 1.0,
    }
}

/// Largura do texto: a da sua linha mais larga, com tracking entre glifos visíveis.
///
/// Caracteres de largura zero anexam-se ao glifo anterior: não ocupam espaço nem
/// recebem tracking. Chave de 44 dígitos: 44 + 43 × 0,05 = 46,15.
fn largura_texto(texto: &str) -> f64 {
    texto
        .lines()
        .map(|linha| {
            let mut largura = 0.0_f64;
            let mut anterior_visivel = false;
            for c in linha.chars() {
                let glifo = largura_caractere(c);
                if glifo > 0.0 {
                    if anterior_visivel {
                        largura += TRACKING;
                    }
                    largura += glifo;
                    anterior_visivel = true;
                }
            }
            largura
        })
        .fold(0.0, f64::max)
}

/// Dígitos da parte inteira; não finitos devolvem 1 por segurança.
#[inline]
fn digitos_inteiros(valor: f64) -> usize {
    let inteiro = valor.abs().trunc();
    if !inteiro.is_finite() || inteiro < 1.0 {
        1
    } else {
        inteiro.log10().floor() as usize + 1
    }
}

/// Largura de um real conforme o formato da coluna (fonte única em `excel_format.rs`).
///
/// A parte inteira é contada sobre o valor já arredondado pelo formato (999,999 exibe
/// "1.000,00"); NaN e infinitos são medidos como texto, sem overflow.
fn largura_numero(valor: f64, chave: FormatKey) -> f64 {
    if !valor.is_finite() {
        return largura_texto(&valor.to_string());
    }
    let Some(formato) = chave.formato_numerico() else {
        return largura_texto(&valor.to_string());
    };
    let digitos = digitos_inteiros(valor.abs() + formato.meio_ulp);
    let virgula = largura_caractere(',');
    let milhares = if formato.milhar {
        ((digitos - 1) / 3) as f64 * virgula
    } else {
        0.0
    };
    let sinal = if valor < 0.0 {
        largura_caractere('-')
    } else {
        0.0
    };
    sinal + digitos as f64 + milhares + virgula + formato.casas as f64
}

/// Largura de um inteiro conforme o formato da coluna.
fn largura_inteiro(valor: i128, chave: FormatKey) -> f64 {
    if chave.formato_numerico().is_some() {
        return largura_numero(valor as f64, chave);
    }
    let inteiro = valor.unsigned_abs();
    let digitos = if inteiro == 0 {
        1
    } else {
        inteiro.ilog10() as usize + 1
    };
    let sinal = if valor < 0 {
        largura_caractere('-')
    } else {
        0.0
    };
    sinal + digitos as f64
}

/// Largura da coluna (unidades do Excel) para os dados e o cabeçalho.
///
/// * Dados: a maior largura de exibição, na fonte dos dados (`FONT_SIZE`).
/// * Cabeçalho: quebra em até `LINHAS_DO_CABECALHO` linhas, mas nunca abaixo da sua
///   palavra mais larga (`HEADER_FONT_SIZE`).
/// * Soma a `MARGEM` (bordas e botão de filtro), arredonda para cima (o Excel usa pixels
///   inteiros) e limita entre `WIDTH_MIN` e `WIDTH_MAX`.
fn largura_da_coluna(dados: f64, nome: &str) -> f64 {
    let palavra_mais_larga = nome
        .split_whitespace()
        .map(largura_texto)
        .fold(0.0, f64::max);
    let maior_linha = largura_texto(nome) / LINHAS_DO_CABECALHO;
    let cabecalho = palavra_mais_larga.max(maior_linha) * escala_da_fonte(HEADER_FONT_SIZE);

    ((dados * escala_da_fonte(FONT_SIZE)).max(cabecalho) + MARGEM)
        .ceil()
        .clamp(WIDTH_MIN, WIDTH_MAX)
}

// --- Medição de largura via Serde (zero-alocação, tipada e consistente com Excel) ---

#[derive(Debug)]
struct ErroMedicao;

impl std::fmt::Display for ErroMedicao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("erro ao medir largura de célula")
    }
}

impl std::error::Error for ErroMedicao {}

impl ser::Error for ErroMedicao {
    fn custom<T: std::fmt::Display>(_msg: T) -> Self {
        Self
    }
}

/// Serializador de linha: encaminha cada campo para [`LarguraCampo`] e acumula o máximo.
struct LarguraLinha<'a> {
    configs: &'a [(u16, FormatKey)],
    maximos: &'a [AtomicU64],
    col: usize,
}

impl<'a> SerializeStruct for LarguraLinha<'a> {
    type Ok = ();
    type Error = ErroMedicao;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        _key: &'static str,
        value: &T,
    ) -> Result<(), ErroMedicao> {
        if let (Some(&(_, chave)), Some(maximo)) =
            (self.configs.get(self.col), self.maximos.get(self.col))
            && let Ok(largura) = value.serialize(LarguraCampo(chave))
        {
            maximo.fetch_max(largura.max(0.0).to_bits(), Ordering::Relaxed);
        }
        self.col += 1;
        Ok(())
    }

    fn end(self) -> Result<(), ErroMedicao> {
        Ok(())
    }
}

impl<'a> Serializer for LarguraLinha<'a> {
    type Ok = ();
    type Error = ErroMedicao;
    type SerializeSeq = ser::Impossible<(), ErroMedicao>;
    type SerializeTuple = ser::Impossible<(), ErroMedicao>;
    type SerializeTupleStruct = ser::Impossible<(), ErroMedicao>;
    type SerializeTupleVariant = ser::Impossible<(), ErroMedicao>;
    type SerializeMap = ser::Impossible<(), ErroMedicao>;
    type SerializeStruct = Self;
    type SerializeStructVariant = ser::Impossible<(), ErroMedicao>;

    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        Ok(self)
    }

    fn serialize_bool(self, _: bool) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_i8(self, _: i8) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_i16(self, _: i16) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_i32(self, _: i32) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_i64(self, _: i64) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_u8(self, _: u8) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_u16(self, _: u16) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_u32(self, _: u32) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_u64(self, _: u64) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_f32(self, _: f32) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_f64(self, _: f64) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_char(self, _: char) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_str(self, _: &str) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_none(self) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_some<T: ?Sized + Serialize>(self, _: &T) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_unit(self) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
    ) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<(), ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, ErroMedicao> {
        Err(ErroMedicao)
    }
}

/// Mede a largura de um único valor já no formato serializado para o Excel.
struct LarguraCampo(FormatKey);

struct LarguraSeq {
    largura: f64,
    primeiro: bool,
    chave: FormatKey,
}

impl SerializeSeq for LarguraSeq {
    type Ok = f64;
    type Error = ErroMedicao;

    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), ErroMedicao> {
        let item = value.serialize(LarguraCampo(self.chave))?;
        if !self.primeiro {
            if self.largura > 0.0 {
                self.largura += TRACKING;
            }
            self.largura += largura_texto(", ");
            if item > 0.0 {
                self.largura += TRACKING;
            }
        }
        self.largura += item;
        self.primeiro = false;
        Ok(())
    }

    fn end(self) -> Result<f64, ErroMedicao> {
        Ok(self.largura)
    }
}

struct LarguraStruct(f64);

impl SerializeStruct for LarguraStruct {
    type Ok = f64;
    type Error = ErroMedicao;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        _key: &'static str,
        _value: &T,
    ) -> Result<(), ErroMedicao> {
        Ok(())
    }

    fn end(self) -> Result<f64, ErroMedicao> {
        Ok(self.0)
    }
}

impl Serializer for LarguraCampo {
    type Ok = f64;
    type Error = ErroMedicao;
    type SerializeSeq = LarguraSeq;
    type SerializeTuple = ser::Impossible<f64, ErroMedicao>;
    type SerializeTupleStruct = ser::Impossible<f64, ErroMedicao>;
    type SerializeTupleVariant = ser::Impossible<f64, ErroMedicao>;
    type SerializeMap = ser::Impossible<f64, ErroMedicao>;
    type SerializeStruct = LarguraStruct;
    type SerializeStructVariant = ser::Impossible<f64, ErroMedicao>;

    fn serialize_bool(self, v: bool) -> Result<f64, ErroMedicao> {
        Ok(if v { 4.0 } else { 5.0 })
    }
    fn serialize_i8(self, v: i8) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_i16(self, v: i16) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_i32(self, v: i32) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_i64(self, v: i64) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_u8(self, v: u8) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_u16(self, v: u16) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_u32(self, v: u32) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_u64(self, v: u64) -> Result<f64, ErroMedicao> {
        Ok(largura_inteiro(i128::from(v), self.0))
    }
    fn serialize_f32(self, v: f32) -> Result<f64, ErroMedicao> {
        self.serialize_f64(f64::from(v))
    }
    fn serialize_f64(self, v: f64) -> Result<f64, ErroMedicao> {
        if self.0 == FormatKey::Date {
            return Ok(LARGURA_DATE);
        }
        Ok(largura_numero(v, self.0))
    }
    fn serialize_char(self, v: char) -> Result<f64, ErroMedicao> {
        Ok(largura_caractere(v))
    }
    fn serialize_str(self, v: &str) -> Result<f64, ErroMedicao> {
        if self.0 == FormatKey::Date {
            return Ok(LARGURA_DATE);
        }
        Ok(largura_texto(v))
    }
    fn serialize_bytes(self, _v: &[u8]) -> Result<f64, ErroMedicao> {
        Ok(0.0)
    }
    fn serialize_none(self) -> Result<f64, ErroMedicao> {
        Ok(0.0)
    }
    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<f64, ErroMedicao> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<f64, ErroMedicao> {
        Ok(0.0)
    }
    fn serialize_unit_struct(self, _name: &'static str) -> Result<f64, ErroMedicao> {
        Ok(0.0)
    }
    fn serialize_unit_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        variant: &'static str,
    ) -> Result<f64, ErroMedicao> {
        Ok(largura_texto(variant))
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        value: &T,
    ) -> Result<f64, ErroMedicao> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        value: &T,
    ) -> Result<f64, ErroMedicao> {
        value.serialize(self)
    }
    fn serialize_seq(self, _len: Option<usize>) -> Result<Self::SerializeSeq, ErroMedicao> {
        Ok(LarguraSeq {
            largura: 0.0,
            primeiro: true,
            chave: self.0,
        })
    }
    fn serialize_tuple(self, _len: usize) -> Result<Self::SerializeTuple, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleStruct, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeTupleVariant, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_map(self, _len: Option<usize>) -> Result<Self::SerializeMap, ErroMedicao> {
        Err(ErroMedicao)
    }
    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, ErroMedicao> {
        let largura = if self.0 == FormatKey::Date {
            LARGURA_DATE
        } else {
            0.0
        };
        Ok(LarguraStruct(largura))
    }
    fn serialize_struct_variant(
        self,
        _name: &'static str,
        _variant_index: u32,
        _variant: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStructVariant, ErroMedicao> {
        Err(ErroMedicao)
    }
}

#[cfg(test)]
mod tests_largura_serde {
    use super::*;
    use crate::{
        AnaliseDosCreditos, CodigoSituacaoTributaria, ConsolidacaoCST, DocsFiscais, MesesDoAno,
        NaturezaBaseCalculo, TipoDeCredito, TipoDeOperacao,
    };
    use chrono::NaiveDate;
    use rust_decimal_macros::dec;

    #[test]
    fn largura_texto_e_chave_44_digitos() {
        let chave = "35240100000000000191550010000000011000000010";
        assert!((largura_texto(chave) - 46.15).abs() < 1e-9);
    }

    #[test]
    fn largura_numero_arredonda_e_formata_milhar_e_sinal() {
        assert!((largura_numero(999.999, FormatKey::Value) - 7.0).abs() < 1e-9);
        assert!((largura_numero(-1234.5, FormatKey::Value) - 7.6).abs() < 1e-9);
        assert!((largura_numero(1.65, FormatKey::Aliquota) - 5.5).abs() < 1e-9);
    }

    #[test]
    fn medir_larguras_cobre_docs_cst_e_analise_com_dados_ficticios() {
        let doc = DocsFiscais {
            linhas: 2,
            estabelecimento_cnpj: Arc::from("00.000.000/0001-91"),
            estabelecimento_nome: Arc::from("EMPRESA FICTICIA LTDA"),
            periodo_de_apuracao: NaiveDate::from_ymd_opt(2024, 1, 1),
            ano: Some(2024),
            trimestre: Some(1),
            mes: Some(MesesDoAno::Setembro),
            tipo_de_operacao: Some(TipoDeOperacao::Entrada),
            tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
            registro: Arc::from("C170"),
            cst: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
            natureza_bc: Some(NaturezaBaseCalculo::AquisicaoBensRevenda),
            chave_doc: Arc::from("35-2401-00.000.000/0001-91-55-001-000.000.001-100.000.001-0"),
            valor_item: Some(dec!(12345.67)),
            aliq_pis: Some(dec!(1.65)),
            ..Default::default()
        };

        let headers = DocsFiscais::get_headers();
        let configs: Vec<(u16, FormatKey)> = headers
            .iter()
            .enumerate()
            .map(|(i, &name)| (i as u16, get_format_key(name, SheetType::ItensDocsFiscais)))
            .collect();

        let larguras = medir_larguras(&[doc], headers, &configs);
        assert_eq!(larguras.len(), headers.len());
        assert!(
            larguras
                .iter()
                .all(|&w| (WIDTH_MIN..=WIDTH_MAX).contains(&w))
        );

        let idx_chave = headers
            .iter()
            .position(|&h| h == "Chave do Documento")
            .unwrap();
        assert!(larguras[idx_chave] > 50.0);

        let cst_row = ConsolidacaoCST {
            cnpj_base: "00.000.000".into(),
            ano: Some(2024),
            trimestre: Some(1),
            mes: Some(MesesDoAno::Janeiro),
            cst: Some(CodigoSituacaoTributaria::TotalReceitasSaidas),
            valor_item: dec!(1000.00),
            valor_bc: dec!(1000.00),
            valor_pis: dec!(16.50),
            valor_cofins: dec!(76.00),
        };
        let cst_headers = ConsolidacaoCST::get_headers();
        let cst_configs: Vec<(u16, FormatKey)> = cst_headers
            .iter()
            .enumerate()
            .map(|(i, &name)| (i as u16, get_format_key(name, SheetType::ConsolidacaoCST)))
            .collect();
        let cst_larguras = medir_larguras(&[cst_row], cst_headers, &cst_configs);
        assert_eq!(cst_larguras.len(), cst_headers.len());

        let nat_row = AnaliseDosCreditos {
            cnpj_base: "00.000.000".into(),
            ano: Some(2024),
            trimestre: Some(1),
            mes: Some(MesesDoAno::Janeiro),
            tipo_de_operacao: Some(TipoDeOperacao::Entrada),
            tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
            cst: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
            aliq_pis: Some(dec!(1.65)),
            aliq_cofins: Some(dec!(7.6)),
            natureza_bc: Some(NaturezaBaseCalculo::AquisicaoBensRevenda),
            valor_bc: dec!(1000.00),
            ..Default::default()
        };
        let nat_headers = AnaliseDosCreditos::get_headers();
        let nat_configs: Vec<(u16, FormatKey)> = nat_headers
            .iter()
            .enumerate()
            .map(|(i, &name)| (i as u16, get_format_key(name, SheetType::AnaliseCreditos)))
            .collect();
        let nat_larguras = medir_larguras(&[nat_row], nat_headers, &nat_configs);
        assert_eq!(nat_larguras.len(), nat_headers.len());
    }

    #[test]
    fn write_xlsx_gera_planilha_nos_tres_modos_de_memoria() -> EFDResult<()> {
        let base = std::env::temp_dir().join(format!("efd_xlsx_modes_{}", std::process::id()));
        std::fs::create_dir_all(&base)?;

        let doc = DocsFiscais {
            linhas: 2,
            estabelecimento_cnpj: Arc::from("00.000.000/0001-91"),
            estabelecimento_nome: Arc::from("EMPRESA FICTICIA LTDA"),
            periodo_de_apuracao: NaiveDate::from_ymd_opt(2024, 1, 1),
            ano: Some(2024),
            trimestre: Some(1),
            mes: Some(MesesDoAno::Janeiro),
            registro: Arc::from("C170"),
            valor_item: Some(dec!(500.00)),
            ..Default::default()
        };

        for (i, modo) in [
            ExcelMemoryMode::InMemory,
            ExcelMemoryMode::LowMemory,
            ExcelMemoryMode::ConstantMemory,
        ]
        .into_iter()
        .enumerate()
        {
            let caminho = base.join(format!("teste_{i}.xlsx"));
            write_xlsx(&caminho, std::slice::from_ref(&doc), &[], &[], modo)?;
            assert!(caminho.is_file() && std::fs::metadata(&caminho)?.len() > 0);
        }

        let _ = std::fs::remove_dir_all(&base);
        Ok(())
    }
}

/// Run tests with:
/// cargo test -- --show-output excel_worksheets_tests
#[cfg(test)]
#[path = "tests/excel_worksheets_tests.rs"]
mod excel_worksheets_tests;
