//! Núcleo único do dígito verificador módulo 11 (Deep DRY).
//!
//! Chave de acesso, CNPJ e CPF compartilham a mesma aritmética: valor de cada
//! caractere igual a `ASCII - 48` (dígitos e letras maiúsculas), pesos da direita
//! para a esquerda, resto < 2 => 0, senão 11 - resto.

/// Dígito verificador módulo 11 de `base`, com pesos na ordem direita -> esquerda.
pub(super) fn modulo11(base: &[u8], pesos: impl IntoIterator<Item = u32>) -> u32 {
    let soma: u32 = base
        .iter()
        .rev()
        .zip(pesos)
        .map(|(&b, peso)| u32::from(b.to_ascii_uppercase().saturating_sub(b'0')) * peso)
        .sum();
    let resto = soma % 11;
    if resto < 2 { 0 } else { 11 - resto }
}

#[cfg(test)]
#[path = "../tests/dv_tests.rs"]
mod dv_tests;
