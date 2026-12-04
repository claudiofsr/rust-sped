//! # Excel Worksheet Generation Module
//!
//! This module provides high-performance Excel generation utilities for fiscal documents (EFD).
//! It supports multiple memory allocation strategies (In-Memory parallel rendering, Low-Memory sharing,
//! and Constant-Memory streaming) to balance processing throughput and system resource constraints.
//!
//! Key performance features include:
//! - Parallel worksheet generation using Rayon scopes.
//! - Parallel column-width measurement using Rayon local reductions.
//! - Structured serialization driving automated table formatting.

use clap::ValueEnum;
use claudiofsr_lib::get_style;
use indicatif::{MultiProgress, ProgressBar};
use rayon::prelude::*;
use rust_xlsxwriter::{Table, Worksheet, cell_autofit_width, workbook::Workbook};
use serde::{
    Deserialize, Serialize,
    ser::{self, SerializeSeq, SerializeStruct, Serializer},
};
use std::{fs::File, io::BufWriter, path::Path, sync::Arc};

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
    let num_cols = validar_num_colunas(headers.len())?;
    let num_lines = u32::try_from(lines.len())?;

    // Pre-calculate column configurations once per worksheet chunk
    let col_configs: Vec<(u16, FormatKey)> = headers
        .iter()
        .enumerate()
        .map(|(i, &name)| (i as u16, get_format_key(name, sheet_type)))
        .collect();

    setup_worksheet(worksheet, num_cols, num_lines, &col_configs, registry)?;

    // Writes headers and default column formats
    worksheet.deserialize_headers::<T>(0, 0)?;

    // Update progress bar at set intervals (e.g., every 1%) to reduce visual overhead
    let delta: usize = (num_lines / 100).max(1) as usize;
    let delta_u64: u64 = delta.try_into()?;

    let mut row_buf = String::with_capacity(128);

    // Escrita direta por coluna quando implementada (DocsFiscais), com fallback Serde.
    lines
        .iter()
        .enumerate()
        .try_for_each(|(idx, line)| -> EFDResult<()> {
            let row_idx = (idx + 1) as u32;
            let style = line.row_style();

            if !line.escrever_linha_excel(worksheet, row_idx, &mut row_buf)? {
                worksheet.serialize(line)?;
            }

            // Format row override styling only if different from normal (Optimization)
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

/// Linhas em que o cabeçalho pode quebrar (ver `set_row_height(0, 64)`).
const LINHAS_DO_CABECALHO: f64 = 4.0;

/// Ajusta todas as colunas ao conteúdo que será exibido no Excel.
///
/// Mede o conteúdo antes de alterar a planilha. O Rayon calcula máximos locais e
/// os combina ao final, sem sincronização compartilhada por célula.
fn auto_fit<T>(
    worksheet: &mut Worksheet,
    lines: &[T],
    headers: &[&str],
    configs: &[(u16, FormatKey)],
) -> EFDResult<()>
where
    T: Serialize + Sync,
{
    let larguras = medir_larguras(lines, headers, configs)?;

    for (indice, largura) in larguras.into_iter().enumerate() {
        // `medir_larguras` valida previamente o limite de 16.384 colunas do Excel.
        worksheet.set_column_width(indice as u16, largura)?;
    }
    Ok(())
}

/// Garante que a quantidade de colunas cabe no limite do Excel (`COLUNAS_MAX_EXCEL` <= `u16::MAX`).
#[inline]
fn validar_num_colunas(num_cols: usize) -> EFDResult<u16> {
    if num_cols > COLUNAS_MAX_EXCEL {
        return Err(EFDError::Other(format!(
            "auto_fit: {} colunas excedem o limite de {COLUNAS_MAX_EXCEL} do Excel.",
            num_cols
        )));
    }
    Ok(num_cols as u16)
}

/// Mede todas as linhas em paralelo e combina os máximos de cada coluna.
/// O `try_fold` mantém máximos locais por partição; o `try_reduce` os combina.
fn medir_larguras<T>(
    lines: &[T],
    headers: &[&str],
    configs: &[(u16, FormatKey)],
) -> EFDResult<Vec<f64>>
where
    T: Serialize + Sync,
{
    let num_cols = usize::from(validar_num_colunas(headers.len())?);
    if configs.len() != num_cols
        || configs
            .iter()
            .enumerate()
            .any(|(indice, (coluna, _))| usize::from(*coluna) != indice)
    {
        return Err(EFDError::Other(
            "auto_fit: cada cabeçalho deve ter exatamente uma configuração, na mesma ordem.".into(),
        ));
    }

    let teto_dados = teto_largura_dados();
    let maximos = lines
        .par_iter()
        .enumerate()
        .try_fold(
            || vec![0.0_f64; num_cols],
            |mut maximos, (indice, line)| -> Result<Vec<f64>, usize> {
                line.serialize(LarguraLinha {
                    headers,
                    configs,
                    maximos: &mut maximos,
                    teto_dados,
                    col: 0,
                })
                .map_err(|_| indice + 1)?;
                Ok(maximos)
            },
        )
        .try_reduce(
            || vec![0.0_f64; num_cols],
            |mut total, parcial| -> Result<Vec<f64>, usize> {
                for (atual, valor) in total.iter_mut().zip(parcial) {
                    *atual = atual.max(valor);
                }
                Ok(total)
            },
        )
        .map_err(|linha| {
            EFDError::Other(format!(
                "auto_fit: falha ao medir a linha de dados {linha}; a estrutura Serde não corresponde aos cabeçalhos ou contém um tipo não suportado."
            ))
        })?;

    Ok(headers
        .iter()
        .zip(maximos)
        .map(|(nome, dados)| largura_da_coluna(dados, nome))
        .collect())
}

/// Escala de uma fonte em relação à fonte padrão do Excel.
///
/// O Excel desenha cada dígito com um número inteiro de pixels: na fonte 14 o dígito
/// ocupa 9 pixels (e não 8,9), diferença que se acumula nas chaves de 44 dígitos.
#[inline]
fn escala_da_fonte(tamanho: f64) -> f64 {
    (PIXELS_DO_DIGITO_PADRAO * tamanho / FONTE_PADRAO).round() / PIXELS_DO_DIGITO_PADRAO
}

/// Largura bruta de dados a partir da qual a coluna já satura em `WIDTH_MAX`.
#[inline]
fn teto_largura_dados() -> f64 {
    (WIDTH_MAX - MARGEM) / escala_da_fonte(FONT_SIZE) + 1.0
}

/// Largura real do dígito `0` na tabela Calibri 11 do `rust_xlsxwriter`.
/// A normalização por essa referência evita contar o fator de escala duas vezes.
static PIXELS_POR_DIGITO_CALIBRI_11: std::sync::LazyLock<f64> = std::sync::LazyLock::new(|| {
    f64::from(cell_autofit_width("0").saturating_sub(cell_autofit_width(""))).max(1.0)
});

/// Métricas ASCII do `rust_xlsxwriter`, armazenadas uma única vez.
static LARGURAS_ASCII: std::sync::LazyLock<[f64; 128]> = std::sync::LazyLock::new(|| {
    let padding = cell_autofit_width("");
    std::array::from_fn(|indice| {
        let caractere = char::from(indice as u8);
        f64::from(cell_autofit_width(&caractere.to_string()).saturating_sub(padding))
            / *PIXELS_POR_DIGITO_CALIBRI_11
    })
});

/// O `rust_xlsxwriter` usa os mesmos pixels para todos os caracteres não ASCII.
static LARGURA_UNICODE: std::sync::LazyLock<f64> = std::sync::LazyLock::new(|| {
    f64::from(cell_autofit_width("é").saturating_sub(cell_autofit_width("")))
        / *PIXELS_POR_DIGITO_CALIBRI_11
});

/// Largura de um caractere segundo a tabela pública do `rust_xlsxwriter`.
#[inline]
fn largura_caractere(c: char) -> f64 {
    if c.is_ascii() {
        LARGURAS_ASCII[c as usize]
    } else {
        *LARGURA_UNICODE
    }
}

/// Largura do texto: maior linha visível, sem espaçamento artificial entre glifos.
fn largura_texto(texto: &str) -> f64 {
    texto
        .lines()
        .map(|linha| linha.chars().map(largura_caractere).sum::<f64>())
        .fold(0.0, f64::max)
}

/// Dígitos da parte inteira; não finitos devolvem 1 por segurança.
#[inline]
fn digitos_inteiros(valor: f64) -> usize {
    let inteiro = valor.abs().trunc();
    if !inteiro.is_finite() || inteiro < 1.0 {
        return 1;
    }

    // `log10().floor()` pode errar uma unidade perto de potências de dez devido
    // ao arredondamento binário. As comparações corrigem os dois limites.
    let mut digitos = inteiro.log10().floor() as usize + 1;
    let limite_inferior = 10_f64.powi((digitos - 1) as i32);
    if inteiro < limite_inferior {
        digitos -= 1;
    } else if digitos < 309 && inteiro >= 10_f64.powi(digitos as i32) {
        digitos += 1;
    }
    digitos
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
    let largura_digito = largura_caractere('0');
    let largura_separador = largura_caractere(',');
    let separadores_milhar = if formato.milhar { (digitos - 1) / 3 } else { 0 };
    let sinal = if valor < 0.0 {
        largura_caractere('-')
    } else {
        0.0
    };

    sinal
        + digitos as f64 * largura_digito
        + (separadores_milhar + 1) as f64 * largura_separador
        + formato.casas as f64 * largura_digito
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
    sinal + digitos as f64 * largura_caractere('0')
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

macro_rules! impl_ser_erro {
    ($($metodo:ident ( $($arg:ty),* ) -> $ret:ty;)*) => {
        $(
            fn $metodo(self $(, _: $arg)*) -> Result<$ret, ErroMedicao> {
                Err(ErroMedicao)
            }
        )*
    };
}

macro_rules! impl_ser_inteiros {
    ($($metodo:ident : $ty:ty),* $(,)?) => {
        $(
            fn $metodo(self, v: $ty) -> Result<f64, ErroMedicao> {
                Ok(largura_inteiro(i128::from(v), self.0))
            }
        )*
    };
}

/// Serializa uma linha e atualiza os máximos locais de suas colunas.
struct LarguraLinha<'a, 'header> {
    headers: &'a [&'header str],
    configs: &'a [(u16, FormatKey)],
    maximos: &'a mut [f64],
    teto_dados: f64,
    col: usize,
}

impl<'a, 'header> SerializeStruct for LarguraLinha<'a, 'header> {
    type Ok = ();
    type Error = ErroMedicao;

    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), ErroMedicao> {
        let Some(nome_esperado) = self.headers.get(self.col).copied() else {
            return Err(ErroMedicao);
        };
        let Some(&(coluna, chave)) = self.configs.get(self.col) else {
            return Err(ErroMedicao);
        };
        let Some(maximo) = self.maximos.get_mut(self.col) else {
            return Err(ErroMedicao);
        };

        if nome_esperado != key || usize::from(coluna) != self.col {
            return Err(ErroMedicao);
        }

        if *maximo < self.teto_dados {
            let largura = value.serialize(LarguraCampo(chave))?;
            if !largura.is_finite() || largura < 0.0 {
                return Err(ErroMedicao);
            }
            *maximo = (*maximo).max(largura);
        }

        self.col += 1;
        Ok(())
    }

    fn end(self) -> Result<(), ErroMedicao> {
        if self.col == self.headers.len()
            && self.col == self.configs.len()
            && self.col == self.maximos.len()
        {
            Ok(())
        } else {
            Err(ErroMedicao)
        }
    }
}

impl<'a, 'header> Serializer for LarguraLinha<'a, 'header> {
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

    fn serialize_some<T: ?Sized + Serialize>(self, _: &T) -> Result<(), ErroMedicao> {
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

    impl_ser_erro!(
        serialize_bool(bool) -> ();
        serialize_i8(i8) -> ();
        serialize_i16(i16) -> ();
        serialize_i32(i32) -> ();
        serialize_i64(i64) -> ();
        serialize_u8(u8) -> ();
        serialize_u16(u16) -> ();
        serialize_u32(u32) -> ();
        serialize_u64(u64) -> ();
        serialize_f32(f32) -> ();
        serialize_f64(f64) -> ();
        serialize_char(char) -> ();
        serialize_str(&str) -> ();
        serialize_bytes(&[u8]) -> ();
        serialize_none() -> ();
        serialize_unit() -> ();
        serialize_unit_struct(&'static str) -> ();
        serialize_unit_variant(&'static str, u32, &'static str) -> ();
        serialize_seq(Option<usize>) -> Self::SerializeSeq;
        serialize_tuple(usize) -> Self::SerializeTuple;
        serialize_tuple_struct(&'static str, usize) -> Self::SerializeTupleStruct;
        serialize_tuple_variant(&'static str, u32, &'static str, usize) -> Self::SerializeTupleVariant;
        serialize_map(Option<usize>) -> Self::SerializeMap;
        serialize_struct_variant(&'static str, u32, &'static str, usize) -> Self::SerializeStructVariant;
    );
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
            self.largura += largura_texto(", ");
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

    impl_ser_inteiros!(
        serialize_i8: i8,
        serialize_i16: i16,
        serialize_i32: i32,
        serialize_i64: i64,
        serialize_u8: u8,
        serialize_u16: u16,
        serialize_u32: u32,
        serialize_u64: u64,
    );

    fn serialize_bool(self, v: bool) -> Result<f64, ErroMedicao> {
        Ok(largura_texto(if v { "TRUE" } else { "FALSE" }))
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
        Err(ErroMedicao)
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
    fn serialize_struct(
        self,
        _name: &'static str,
        _len: usize,
    ) -> Result<Self::SerializeStruct, ErroMedicao> {
        if self.0 == FormatKey::Date {
            Ok(LarguraStruct(LARGURA_DATE))
        } else {
            Err(ErroMedicao)
        }
    }

    impl_ser_erro!(
        serialize_tuple(usize) -> Self::SerializeTuple;
        serialize_tuple_struct(&'static str, usize) -> Self::SerializeTupleStruct;
        serialize_tuple_variant(&'static str, u32, &'static str, usize) -> Self::SerializeTupleVariant;
        serialize_map(Option<usize>) -> Self::SerializeMap;
        serialize_struct_variant(&'static str, u32, &'static str, usize) -> Self::SerializeStructVariant;
    );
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
        assert!((largura_texto(chave) - 44.0).abs() < 1e-9);
    }

    #[test]
    fn largura_numero_arredonda_e_formata_milhar_e_sinal() {
        assert!(
            (largura_numero(999.999, FormatKey::Value) - 50.0 / *PIXELS_POR_DIGITO_CALIBRI_11)
                .abs()
                < 1e-9
        );
        assert!(
            (largura_numero(-1234.5, FormatKey::Value) - 55.0 / *PIXELS_POR_DIGITO_CALIBRI_11)
                .abs()
                < 1e-9
        );
        assert!(
            (largura_numero(1.65, FormatKey::Aliquota) - 39.0 / *PIXELS_POR_DIGITO_CALIBRI_11)
                .abs()
                < 1e-9
        );
    }

    #[test]
    fn contagem_de_digitos_e_exata_nas_potencias_de_dez() {
        for (valor, esperado) in [
            (0.0, 1),
            (9.999, 1),
            (10.0, 2),
            (99.999, 2),
            (100.0, 3),
            (1_000_000.0, 7),
            (1e20, 21),
            (f64::MAX, 309),
        ] {
            assert_eq!(digitos_inteiros(valor), esperado, "{valor}");
        }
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

        let larguras = medir_larguras(&[doc], headers, &configs).unwrap();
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
        let cst_larguras = medir_larguras(&[cst_row], cst_headers, &cst_configs).unwrap();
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
        let nat_larguras = medir_larguras(&[nat_row], nat_headers, &nat_configs).unwrap();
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

    #[test]
    fn escrita_direta_docs_fiscais_funciona_com_todos_os_campos_em_todos_os_modos() -> EFDResult<()>
    {
        let base = std::env::temp_dir().join(format!("efd_xlsx_full_{}", std::process::id()));
        std::fs::create_dir_all(&base)?;

        let doc = DocsFiscais {
            linhas: 2,
            arquivo_efd: Arc::from("ficticio.txt"),
            num_linha_efd: Some(42),
            estabelecimento_cnpj: Arc::from("12.ABC.345/01DE-35"),
            estabelecimento_nome: Arc::from("EMPRESA FICTICIA LTDA"),
            periodo_de_apuracao: NaiveDate::from_ymd_opt(2024, 5, 1),
            ano: Some(2024),
            trimestre: Some(2),
            mes: Some(MesesDoAno::Maio),
            tipo_de_operacao: Some(TipoDeOperacao::Entrada),
            indicador_de_origem: Some(crate::IndicadorDeOrigem::MercadoInterno),
            cod_credito: Some("101".parse().unwrap()),
            tipo_de_credito: Some(TipoDeCredito::AliquotaBasica),
            registro: Arc::from("C170"),
            cst: Some(CodigoSituacaoTributaria::CredVincExclRecTribMI),
            cfop: Some(1102),
            natureza_bc: Some(NaturezaBaseCalculo::AquisicaoBensRevenda),
            participante_cnpj: Arc::from("00.000.000/0001-91"),
            participante_cpf: Arc::from(""),
            participante_nome: Arc::from("PARTICIPANTE FICTICIO"),
            num_doc: Some(9876),
            chave_doc: Arc::from("35-2405-00.000.000/0001-91-55-001-000.000.001-100.000.001-0"),
            modelo_doc_fiscal: Arc::from("55 - Nota Fiscal Eletrônica: NF-e"),
            num_item: Some(1),
            tipo_item: Some(crate::TipoDoItem::MercadoriaParaRevenda),
            descr_item: Arc::from("ITEM FICTICIO"),
            cod_ncm: Arc::from("0123.45.67"),
            nat_operacao: Arc::from("COMPRA PARA REVENDA"),
            complementar: Arc::from("INFO FICTICIA"),
            nome_da_conta: Arc::from("CONTA FICTICIA"),
            data_emissao: NaiveDate::from_ymd_opt(2024, 5, 10),
            data_entrada: NaiveDate::from_ymd_opt(2024, 5, 12),
            valor_item: Some(dec!(1000.00)),
            valor_bc: Some(dec!(1000.00)),
            aliq_pis: Some(dec!(1.65)),
            aliq_cofins: Some(dec!(7.60)),
            valor_pis: Some(dec!(16.50)),
            valor_cofins: Some(dec!(76.00)),
            valor_iss: Some(rust_decimal::Decimal::ZERO),
            valor_bc_icms: Some(dec!(1000.00)),
            aliq_icms: Some(dec!(18.00)),
            valor_icms: Some(dec!(180.00)),
        };

        for (i, modo) in [
            ExcelMemoryMode::InMemory,
            ExcelMemoryMode::LowMemory,
            ExcelMemoryMode::ConstantMemory,
        ]
        .into_iter()
        .enumerate()
        {
            let caminho = base.join(format!("completo_{i}.xlsx"));
            write_xlsx(&caminho, std::slice::from_ref(&doc), &[], &[], modo)?;
            assert!(caminho.is_file() && std::fs::metadata(&caminho)?.len() > 0);
        }

        let _ = std::fs::remove_dir_all(&base);
        Ok(())
    }

    #[test]
    fn curto_circuito_width_max_e_validacao_de_colunas() {
        assert_eq!(
            validar_num_colunas(COLUNAS_MAX_EXCEL).unwrap(),
            COLUNAS_MAX_EXCEL as u16
        );
        assert!(validar_num_colunas(COLUNAS_MAX_EXCEL + 1).is_err());

        let gigante = DocsFiscais {
            descr_item: Arc::from("X".repeat(500)),
            ..Default::default()
        };
        let pequeno = DocsFiscais {
            descr_item: Arc::from("AB"),
            ..Default::default()
        };

        let headers = DocsFiscais::get_headers();
        let configs: Vec<(u16, FormatKey)> = headers
            .iter()
            .enumerate()
            .map(|(i, &name)| (i as u16, get_format_key(name, SheetType::ItensDocsFiscais)))
            .collect();

        let larguras = medir_larguras(&[gigante, pequeno], headers, &configs).unwrap();
        let idx_descr = headers
            .iter()
            .position(|&h| h == "Descrição do Item")
            .unwrap();
        assert!((larguras[idx_descr] - WIDTH_MAX).abs() < 1e-9);
    }
}

/// Run tests with:
/// cargo test -- --show-output excel_worksheets_tests
#[cfg(test)]
#[path = "tests/excel_worksheets_tests.rs"]
mod excel_worksheets_tests;
