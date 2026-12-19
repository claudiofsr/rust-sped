//! NCM: 8 caracteres alfanuméricos (posição, capítulo, subposição), sem dígito verificador.
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::{fmt, fmt::Write};

const NCM_LEN: usize = 8;

/// NCM em pilha (`Copy`, 8 bytes ASCII em caixa alta).
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Ncm([u8; NCM_LEN]);

impl Ncm {
    /// Aceita exatamente 8 caracteres alfanuméricos; preserva os demais valores via `format`.
    pub fn new(valor: &str) -> Option<Self> {
        let bytes = valor.as_bytes();
        if bytes.len() != NCM_LEN || !bytes.iter().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let mut buf = [0u8; NCM_LEN];
        for (i, &b) in bytes.iter().enumerate() {
            buf[i] = b.to_ascii_uppercase();
        }
        Some(Self(buf))
    }

    #[inline]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }

    /// Escreve `NNNN.NN.NN` em `buf`; preserva o valor original fora do padrão.
    pub fn format(valor: &str, buf: &mut String) {
        buf.clear();
        match Self::new(valor) {
            Some(n) => {
                let s = n.as_str();
                let _ = write!(buf, "{}.{}.{}", &s[..4], &s[4..6], &s[6..8]);
            }
            None => buf.push_str(valor),
        }
    }

    /// Formatação padrão `NNNN.NN.NN` (caminhos frios).
    #[inline]
    pub fn formatado(&self) -> String {
        let mut buf = String::new();
        Self::format(self.as_str(), &mut buf);
        buf
    }
}

impl fmt::Display for Ncm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Ncm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ncm({})", self.formatado())
    }
}

impl Serialize for Ncm {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Ncm {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl de::Visitor<'_> for V {
            type Value = Ncm;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("NCM de 8 caracteres")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Ncm, E> {
                Ncm::new(v).ok_or_else(|| E::custom(format!("NCM inválido: {v}")))
            }
        }
        deserializer.deserialize_str(V)
    }
}
