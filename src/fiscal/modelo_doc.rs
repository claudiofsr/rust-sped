//! # Catálogo Oficial de Modelos de Documentos Fiscais (Tabela 4.1.1 SPED / DF-e)
//!
//! Unifica a classificação de modelos fiscais (posições `20..22` da chave de acesso
//! e campo `COD_MOD` dos registros SPED), preservando códigos atípicos em
//! [`ModeloDoc::Outro`] sem inventar valores nem duplicar enums.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{Chave, EFDError};

/// Modelo oficial de documento fiscal eletrônico ou convencional (Tabela 4.1.1 SPED / DF-e).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ModeloDoc {
    #[serde(rename = "01")]
    NotaFiscal01,
    #[serde(rename = "1B")]
    NotaFiscalAvulsa1B,
    #[serde(rename = "02")]
    NotaConsumidor02,
    #[serde(rename = "2D")]
    CupomFiscal2D,
    #[serde(rename = "2E")]
    BilhetePassagemEcf2E,
    #[serde(rename = "04")]
    NotaProdutor04,
    #[serde(rename = "06")]
    EnergiaEletrica06,
    #[serde(rename = "07")]
    ServicoTransporte07,
    #[serde(rename = "08")]
    Ctrc08,
    #[serde(rename = "8B")]
    CtrcAvulso8B,
    #[serde(rename = "09")]
    Ctac09,
    #[serde(rename = "10")]
    ConhecimentoAereo10,
    #[serde(rename = "11")]
    Ctfc11,
    #[serde(rename = "13")]
    BilheteRodoviario13,
    #[serde(rename = "14")]
    BilheteAquaviario14,
    #[serde(rename = "15")]
    BilheteNotaBagagem15,
    #[serde(rename = "16")]
    BilheteFerroviario16,
    #[serde(rename = "17")]
    DespachoTransporte17,
    #[serde(rename = "18")]
    ResumoMovimentoDiario18,
    #[serde(rename = "20")]
    OrdemColetaCargas20,
    #[serde(rename = "21")]
    Comunicacao21,
    #[serde(rename = "22")]
    Telecomunicacao22,
    #[serde(rename = "23")]
    Gnre23,
    #[serde(rename = "24")]
    AutorizacaoCarregamento24,
    #[serde(rename = "25")]
    ManifestoCarga25,
    #[serde(rename = "26")]
    Ctmc26,
    #[serde(rename = "27")]
    Nfft27,
    #[serde(rename = "28")]
    GasCanalizado28,
    #[serde(rename = "29")]
    AguaCanalizada29,
    #[serde(rename = "30")]
    BilhetePassageiro30,
    #[serde(rename = "55")]
    Nfe55,
    #[serde(rename = "57")]
    Cte57,
    #[serde(rename = "58")]
    Mdfe58,
    #[serde(rename = "59")]
    CfeSat59,
    #[serde(rename = "60")]
    CfeEcf60,
    #[serde(rename = "62")]
    Nfcom62,
    #[serde(rename = "63")]
    Bpe63,
    #[serde(rename = "64")]
    Gtve64,
    #[serde(rename = "65")]
    Nfce65,
    #[serde(rename = "66")]
    Nf3e66,
    #[serde(rename = "67")]
    CteOs67,
    #[serde(rename = "75")]
    Nfag75,
    #[serde(rename = "76")]
    Nfgas76,
    #[serde(rename = "77")]
    NfeAbi77,
    #[serde(rename = "99")]
    Dce99,
    /// Código atípico ou não catalogado (preservado sem distorção).
    Outro(String),
}

impl ModeloDoc {
    /// Normaliza um código de modelo (`"1"` -> `"01"`, `"8b"` -> `"8B"`), retornando `None` se vazio.
    pub fn normalize_code(raw: &str) -> Option<String> {
        let trimmed = raw.trim().to_ascii_uppercase();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed.len() == 1 && trimmed.bytes().all(|b| b.is_ascii_digit()) {
            Some(format!("0{trimmed}"))
        } else {
            Some(trimmed)
        }
    }

