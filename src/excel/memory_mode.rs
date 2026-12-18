use clap::ValueEnum;
use rust_xlsxwriter::{Workbook, Worksheet};
use serde::{Deserialize, Serialize};

use crate::EFDResult;

/// Estratégias de consumo de memória para a geração do documento Excel.
#[derive(Default, ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExcelMemoryMode {
    /// Grava as linhas progressivamente em disco: menor uso de RAM.
    ConstantMemory,
    /// Estruturas compactas com textos compartilhados: pouca RAM.
    #[default]
    LowMemory,
    /// Monta as abas em paralelo na memória: mais rápido, usa mais RAM.
    InMemory,
}

impl ExcelMemoryMode {
    /// Indica se o modo se beneficia da execução paralela do Rayon.
    #[inline]
    pub const fn is_parallel(self) -> bool {
        matches!(self, Self::InMemory)
    }

    /// Cria e associa uma planilha ao Workbook conforme o perfil de alocação.
    pub fn add_worksheet_to_workbook(self, workbook: &mut Workbook) -> EFDResult<&mut Worksheet> {
        let worksheet = match self {
            Self::ConstantMemory => workbook.add_worksheet_with_constant_memory()?,
            Self::LowMemory => workbook.add_worksheet_with_low_memory()?,
            Self::InMemory => workbook.add_worksheet(),
        };
        Ok(worksheet)
    }
}

#[cfg(test)]
#[path = "../tests/memory_mode_tests.rs"]
mod memory_mode_tests;
