//! # Tipos-Valor e Regras de Identificação Fiscal
//!
//! Agrupa os tipos canônicos do domínio fiscal (`Cnpj`, `Cpf`, `Chave`, `ModeloDoc`),
//! mantendo o núcleo aritmético `dv` encapsulado internamente neste módulo.

mod chave;
mod cnpj;
mod cpf;
mod dv;
mod modelo_doc;
mod ncm;

pub use self::{chave::*, cnpj::*, cpf::*, dv::*, modelo_doc::*, ncm::*};