    fn from_normalized_code(code: &str) -> Self {
        match code {
            "01" => Self::NotaFiscal01,
            "1B" => Self::NotaFiscalAvulsa1B,
            "02" => Self::NotaConsumidor02,
            "2D" => Self::CupomFiscal2D,
            "2E" => Self::BilhetePassagemEcf2E,
            "04" => Self::NotaProdutor04,
            "06" => Self::EnergiaEletrica06,
            "07" => Self::ServicoTransporte07,
            "08" => Self::Ctrc08,
            "8B" => Self::CtrcAvulso8B,
            "09" => Self::Ctac09,
            "10" => Self::ConhecimentoAereo10,
            "11" => Self::Ctfc11,
            "13" => Self::BilheteRodoviario13,
            "14" => Self::BilheteAquaviario14,
            "15" => Self::BilheteNotaBagagem15,
            "16" => Self::BilheteFerroviario16,
            "17" => Self::DespachoTransporte17,
            "18" => Self::ResumoMovimentoDiario18,
            "20" => Self::OrdemColetaCargas20,
            "21" => Self::Comunicacao21,
            "22" => Self::Telecomunicacao22,
            "23" => Self::Gnre23,
            "24" => Self::AutorizacaoCarregamento24,
            "25" => Self::ManifestoCarga25,
            "26" => Self::Ctmc26,
            "27" => Self::Nfft27,
            "28" => Self::GasCanalizado28,
            "29" => Self::AguaCanalizada29,
            "30" => Self::BilhetePassageiro30,
            "55" => Self::Nfe55,
            "57" => Self::Cte57,
            "58" => Self::Mdfe58,
            "59" => Self::CfeSat59,
            "60" => Self::CfeEcf60,
            "62" => Self::Nfcom62,
            "63" => Self::Bpe63,
            "64" => Self::Gtve64,
            "65" => Self::Nfce65,
            "66" => Self::Nf3e66,
            "67" => Self::CteOs67,
            "75" => Self::Nfag75,
            "76" => Self::Nfgas76,
            "77" => Self::NfeAbi77,
            "99" => Self::Dce99,
            _ => Self::Outro(code.to_string()),
        }
    }

    /// Constrói [`ModeloDoc`] a partir do código literal do modelo (`COD_MOD`).
    pub fn from_code(raw: &str) -> Option<Self> {
        Self::normalize_code(raw).map(|code| Self::from_normalized_code(&code))
    }

    /// Constrói [`ModeloDoc`] de forma infalível a partir de 2 bytes ASCII.
    pub fn from_bytes(b0: u8, b1: u8) -> Self {
        let bytes = [b0.to_ascii_uppercase(), b1.to_ascii_uppercase()];
        let code = std::str::from_utf8(&bytes).unwrap_or("00");
        Self::from_normalized_code(code)
    }

    /// Extrai o [`ModeloDoc`] de uma chave de acesso de 44 caracteres via [`Chave`].
    pub fn from_chave(chave: &str) -> Option<Self> {
        Chave::from_raw(chave.trim()).map(|c| c.modelo())
    }

    /// Código canônico de 2 caracteres do modelo.
    pub fn code(&self) -> &str {
        match self {
            Self::NotaFiscal01 => "01",
            Self::NotaFiscalAvulsa1B => "1B",
            Self::NotaConsumidor02 => "02",
            Self::CupomFiscal2D => "2D",
            Self::BilhetePassagemEcf2E => "2E",
            Self::NotaProdutor04 => "04",
            Self::EnergiaEletrica06 => "06",
            Self::ServicoTransporte07 => "07",
            Self::Ctrc08 => "08",
            Self::CtrcAvulso8B => "8B",
            Self::Ctac09 => "09",
            Self::ConhecimentoAereo10 => "10",
            Self::Ctfc11 => "11",
            Self::BilheteRodoviario13 => "13",
            Self::BilheteAquaviario14 => "14",
            Self::BilheteNotaBagagem15 => "15",
            Self::BilheteFerroviario16 => "16",
            Self::DespachoTransporte17 => "17",
            Self::ResumoMovimentoDiario18 => "18",
            Self::OrdemColetaCargas20 => "20",
            Self::Comunicacao21 => "21",
            Self::Telecomunicacao22 => "22",
            Self::Gnre23 => "23",
            Self::AutorizacaoCarregamento24 => "24",
            Self::ManifestoCarga25 => "25",
            Self::Ctmc26 => "26",
            Self::Nfft27 => "27",
            Self::GasCanalizado28 => "28",
            Self::AguaCanalizada29 => "29",
            Self::BilhetePassageiro30 => "30",
            Self::Nfe55 => "55",
            Self::Cte57 => "57",
            Self::Mdfe58 => "58",
            Self::CfeSat59 => "59",
            Self::CfeEcf60 => "60",
            Self::Nfcom62 => "62",
            Self::Bpe63 => "63",
            Self::Gtve64 => "64",
            Self::Nfce65 => "65",
            Self::Nf3e66 => "66",
            Self::CteOs67 => "67",
            Self::Nfag75 => "75",
            Self::Nfgas76 => "76",
            Self::NfeAbi77 => "77",
            Self::Dce99 => "99",
            Self::Outro(c) => c.as_str(),
        }
    }

