use super::*;
use crate::SpedParser;
use std::path::Path;

#[test]
fn sped_file_merge_take_ordenacao_e_erros_de_busca() -> EFDResult<()> {
    let path = Path::new("ficticio.txt");

    let r0001 = Registro0001::parse_reg(path, 5, &["", "0001", "0", ""])?;
    let rc001_a = RegistroC001::parse_reg(path, 20, &["", "C001", "0", ""])?;
    let rc001_b = RegistroC001::parse_reg(path, 10, &["", "C001", "0", ""])?;
    let r9999 = Registro9999::parse_reg(path, 30, &["", "9999", "30", ""])?;

    let mut a = SpedFile::new();
    a.add_record(SpedRecord::Bloco0(Box::new(Bloco0::R0001(r0001))));
    a.add_record(SpedRecord::BlocoC(Box::new(BlocoC::RC001(rc001_a))));

    let mut b = SpedFile::new();
    b.add_record(SpedRecord::BlocoC(Box::new(BlocoC::RC001(rc001_b))));
    b.add_record(SpedRecord::Bloco9(Box::new(Bloco9::R9999(r9999))));

    a.merge(b);
    a.sort_records_by_line_number();

    let linhas_c: Vec<usize> = a.get_bloco_c().iter().map(|r| r.line_number()).collect();
    assert_eq!(linhas_c, vec![10, 20]);

    let bloco_0 = a.take_bloco_0();
    assert_eq!(bloco_0.len(), 1);
    assert!(a.bloco_0.is_empty());

    let reg_9999 = a.obter_registro::<Registro9999>("9999")?;
    assert_eq!(reg_9999.qtd_lin, Some(30));

    let cast_err = a.obter_registro::<Registro0000>("9999").unwrap_err();
    assert!(matches!(cast_err.flatten(), EFDError::RecordCastError(r) if r == "9999"));

    let not_found = a.obter_registro::<Registro0000>("0000").unwrap_err();
    assert!(matches!(not_found.flatten(), EFDError::RecordNotFound(r) if r == "0000"));
    Ok(())
}
