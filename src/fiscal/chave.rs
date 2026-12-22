//! Chave de acesso fiscal: 44 caracteres ASCII em pilha (`Copy`, sem alocação),
//! compatível com CNPJ numérico e alfanumérico (NT 2026.004 / IN RFB 2.229/2024).

use std::{
    borrow::Borrow, collections::HashSet, error::Error, fmt, ops::ControlFlow, str::FromStr,
};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{Cnpj, EFDError, EFDResult, ModeloDoc, modulo11};

pub const TAMANHO_CHAVE: usize = 44;

#[inline]
fn normalize_pos_byte(idx: usize, b: u8) -> Option<u8> {
    if (6..20).contains(&idx) {
        if b.is_ascii_digit() {
            Some(b)
        } else if b.is_ascii_alphabetic() {
            Some(b.to_ascii_uppercase())
        } else {
            None
        }
    } else if b.is_ascii_digit() {
        Some(b)
    } else {
        None
    }
}

#[inline]
fn is_allowed_separator(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\t' | b'\r' | b'\n' | b'.' | b'-' | b'/' | b'\'' | b'"'
    )
}

/// Chave de acesso de documento fiscal eletrônico (44 caracteres ASCII).
///
/// `Copy`: vive em pilha, sem `String` e sem clones caros. Nunca adiciona aspas ou apóstrofos.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Chave([u8; TAMANHO_CHAVE]);

impl Chave {
    /// Extrai a chave de `s`, ignorando separadores conhecidos e normalizando letras
    /// do CNPJ (`6..20`) para caixa alta. Retorna `None` se inválida.
    #[inline]
    pub fn new(s: &str) -> Option<Self> {
        if s.len() < TAMANHO_CHAVE {
            return None;
        }

        let mut buf = [0u8; TAMANHO_CHAVE];
        let mut len = 0usize;

        for b in s.bytes() {
            if is_allowed_separator(b) {
                continue;
            }
            if len == TAMANHO_CHAVE {
                return None;
            }
            buf[len] = normalize_pos_byte(len, b)?;
            len += 1;
        }

        (len == TAMANHO_CHAVE).then_some(Self(buf))
    }

    /// Converte uma sequência já isolada de exatamente 44 caracteres, sem separadores,
    /// aceitando CNPJ numérico ou alfanumérico (NT 2026.004).
    #[inline]
    pub fn from_raw(s: &str) -> Option<Self> {
        let bytes = s.as_bytes();
        if bytes.len() != TAMANHO_CHAVE {
            return None;
        }

        let mut buf = [0u8; TAMANHO_CHAVE];
        for (idx, &b) in bytes.iter().enumerate() {
            buf[idx] = normalize_pos_byte(idx, b)?;
        }
        Some(Self(buf))
    }

    /// Versão falível tipada de [`Self::as_str`].
    #[inline]
    pub fn try_as_str(&self) -> EFDResult<&str> {
        std::str::from_utf8(&self.0).map_err(|_| EFDError::InvalidKey(DVError::FormatoInvalido))
    }

    /// Os 44 caracteres limpos (em caixa alta), sem aspas e sem apóstrofos.
    #[inline]
    pub fn as_str(&self) -> &str {
        self.try_as_str().unwrap_or_default()
    }

    /// Escreve a chave pontuada em qualquer `fmt::Write`; preserva o valor original fora do padrão.
    pub fn write_formatted(valor: &str, f: &mut impl fmt::Write) -> fmt::Result {
        match Self::from_raw(valor) {
            Some(c) => {
                let s = c.as_str();
                write!(
                    f,
                    "{}-{}-{}.{}.{}/{}-{}-{}-{}-{}.{}.{}-{}.{}.{}-{}",
                    &s[0..2],
                    &s[2..6],
                    &s[6..8],
                    &s[8..11],
                    &s[11..14],
                    &s[14..18],
                    &s[18..20],
                    &s[20..22],
                    &s[22..25],
                    &s[25..28],
                    &s[28..31],
                    &s[31..34],
                    &s[34..37],
                    &s[37..40],
                    &s[40..43],
                    &s[43..]
                )
            }
            None => f.write_str(valor),
        }
    }

