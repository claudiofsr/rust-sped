//! CNPJ: 12 caracteres alfanuméricos seguidos de 2 dígitos verificadores (NT 2026.004 / Módulo 11).

use std::{borrow::Borrow, fmt, path::Path, str::FromStr, sync::Arc};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{EFDError, EFDResult, ResultExt, modulo11};

const CNPJ_LEN: usize = 14;
const CNPJ_BASE_LEN: usize = 12;

#[inline]
fn is_cnpj_separator(b: u8) -> bool {
    matches!(b, b'.' | b'/' | b'-' | b' ' | b'\t')
}

/// CNPJ em pilha (`Copy`, 14 bytes ASCII em caixa alta), suportando padrão numérico e
/// alfanumérico (`[0-9A-Z]{12}[0-9]{2}`, IN RFB nº 2.229/2024).
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Cnpj([u8; CNPJ_LEN]);

impl Cnpj {
    /// Normaliza separadores e caixa alta para CNPJ estruturalmente válido (`12` alfanuméricos + `2` dígitos),
    /// preservando inclusive documentos históricos ou de terceiros sem exigir DV matematicamente válido.
    pub fn new(valor: &str) -> Option<Self> {
        if valor.trim().is_empty() {
            return None;
        }
        let mut buf = [0u8; CNPJ_LEN];
        let mut len = 0usize;

        for b in valor.bytes() {
            if is_cnpj_separator(b) {
                continue;
            }
            if len == CNPJ_LEN {
                return None;
            }
            let norm = if len < CNPJ_BASE_LEN {
                if b.is_ascii_alphanumeric() {
                    b.to_ascii_uppercase()
                } else {
                    return None;
                }
            } else if b.is_ascii_digit() {
                b
            } else {
                return None;
            };
            buf[len] = norm;
            len += 1;
        }

        (len == CNPJ_LEN).then_some(Self(buf))
    }

    /// Constrói `Cnpj` exigindo formato estrutural e dígitos verificadores válidos (Módulo 11).
    pub fn parse_valido(valor: &str) -> EFDResult<Self> {
        let cnpj = Self::new(valor).ok_or_else(|| EFDError::InvalidCnpj(valor.to_string()))?;
        if cnpj.dv_valido() {
            Ok(cnpj)
        } else {
            Err(EFDError::InvalidCnpj(valor.to_string()))
        }
    }

    /// Retorna os 14 caracteres limpos em caixa alta.
    #[inline]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }

    /// CNPJ base (8 primeiros caracteres: `XXXXXXXX`).
    #[inline]
    pub fn base(&self) -> &str {
        &self.as_str()[..8]
    }

    /// Escreve a base `XX.XXX.XXX` em `buf`; preserva o valor original fora do padrão.
    pub fn format_base(valor: &str, buf: &mut impl fmt::Write) -> fmt::Result {
        match Self::new(valor) {
            Some(c) => {
                let s = c.as_str();
                write!(buf, "{}.{}.{}", &s[..2], &s[2..5], &s[5..8])
            }
            None => buf.write_str(valor),
        }
    }

    /// CNPJ base formatado (`XX.XXX.XXX`).
    #[inline]
    pub fn base_formatada(&self) -> String {
        let mut buf = String::new();
        let _ = Self::format_base(self.as_str(), &mut buf);
        buf
    }

    /// Ordem de estabelecimento (4 caracteres: posições `8..12`).
    #[inline]
    pub fn ordem(&self) -> &str {
        &self.as_str()[8..12]
    }

    /// Dígitos verificadores (posições `12..14`).
    #[inline]
    pub fn dv(&self) -> &str {
        &self.as_str()[12..14]
    }

    /// Escreve `AA.AAA.AAA/AAAA-DD` em qualquer `fmt::Write`; preserva o valor original fora do padrão.
    pub fn write_formatted(valor: &str, f: &mut impl fmt::Write) -> fmt::Result {
        match Self::new(valor) {
            Some(c) => {
                let s = c.as_str();
                write!(
                    f,
                    "{}.{}.{}/{}-{}",
                    &s[..2],
                    &s[2..5],
                    &s[5..8],
                    &s[8..12],
                    &s[12..14]
                )
            }
            None => f.write_str(valor),
        }
    }

    /// Escreve `AA.AAA.AAA/AAAA-DD` em `buf`; preserva o valor original fora do padrão.
    pub fn format(valor: &str, buf: &mut String) {
        buf.clear();
        let _ = Self::write_formatted(valor, buf);
    }

    /// Formatação padrão `AA.AAA.AAA/AAAA-DD` (caminhos frios).
    #[inline]
    pub fn formatado(&self) -> String {
        let mut buf = String::new();
        Self::format(self.as_str(), &mut buf);
        buf
    }

    /// Verifica se não é sequência repetida (ex.: `00000000000000`) e se os 2 DVs conferem.
    pub fn dv_valido(&self) -> bool {
        !self.0.windows(2).all(|w| w[0] == w[1])
            && (CNPJ_BASE_LEN..CNPJ_LEN)
                .all(|i| self.0[i] == b'0' + modulo11(&self.0[..i], (2u32..=9).cycle()) as u8)
    }
}

/// DV do CNPJ em ASCII (`valor = byte - b'0'`, pesos `2..=9` cíclicos da direita para a esquerda).
pub fn calcular_dv_cnpj(base: &[u8]) -> u8 {
    b'0' + modulo11(base, (2u32..=9).cycle()) as u8
}

/// Validação e normalização de campos CNPJ em registros EFD.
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
                Cnpj::parse_valido(valor)
                    .map(|cnpj| Arc::from(cnpj.as_str()))
                    .map_err(|_| EFDError::InvalidCNPJ {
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

impl AsRef<str> for Cnpj {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for Cnpj {
    #[inline]
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for Cnpj {
    type Err = EFDError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s).ok_or_else(|| EFDError::InvalidCnpj(s.to_string()))
    }
}

impl fmt::Display for Cnpj {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Cnpj {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Cnpj({})", self.formatado())
    }
}

impl Serialize for Cnpj {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Cnpj {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct CnpjVisitor;

        impl de::Visitor<'_> for CnpjVisitor {
            type Value = Cnpj;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("CNPJ de 14 caracteres")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Cnpj::new(v).ok_or_else(|| E::custom(format!("CNPJ inválido: {v}")))
            }
        }

        deserializer.deserialize_str(CnpjVisitor)
    }
}

#[cfg(test)]
#[path = "../tests/cnpj_tests.rs"]
mod cnpj_tests;
