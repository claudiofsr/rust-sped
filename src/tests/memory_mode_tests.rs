use rust_xlsxwriter::Workbook;

use super::ExcelMemoryMode;
use crate::EFDResult;

#[test]
fn padrao_e_low_memory_e_apenas_in_memory_e_paralelo() {
    assert_eq!(ExcelMemoryMode::default(), ExcelMemoryMode::LowMemory);
    assert!(ExcelMemoryMode::InMemory.is_parallel());
    assert!(!ExcelMemoryMode::LowMemory.is_parallel());
    assert!(!ExcelMemoryMode::ConstantMemory.is_parallel());
}

#[test]
fn cada_modo_cria_planilha_nomeavel() -> EFDResult<()> {
    for modo in [
        ExcelMemoryMode::ConstantMemory,
        ExcelMemoryMode::LowMemory,
        ExcelMemoryMode::InMemory,
    ] {
        let mut workbook = Workbook::new();
        modo.add_worksheet_to_workbook(&mut workbook)?
            .set_name("Itens de Docs Fiscais")?;
        assert!(!workbook.save_to_buffer()?.is_empty());
    }
    Ok(())
}
