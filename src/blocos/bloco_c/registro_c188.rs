use crate::{EFDError, EFDResult, ResultExt, SpedParser, StringParser, impl_reg_methods};
use compact_str::CompactString;
use std::path::Path;

const EXPECTED_FIELDS: usize = 5;
const REGISTRO: &str = "C188";

#[derive(Debug, Clone)]
pub struct RegistroC188 {
    /// Nível hierárquico
    pub nivel: u16,

    /// Organização do Arquivo da EFD Contribuições - Blocos e Registros
    pub bloco: char,

    /// Código de 4 caracteres do Registro
    pub registro: CompactString,

    /// Número da linha do arquivo Sped EFD Contribuições
    pub line_number: usize,

    pub num_proc: Option<CompactString>, // 2
    pub ind_proc: Option<CompactString>, // 3
}

impl_reg_methods!(RegistroC188);

impl SpedParser for RegistroC188 {
    type Output = RegistroC188;

    fn parse_reg(file_path: &Path, line_number: usize, fields: &[&str]) -> EFDResult<Self::Output> {
        let len: usize = fields.len();

        // O registro C188 possui 3 campos (REG, NUM_PROC, IND_PROC) + 2 delimitadores = 5.
        if len != EXPECTED_FIELDS {
            return Err(EFDError::InvalidFieldCount {
                arquivo: file_path.to_path_buf(),
                linha_num: line_number,
                registro: REGISTRO.into(),
                tamanho_esperado: EXPECTED_FIELDS,
                tamanho_encontrado: len,
            })
            .loc();
        }

        let num_proc = fields.get(2).to_compact_string();
        let ind_proc = fields.get(3).to_compact_string();

        let reg = RegistroC188 {
            nivel: 4,
            bloco: 'C',
            registro: REGISTRO.into(),
            line_number,
            num_proc,
            ind_proc,
        };

        Ok(reg)
    }
}