    /// Escreve a chave pontuada em `buf`; preserva o valor original fora do padrão.
    pub fn format(valor: &str, buf: &mut String) {
        buf.clear();
        let _ = Self::write_formatted(valor, buf);
    }

    /// Formatação pontuada para exibição (caminhos frios).
    #[inline]
    pub fn formatado(&self) -> String {
        let mut buf = String::new();
        Self::format(self.as_str(), &mut buf);
        buf
    }

    /// Código IBGE da UF emitente (posições 0..2).
    #[inline]
    pub fn uf_codigo(&self) -> &str {
        &self.as_str()[0..2]
    }

    /// Ano e mês de emissão AAMM (posições 2..6).
    #[inline]
    pub fn aamm(&self) -> &str {
        &self.as_str()[2..6]
    }

    /// CNPJ (ou CPF preenchido com zeros) do emitente (posições 6..20).
    #[inline]
    pub fn emitente_doc(&self) -> &str {
        &self.as_str()[6..20]
    }

    /// Extrai o CNPJ tipado do emitente quando estruturalmente compatível.
    #[inline]
    pub fn emitente_cnpj(&self) -> Option<Cnpj> {
        Cnpj::new(self.emitente_doc())
    }

    /// Código textual de 2 dígitos do modelo (posições 20..22).
    #[inline]
    pub fn modelo_str(&self) -> &str {
        &self.as_str()[20..22]
    }

    /// Versão falível tipada de [`Self::modelo`].
    #[inline]
    pub fn try_modelo(&self) -> EFDResult<ModeloDoc> {
        let code = self.modelo_str();
        ModeloDoc::from_code(code).ok_or_else(|| EFDError::InvalidModel(code.to_string()))
    }

    /// Modelo tipado do documento fiscal.
    #[inline]
    pub fn modelo(&self) -> ModeloDoc {
        ModeloDoc::from_bytes(self.0[20], self.0[21])
    }

    /// Série do documento fiscal (posições 22..25).
    #[inline]
    pub fn serie(&self) -> &str {
        &self.as_str()[22..25]
    }

    /// Número do documento fiscal (posições 25..34).
    #[inline]
    pub fn numero(&self) -> &str {
        &self.as_str()[25..34]
    }

    /// Forma de emissão `tpEmis` (posição 34..35).
    #[inline]
    pub fn tp_emis(&self) -> &str {
        &self.as_str()[34..35]
    }

    /// Código numérico aleatório `cNF`/`cCT` (posições 35..43).
    #[inline]
    pub fn codigo_numerico(&self) -> &str {
        &self.as_str()[35..43]
    }

    /// Dígito verificador declarado na posição 44 (`0..=9`).
    #[inline]
    pub fn dv(&self) -> u8 {
        self.0[43] - b'0'
    }

    #[inline]
    pub fn is_nfe(&self) -> bool {
        self.modelo() == ModeloDoc::Nfe55
    }

    #[inline]
    pub fn is_nfce(&self) -> bool {
        self.modelo() == ModeloDoc::Nfce65
    }

    #[inline]
    pub fn is_cte(&self) -> bool {
        self.modelo() == ModeloDoc::Cte57
    }

    #[inline]
    pub fn is_gtve(&self) -> bool {
        self.modelo() == ModeloDoc::Gtve64
    }

    #[inline]
    pub fn is_cte_os(&self) -> bool {
        self.modelo() == ModeloDoc::CteOs67
    }

    #[inline]
    pub fn is_mdfe(&self) -> bool {
        self.modelo() == ModeloDoc::Mdfe58
    }

    /// Dígito verificador (Módulo 11, ASCII - 48) correto.
    #[inline]
    pub fn dv_valido(&self) -> bool {
        validar_chave_acesso(self.as_str()).is_ok()
    }

