//! CNPJ: 12 caracteres alfanuméricos seguidos de 2 dígitos verificadores (módulo 11).

use std::{path::Path, sync::Arc};

use crate::{EFDError, EFDResult, ResultExt};

const CNPJ_LEN: usize = 14;
const CNPJ_BASE_LEN: usize = 12;

/// Validação e normalização de campos CNPJ.
pub trait ToCNPJ {
    /// Retorna o CNPJ normalizado, `None` se o campo estiver vazio, ou erro se inválido.
    fn to_optional_cnpj(
        &self,
        file_path: &Path,
        line_number: usize,
        registro: &str,
        field_name: &str,
    ) -> EFDResult<Option<Arc<str>>>;

    /// Versão obrigatória: o campo vazio é um erro.
    fn to_cnpj(
        &self,
        file_path: &Path,
        line_number: usize,
        registro: &str,
        field_name: &str,
    ) -> EFDResult<Arc<str>> {
        self.to_optional_cnpj(file_path, line_number, registro, field_name)?
            .map_loc(|_| EFDError::KeyNotFound(field_name.to_string()))
    }
}

impl<T: AsRef<str>> ToCNPJ for Option<T> {
    fn to_optional_cnpj(
        &self,
        file_path: &Path,
        line_number: usize,
        registro: &str,
        field_name: &str,
    ) -> EFDResult<Option<Arc<str>>> {
        self.as_ref()
            .map(AsRef::as_ref)
            .filter(|valor| !valor.trim().is_empty())
            .map(|valor| {
                normalizar_cnpj(valor)
                    .and_then(|cnpj| std::str::from_utf8(&cnpj).ok().map(Arc::from))
                    .ok_or_else(|| EFDError::InvalidCNPJ {
                        arquivo: file_path.to_path_buf(),
                        linha_num: line_number,
                        registro: registro.to_string(),
                        campo_nome: field_name.to_string(),
                        cnpj: valor.to_string(),
                    })
                    .loc()
            })
            .transpose()
    }
}

/// Remove os separadores usuais, converte para maiúsculas e confere os DVs.
fn normalizar_cnpj(valor: &str) -> Option<[u8; CNPJ_LEN]> {
    let mut cnpj = [0; CNPJ_LEN];
    let mut len = 0;

    for byte in valor.bytes() {
        match byte {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' => {
                // get_mut(len)? encerra a função se aparecer um 15º caractere.
                *cnpj.get_mut(len)? = byte.to_ascii_uppercase();
                len += 1;
            }
            b'.' | b'/' | b'-' | b' ' | b'\t' => {}
            _ => return None,
        }
    }

    (len == CNPJ_LEN && dvs_validos(&cnpj)).then_some(cnpj)
}

/// Cada DV é calculado sobre todos os caracteres que o antecedem.
fn dvs_validos(cnpj: &[u8; CNPJ_LEN]) -> bool {
    (CNPJ_BASE_LEN..CNPJ_LEN).all(|i| cnpj[i] == calcular_dv(&cnpj[..i]))
}

/// DV em ASCII: valor de cada caractere = ASCII - 48; pesos 2..=9 da direita para a esquerda.
/// Pré-condição: `base` contém somente `0-9` e `A-Z`.
fn calcular_dv(base: &[u8]) -> u8 {
    let soma: u32 = base
        .iter()
        .rev()
        .zip((2..=9).cycle())
        .map(|(&byte, peso)| u32::from(byte - b'0') * peso)
        .sum();

    match soma % 11 {
        0 | 1 => b'0',
        resto => b'0' + (11 - resto) as u8,
    }
}

/// Formata 14 caracteres como `AA.AAA.AAA/AAAA-DD`; qualquer outro valor é preservado.
pub(crate) fn formatar_cnpj(valor: &str) -> String {
    if valor.len() != CNPJ_LEN || !valor.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return valor.to_string();
    }

    let v = valor.to_ascii_uppercase();
    format!(
        "{}.{}.{}/{}-{}",
        &v[..2],
        &v[2..5],
        &v[5..8],
        &v[8..12],
        &v[12..]
    )
}

#[cfg(test)]
#[path = "tests/cnpj_tests.rs"]
mod cnpj_tests;
