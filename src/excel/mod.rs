//! # Geração de planilhas Excel
//!
//! Larguras por métricas reais (`auto_fit`), estilos e regras de exibição (`format`),
//! estratégias de memória (`memory_mode`), bloqueio de transbordamento
//! (`overflow_guard`), orquestração de dados (`all_data`) e escrita (`writer`).

mod all_data;
mod auto_fit;
mod format;
mod memory_mode;
mod overflow_guard;
mod writer;

pub use all_data::*;
pub use auto_fit::*;
pub use format::*;
pub use memory_mode::*;
pub use overflow_guard::*;
pub use writer::*;
