//! # Container de Dados do Excel
//!
//! Orquestra as três coleções exportadas, oferecendo montagem concorrente em
//! memória via Rayon (`InMemory`) ou escrita sequencial direta (`LowMemory`/`ConstantMemory`).

use std::sync::Arc;

use indicatif::MultiProgress;
use rust_xlsxwriter::{Workbook, Worksheet};

use super::{
    ExcelMemoryMode, FormatRegistry, SheetType, process_sheet_type, process_sheet_type_sequential,
};
use crate::{AnaliseDosCreditos, ConsolidacaoCST, DocsFiscais, EFDResult};

/// Container unificado com fatias imutáveis das três coleções do relatório.
pub struct AllData<'a> {
    pub efd: &'a [DocsFiscais],
    pub cst: &'a [ConsolidacaoCST],
    pub nat: &'a [AnaliseDosCreditos],
}

impl<'a> AllData<'a> {
    pub const fn new(
        efd: &'a [DocsFiscais],
        cst: &'a [ConsolidacaoCST],
        nat: &'a [AnaliseDosCreditos],
    ) -> Self {
        Self { efd, cst, nat }
    }

    pub fn generate_worksheets_in_parallel(
        &self,
        registry: &Arc<FormatRegistry>,
        multiprogressbar: &MultiProgress,
    ) -> EFDResult<Vec<Worksheet>> {
        let mut res_efd: EFDResult<Vec<Worksheet>> = Ok(Vec::new());
        let mut res_cst: EFDResult<Vec<Worksheet>> = Ok(Vec::new());
        let mut res_nat: EFDResult<Vec<Worksheet>> = Ok(Vec::new());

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

        let mut worksheets = res_efd?;
        worksheets.extend(res_cst?);
        worksheets.extend(res_nat?);

        Ok(worksheets)
    }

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
