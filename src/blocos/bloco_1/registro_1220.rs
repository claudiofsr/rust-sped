use crate::{
    CodigoDoCredito, EFDError, EFDResult, ResultExt, SpedParser, StringParser, ToDecimal,
    impl_reg_methods,
};
use compact_str::CompactString;
use rust_decimal::Decimal;
use std::path::Path;

const EXPECTED_FIELDS: usize = 7;
const REGISTRO: &str = "1220";

#[derive(Debug, Clone)]
pub struct Registro1220 {
    /// Nível hierárquico
    pub nivel: u16,

    /// Organização do Arquivo da EFD Contribuições - Blocos e Registros
    pub bloco: char,

    /// Código de 4 caracteres do Registro
    pub registro: CompactString,

    /// Número da linha do arquivo Sped EFD Contribuições
    pub line_number: usize,

    pub per_apu_cred: Option<CompactString>, // 2
    pub orig_cred: Option<CompactString>,    // 3
    pub cod_cred: Option<CodigoDoCredito>,   // 4
    pub vl_cred: Option<Decimal>,            // 5
}

impl_reg_methods!(Registro1220);

impl SpedParser for Registro1220 {
    type Output = Registro1220;

    fn parse_reg(file_path: &Path, line_number: usize, fields: &[&str]) -> EFDResult<Self::Output> {
        let len: usize = fields.len();

        // O registro 1220 possui 5 campos (REG, PER_APU_CRED, ORIG_CRED, COD_CRED, VL_CRED)
        // + 2 delimitadores = 7.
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

        let get_decimal = |idx: usize, field_name: &str| {
            fields
                .get(idx)
                .to_decimal(file_path, line_number, field_name)
        };

        let per_apu_cred = fields.get(2).to_compact_string();
        let orig_cred = fields.get(3).to_compact_string();
        let cod_cred = fields
            .get(4)
            .to_efd_field(file_path, line_number, "COD_CRED")?;
        let vl_cred = get_decimal(5, "VL_CRED")?;

        let reg = Registro1220 {
            nivel: 3,
            bloco: '1',
            registro: REGISTRO.into(),
            line_number,
            per_apu_cred,
            orig_cred,
            cod_cred,
            vl_cred,
        };

        Ok(reg)
    }
}
