//! # Módulo de Geração de Planilhas Excel
//!
//! Orquestra a exportação das abas para XLSX conforme a estratégia de memória,
//! delegando larguras para [`auto_fit`] (antes da escrita das linhas) e o
//! bloqueio de transbordamento visual para [`overflow_guard`].

use std::{fs::File, io::BufWriter, path::Path, sync::Arc};

use claudiofsr_lib::get_style;
use indicatif::{MultiProgress, ProgressBar};
use rayon::prelude::*;
use rust_xlsxwriter::{Table, Worksheet, workbook::Workbook};
use serde::{Deserialize, Serialize};

use super::{
    AllData, ColumnFormat, ExcelExtension, ExcelMemoryMode, FONT_SIZE, FormatKey, FormatRegistry,
    HEADER_FONT_SIZE, MAX_NUMBER_OF_ROWS, RowGuard, RowStyle, SheetType, auto_fit, get_format_key,
    get_properties, validar_num_colunas,
};
use crate::{
    AnaliseDosCreditos, BUFFER_CAPACITY, ConsolidacaoCST, DocsFiscais, EFDError, EFDResult,
    ResultExt,
};

/// Ponto de entrada para gerar a planilha Excel principal.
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

    let all_data = AllData::new(data_efd, data_cst, data_nat);
    let buffer = BufWriter::with_capacity(BUFFER_CAPACITY, file);
    let mut workbook = Workbook::new();
    workbook.set_properties(&get_properties()?);

    let registry = Arc::new(FormatRegistry::new());

    if memory_mode.is_parallel() {
        all_data
            .generate_worksheets_in_parallel(&registry, multiprogressbar)?
            .into_iter()
            .for_each(|worksheet| {
                workbook.push_worksheet(worksheet);
            });
    } else {
        all_data.write_sequentially_to_workbook(
            &mut workbook,
            &registry,
            multiprogressbar,
            memory_mode,
        )?;
    }

    workbook.save_to_writer(buffer)?;
    Ok(())
}

/// Processa uma fatia de dados em abas do Excel em paralelo.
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

#[inline]
pub fn obter_nome_da_aba(sheet_type: SheetType, k: usize) -> String {
    if k == 0 {
        sheet_type.as_str().to_string()
    } else {
        format!("{} {}", sheet_type.as_str(), k + 1)
    }
}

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

    let col_configs: Vec<(u16, FormatKey)> = headers
        .iter()
        .enumerate()
        .map(|(i, &name)| (i as u16, get_format_key(name, sheet_type)))
        .collect();
    let kinds: Vec<ColumnFormat> = col_configs
        .iter()
        .map(|&(_, key)| key.coluna_format())
        .collect();

    setup_worksheet(worksheet, num_cols, num_lines, &col_configs, registry)?;

    // Define larguras antes de gravar linhas (em ConstantMemory, `<cols>` é persistido antes dos dados).
    auto_fit(
        worksheet,
        lines,
        headers,
        &kinds,
        FONT_SIZE,
        HEADER_FONT_SIZE,
    )?;

    worksheet.deserialize_headers::<T>(0, 0)?;

    let delta: usize = (num_lines / 100).max(1) as usize;
    let delta_u64: u64 = delta.try_into()?;
    let mut row_buf = String::with_capacity(128);

    lines
        .iter()
        .enumerate()
        .try_for_each(|(idx, line)| -> EFDResult<()> {
            let row_idx = (idx + 1) as u32;
            let style = line.row_style();

            if !line.escrever_linha_excel(worksheet, row_idx, &kinds, &mut row_buf)? {
                worksheet.serialize(&RowGuard::new(line, headers, &kinds))?;
            }

            if style != RowStyle::Default {
                for (col_idx, f_key) in &col_configs {
                    if let Some(fmt) = registry.get_format(*f_key, style) {
                        worksheet.set_cell_format(row_idx, *col_idx, fmt)?;
                    }
                }
            }

            if idx.is_multiple_of(delta) {
                progressbar.inc(delta_u64);
            }

            Ok(())
        })?;

    Ok(())
}

pub(crate) fn process_sheet_type_sequential<'de, T>(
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
        let worksheet = memory_mode.add_worksheet_to_workbook(workbook)?;
        worksheet.set_name(&name)?;
        populate_worksheet_data(worksheet, chunk, sheet_type, registry, &progressbar)?;
    }

    progressbar.finish();
    Ok(())
}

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
