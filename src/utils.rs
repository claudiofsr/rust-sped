use crate::{CNPJBase, DATE_FORMAT, DECIMAL_VALOR, DecimalExt, EFDResult, Mes, MesesDoAno};
use chrono::Local;
use compact_str::CompactString;
use log::LevelFilter;
use rayon::prelude::*;
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde::Serializer;
use std::{
    collections::{HashMap, HashSet},
    fmt::Display,
    fs,
    hash::Hash,
    io::Write,
    ops::AddAssign,
};
use tempfile::NamedTempFile;

/// Create a named temporary file and write some data into it
pub fn create_a_temp_file(contents: &str, read_file: bool) -> EFDResult<NamedTempFile> {
    // Create a file inside of `env::temp_dir()`.
    let mut file = NamedTempFile::new()?;

    // Write some test data to the file handle.
    file.write_all(contents.as_bytes())?;

    if read_file {
        // Reading an entire file into a String:
        let string = fs::read_to_string(file.path())?; // The '?' operator propagates errors
        println!(
            "Conteúdo do arquivo temporário [{:?}]:\n{}",
            file.path(),
            string
        );
    }

    Ok(file)
}

// ==============================================================================
// Helpers de Arquivo e Serialização
// ==============================================================================

/// Helper function to serialize Decimal as f64 (Excel Number)
pub fn serialize_decimal<S>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error>
where
    S: Serializer,
{
    let float_val = value.to_f64().ok_or_else(|| {
        <S::Error as serde::ser::Error>::custom("Decimal fora do intervalo numérico do Excel")
    })?;
    serializer.serialize_f64(float_val)
}

/// Soma que preserva a ausência: só é `None` quando nenhuma parcela existe.
pub fn somar_opt(a: Option<Decimal>, b: Option<Decimal>) -> Option<Decimal> {
    a.into_iter().chain(b).reduce(|x, y| x + y)
}

/// Helper para exibir Decimal formatado em tabelas (ausente: texto vazio)
///
/// Ver em traits.rs fn despise_small_values
pub fn display_decimal<T: DecimalExt>(valor: &T) -> String {
    valor.to_formatted_string(DECIMAL_VALOR)
}

pub fn display_mes(mes: &Option<MesesDoAno>) -> String {
    match mes {
        Some(m) => (*m as u8).to_string(),
        _ => String::new(),
    }
}

pub fn display_value<T: Display>(valor: &Option<T>) -> String {
    valor.as_ref().map(|v| v.to_string()).unwrap_or_default()
}

// ==============================================================================
// Agregações e Cálculos Genéricos
// ==============================================================================

/// Consolidação Genérica (Map-Reduce) usando Rayon.
///
/// Abstrai o padrão `filter -> map -> fold -> reduce` repetido nos arquivos.
pub fn consolidar_registros<T, K, V>(
    itens: &[T],
    filter_fn: impl Fn(&T) -> bool + Sync + Send,
    mapper_fn: impl Fn(&T) -> (K, V) + Sync + Send,
) -> HashMap<K, V>
where
    T: Sync,
    K: Hash + Eq + Send,
    V: Send + AddAssign + Default,
{
    itens
        .into_par_iter()
        //.filter(|&linha| linha.operacoes_de_entrada_ou_saida()) // 1: Entrada, 2: Saída
        //.filter(|&line| !(line.cst == Some(9) && line.registro == "C170") ) // desconsiderar: CST 9 && Registro C170
        .filter(|&x| filter_fn(x))
        .map(mapper_fn)
        .fold(HashMap::new, |mut acc, (k, v)| {
            *acc.entry(k).or_default() += v;
            acc
        })
        .reduce(HashMap::new, |mut acc, map| {
            for (k, v) in map {
                *acc.entry(k).or_default() += v;
            }
            acc
        })
}

/// Realizar somas trimestrais em paralelo de forma genérica.
///
/// Funciona tanto para ConsolidacaoCST quanto para AnaliseDosCreditos
pub fn realizar_somas_trimestrais<K, V>(mapa_original: &mut HashMap<K, V>)
where
    // Send/Sync necessários para Rayon
    K: Mes + Eq + Hash + Clone + Send + Sync, // K = Chaves
    V: Clone + AddAssign + Send + Sync,       // V = Valores
{
    somar_trimestres_com_filtro(mapa_original, |_| true);
}

/// Realiza somas trimestrais apenas para os `cnpj_base` presentes em `cnpjs`.
pub fn realizar_somas_trimestrais_por_cnpj<K, V>(
    mapa_original: &mut HashMap<K, V>,
    cnpjs: &HashSet<CompactString>,
) where
    K: Mes + CNPJBase + Eq + Hash + Clone + Send + Sync,
    V: Clone + AddAssign + Send + Sync,
{
    somar_trimestres_com_filtro(mapa_original, |chave| {
        cnpjs.contains(&chave.get_cnpj_base())
    });
}

fn somar_trimestres_com_filtro<K, V>(
    mapa_original: &mut HashMap<K, V>,
    incluir: impl Fn(&K) -> bool + Sync,
) where
    K: Mes + Eq + Hash + Clone + Send + Sync,
    V: Clone + AddAssign + Send + Sync,
{
    let somas_mensais = mapa_original
        .par_iter()
        .filter(|(chave, _)| !chave.is_total_trimestral() && incluir(chave))
        .map(|(chave, valor)| {
            let mut chave_soma_trimestral = chave.clone();
            chave_soma_trimestral.set_mes_para_total();
            (chave_soma_trimestral, valor)
        })
        .fold(HashMap::new, |mut acc, (chave, valor)| {
            acc.entry(chave)
                .and_modify(|v| *v += valor.clone())
                .or_insert_with(|| valor.clone());
            acc
        })
        .reduce(HashMap::new, |mut mapa_a, mapa_b| {
            for (k, v) in mapa_b {
                mapa_a
                    .entry(k)
                    .and_modify(|val_a| *val_a += v.clone())
                    .or_insert(v);
            }
            mapa_a
        });

    mapa_original.extend(somas_mensais);
}

// ==============================================================================
// Initialize logging in your test setup
// ==============================================================================

// Don't forget to initialize logging in your test setup if you want to see warnings
// from tests. This can be done once in a `before_each` style setup if you have one,
// or at the start of individual tests.
// For simple test cases, you can just call it once.
// However, `env_logger::init()` panics if called multiple times, so use `try_init()`
// or a `Once` guard for tests.

use std::sync::Once;
static TEST_LOGGER_INIT: Once = Once::new();

pub fn setup_logging() {
    TEST_LOGGER_INIT.call_once(|| {
        let _ = env_logger::builder()
            .format(|buf, record| {
                let ts = Local::now().format(DATE_FORMAT);
                writeln!(
                    buf,
                    "[{ts} {:5} {}] {}",
                    record.level(),
                    record.target(),
                    record.args()
                )
            })
            .filter_level(LevelFilter::Warn) // Aparecerá Warn, Error (e Info/Debug se vc mudar aqui)
            .is_test(true)
            .try_init();
    });
}

#[cfg(test)]
#[path = "tests/preservacao_zero_tests.rs"]
mod preservacao_zero_tests;

#[cfg(test)]
#[path = "tests/celulas_ausentes_tests.rs"]
mod celulas_ausentes_tests;