    /// Modelo esperado e dígito verificador válido.
    #[inline]
    pub fn valida_modelo(&self, modelo: &ModeloDoc) -> bool {
        &self.modelo() == modelo && self.dv_valido()
    }
}

impl AsRef<str> for Chave {
    #[inline]
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Borrow<str> for Chave {
    #[inline]
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl FromStr for Chave {
    type Err = DVError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s.trim()).ok_or(DVError::FormatoInvalido)
    }
}

impl fmt::Display for Chave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Chave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Chave({})", self.as_str())
    }
}

impl Serialize for Chave {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Chave {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ChaveVisitor;

        impl de::Visitor<'_> for ChaveVisitor {
            type Value = Chave;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("chave de acesso fiscal de 44 caracteres")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Chave::from_raw(v)
                    .or_else(|| Chave::new(v))
                    .ok_or_else(|| E::custom(format!("chave fiscal inválida: {v}")))
            }
        }

        deserializer.deserialize_str(ChaveVisitor)
    }
}

/// Erro na validação do dígito verificador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DVError {
    FormatoInvalido,
    CaractereInvalido,
    DigitoVerificadorIncorreto,
    TamanhoInvalido,
}

impl fmt::Display for DVError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::FormatoInvalido => "formato inválido de chave de acesso (esperado 44 caracteres)",
            Self::CaractereInvalido => "caractere inválido na chave de acesso",
            Self::DigitoVerificadorIncorreto => "dígito verificador da chave de acesso incorreto",
            Self::TamanhoInvalido => "tamanho inválido para cálculo do dígito verificador",
        };
        f.write_str(msg)
    }
}

impl Error for DVError {}

/// Calcula o dígito verificador (Módulo 11, pesos cíclicos de 2 a 9) do corpo de
/// 43 caracteres, aplicando a regra oficial da NT 2026.004 (`ASCII - 48`).
pub fn calcular_dv(corpo: &str) -> Result<u32, DVError> {
    let bytes = corpo.as_bytes();
    if bytes.len() != 43 {
        return Err(DVError::TamanhoInvalido);
    }

    for (idx, &b) in bytes.iter().enumerate() {
        normalize_pos_byte(idx, b).ok_or(DVError::CaractereInvalido)?;
    }

    Ok(modulo11(bytes, (2u32..=9).cycle()))
}

/// Valida os 44 caracteres (numéricos ou CNPJ alfanumérico) e o dígito verificador da chave.
pub fn validar_chave_acesso(chave: &str) -> Result<(), DVError> {
    let Some(normalizada) = Chave::from_raw(chave) else {
        return Err(DVError::FormatoInvalido);
    };

    let s = normalizada.as_str();
    let Some((corpo, dv_str)) = s.split_at_checked(43) else {
        return Err(DVError::TamanhoInvalido);
    };

    let dv_informado = u32::from(dv_str.as_bytes()[0] - b'0');
    if calcular_dv(corpo)? == dv_informado {
        Ok(())
    } else {
        Err(DVError::DigitoVerificadorIncorreto)
    }
}

/// Percorre cada sequência isolada de exatamente 44 caracteres alfanuméricos em `s`,
/// sem alocação. Retorna `true` se o visitante interromper com `ControlFlow::Break`.
pub fn visitar_chaves(s: &str, mut visitante: impl FnMut(Chave) -> ControlFlow<()>) -> bool {
    if s.len() < TAMANHO_CHAVE {
        return false;
    }

    let bytes = s.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() {
            let inicio = i;
            while i < bytes.len() && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            if i - inicio == TAMANHO_CHAVE
                && let Some(chave) = s.get(inicio..i).and_then(Chave::from_raw)
                && visitante(chave).is_break()
            {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

/// Alguma chave isolada de `s` pertence ao filtro?
pub fn contem_chave(s: &str, filtro: &HashSet<Chave>) -> bool {
    visitar_chaves(s, |chave| {
        if filtro.contains(&chave) {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    })
}

#[cfg(test)]
#[path = "../tests/chave_tests.rs"]
mod chave_tests;