    /// Descrição oficial conforme Tabela 4.1.1 do SPED / DF-e (`None` se atípico).
    pub const fn descricao(&self) -> Option<&'static str> {
        match self {
            Self::NotaFiscal01 => Some("Nota Fiscal"),
            Self::NotaFiscalAvulsa1B => Some("Nota Fiscal Avulsa"),
            Self::NotaConsumidor02 => Some("Nota Fiscal de Venda a Consumidor"),
            Self::CupomFiscal2D => Some("Cupom Fiscal emitido por ECF"),
            Self::BilhetePassagemEcf2E => Some("Bilhete de Passagem emitido por ECF"),
            Self::NotaProdutor04 => Some("Nota Fiscal de Produtor"),
            Self::EnergiaEletrica06 => Some("Nota Fiscal / Conta de Energia Elétrica"),
            Self::ServicoTransporte07 => Some("Nota Fiscal de Serviço de Transporte"),
            Self::Ctrc08 => Some("Conhecimento de Transporte Rodoviário de Cargas"),
            Self::CtrcAvulso8B => Some("Conhecimento de Transporte de Cargas Avulso"),
            Self::Ctac09 => Some("Conhecimento de Transporte Aquaviário de Cargas"),
            Self::ConhecimentoAereo10 => Some("Conhecimento Aéreo"),
            Self::Ctfc11 => Some("Conhecimento de Transporte Ferroviário de Cargas"),
            Self::BilheteRodoviario13 => Some("Bilhete de Passagem Rodoviário"),
            Self::BilheteAquaviario14 => Some("Bilhete de Passagem Aquaviário"),
            Self::BilheteNotaBagagem15 => Some("Bilhete de Passagem e Nota de Bagagem"),
            Self::BilheteFerroviario16 => Some("Bilhete de Passagem Ferroviário"),
            Self::DespachoTransporte17 => Some("Despacho de Transporte"),
            Self::ResumoMovimentoDiario18 => Some("Resumo de Movimento Diário"),
            Self::OrdemColetaCargas20 => Some("Ordem de Coleta de Cargas"),
            Self::Comunicacao21 => Some("Nota Fiscal de Serviço de Comunicação"),
            Self::Telecomunicacao22 => Some("Nota Fiscal de Serviço de Telecomunicação"),
            Self::Gnre23 => Some("GNRE"),
            Self::AutorizacaoCarregamento24 => Some("Autorização de Carregamento e Transporte"),
            Self::ManifestoCarga25 => Some("Manifesto de Carga"),
            Self::Ctmc26 => Some("Conhecimento de Transporte Multimodal de Cargas"),
            Self::Nfft27 => Some("Nota Fiscal de Transporte Ferroviário de Cargas"),
            Self::GasCanalizado28 => Some("Nota Fiscal / Conta de Fornecimento de Gás Canalizado"),
            Self::AguaCanalizada29 => {
                Some("Nota Fiscal / Conta de Fornecimento de Água Canalizada")
            }
            Self::BilhetePassageiro30 => Some("Bilhete / Recibo do Passageiro"),
            Self::Nfe55 => Some("Nota Fiscal Eletrônica: NF-e"),
            Self::Cte57 => Some("Conhecimento de Transporte Eletrônico: CT-e"),
            Self::Mdfe58 => Some("Manifesto Eletrônico de Documentos Fiscais: MDF-e"),
            Self::CfeSat59 => Some("Cupom Fiscal Eletrônico: CF-e (CF-e-SAT)"),
            Self::CfeEcf60 => Some("Cupom Fiscal Eletrônico: CF-e-ECF"),
            Self::Nfcom62 => {
                Some("Nota Fiscal Fatura de Serviços de Comunicação Eletrônica: NFCom")
            }
            Self::Bpe63 => Some("Bilhete de Passagem Eletrônico: BP-e"),
            Self::Gtve64 => Some("Guia de Transporte de Valores Eletrônica: GTV-e"),
            Self::Nfce65 => Some("Nota Fiscal Eletrônica ao Consumidor Final: NFC-e"),
            Self::Nf3e66 => Some("Nota Fiscal de Energia Elétrica Eletrônica: NF3e"),
            Self::CteOs67 => {
                Some("Conhecimento de Transporte Eletrônico para Outros Serviços: CT-e OS")
            }
            Self::Nfag75 => Some("Nota Fiscal de Água e Saneamento Eletrônica: NFAg"),
            Self::Nfgas76 => Some("Nota Fiscal Eletrônica do Gás: NFGas"),
            Self::NfeAbi77 => Some("Nota Fiscal Eletrônica de Alienação de Bens Imóveis: NF-e ABI"),
            Self::Dce99 => Some("Declaração de Conteúdo Eletrônica: DC-e / Outros"),
            Self::Outro(_) => None,
        }
    }

    /// Escreve `"COD - Descrição"` em qualquer `fmt::Write`, em pilha e sem alocar no heap.
    pub fn write_formatted(valor: &str, f: &mut impl fmt::Write) -> fmt::Result {
        let trimmed = valor.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        if trimmed.len() > 2 || !trimmed.is_ascii() {
            return f.write_str(valor);
        }
        let bytes = trimmed.as_bytes();
        let mut code = [0u8; 2];
        let n = if bytes.len() == 1 && bytes[0].is_ascii_digit() {
            code[0] = b'0';
            code[1] = bytes[0];
            2
        } else {
            for (i, &b) in bytes.iter().enumerate() {
                code[i] = b.to_ascii_uppercase();
            }
            bytes.len()
        };
        let codigo = std::str::from_utf8(&code[..n]).unwrap_or(trimmed);
        f.write_str(codigo)?;
        if let Some(descricao) = Self::from_normalized_code(codigo).descricao() {
            f.write_str(" - ")?;
            f.write_str(descricao)?;
        }
        Ok(())
    }

    /// Escreve `"COD - Descrição"` em `buf`; preserva valores já descritivos ou atípicos.
    /// Códigos catalogados são resolvidos em pilha, sem alocação no heap.
    pub fn format(valor: &str, buf: &mut String) {
        buf.clear();
        let _ = Self::write_formatted(valor, buf);
    }

    /// Retorna `"COD - Descrição"` para modelos catalogados, ou o código literal se atípico.
    pub fn descricao_com_codigo(&self) -> String {
        let mut buf = String::new();
        Self::format(self.code(), &mut buf);
        buf
    }

    /// Indica se o código representa um Documento Fiscal Eletrônico (DF-e) com chave de 44 caracteres.
    pub const fn is_dfe_eletronico(&self) -> bool {
        matches!(
            self,
            Self::Nfe55
                | Self::Cte57
                | Self::Mdfe58
                | Self::CfeSat59
                | Self::CfeEcf60
                | Self::Nfcom62
                | Self::Bpe63
                | Self::Gtve64
                | Self::Nfce65
                | Self::Nf3e66
                | Self::CteOs67
                | Self::Nfag75
                | Self::Nfgas76
                | Self::NfeAbi77
                | Self::Dce99
        )
    }

    /// Grupo de partição usado pelo modo `--keys -y`.
    pub fn particao_chave(&self) -> Self {
        match self {
            Self::Nfe55 => Self::Nfe55,
            Self::Cte57 => Self::Cte57,
            Self::Mdfe58 => Self::Mdfe58,
            Self::Nfce65 => Self::Nfce65,
            Self::CteOs67 => Self::CteOs67,
            _ => Self::Outro("OUTROS".to_string()),
        }
    }

    /// Sigla usada nos arquivos e resumos de `--keys` (`NFe`, `CTe`, ...).
    pub const fn sigla_particao(&self) -> &'static str {
        match self {
            Self::Nfe55 => "NFe",
            Self::Cte57 => "CTe",
            Self::Mdfe58 => "MDFe",
            Self::Nfce65 => "NFCe",
            Self::CteOs67 => "CTeOS",
            _ => "OUTROS",
        }
    }

    /// Siglas válidas de partição em `--keys` (fonte única para filtro de arquivos antigos).
    pub const SIGLAS_PARTICAO: [&'static str; 6] =
        ["NFe", "CTe", "MDFe", "NFCe", "CTeOS", "OUTROS"];
}

impl FromStr for ModeloDoc {
    type Err = EFDError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::from_code(s).ok_or_else(|| EFDError::InvalidModel(s.to_string()))
    }
}

impl fmt::Display for ModeloDoc {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[cfg(test)]
#[path = "../tests/modelo_doc_tests.rs"]
mod modelo_doc_tests;
