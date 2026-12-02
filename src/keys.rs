//! Modo `--keys` (`-k`): extrai as chaves dos documentos fiscais.
//!
//! * Sem `--keys-lines` (`-y`): grava todas as chaves em `novo/chaves.txt`, sem particionamento.
//! * Com `--keys-lines N` (`-y N`): segrega por tipo de documento (NFe, CTe, MDFe, NFCe, CTeOS
//!   e OUTROS), cada arquivo com no máximo `N` linhas (`chaves-nfe-parte01.txt`, ...), com
//!   padding dinâmico de zeros conforme o máximo de partições (`01`..`99`, `001`..`999`, ...).
//!
//! Garantias:
//! * chaves de 44 dígitos numéricos (campos vazios/inválidos são ignorados);
//! * únicas (uma chave aparece uma vez, não uma vez por item) e em ordem crescente;
//! * o tipo vem do modelo da chave (posições 21 e 22): 55 NFe, 57 CTe, 58 MDFe,
//!   65 NFCe, 67 CTeOS; qualquer outro modelo vai para `OUTROS`;
//! * respeita `-e` (`--excluir-saidas`) e `-o` (`--operacoes-de-creditos`), com a
//!   mesma regra de `should_keep_record` usada nos arquivos Excel/CSV;
//! * as barras de progresso são desenhadas em stderr; em stdout vai somente o resumo;
//! * funciona no modo padrão e no modo `--stream`: nos dois, cada arquivo EFD é
//!   analisado e descartado, retendo apenas o conjunto de chaves. No `--stream`
//!   o número de arquivos simultâneos respeita o orçamento de RAM;
//! * arquivos de chaves de execuções anteriores (`chaves.txt` e `chaves-*-parteNN.txt`)
//!   são removidos antes de gravar, para que nunca sobrem arquivos antigos misturados.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
};

use indicatif::MultiProgress;

use crate::{
    AppConfig, DocsFiscais, EFDError, EFDResult, ResultExt, analyze_all::should_keep_record,
    analyze_one_file, spill::planejar_workers,
};

/// Nº de dígitos da chave de acesso de um documento fiscal eletrônico.
pub const TAMANHO_CHAVE: usize = 44;

/// Posições (base 0) do modelo do documento dentro da chave: 21º e 22º dígitos.
const INICIO_MODELO: usize = 20;
const FIM_MODELO: usize = 22;

/// Nome do arquivo único quando `--keys` é usado sem `--keys-lines` (`-y`).
pub const ARQUIVO_CHAVES_UNICO: &str = "chaves.txt";

/// Partes do nome dos arquivos de saída: `chaves-<tipo>-parte<NN>.txt`.
const PREFIXO_ARQUIVO: &str = "chaves-";
const SEPARADOR_PARTE: &str = "-parte";
const EXTENSAO_ARQUIVO: &str = ".txt";

/// Tipo de documento fiscal eletrônico, identificado pelo modelo da chave de acesso.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TipoChave {
    Nfe,
    Cte,
    Mdfe,
    Nfce,
    CteOs,
    Outros,
}

/// Fonte única dos tipos: (tipo, modelo, sigla). A ordem segue a do enum (`tipo as usize`).
const TABELA: [(TipoChave, &str, &str); 6] = [
    (TipoChave::Nfe, "55", "NFe"),
    (TipoChave::Cte, "57", "CTe"),
    (TipoChave::Mdfe, "58", "MDFe"),
    (TipoChave::Nfce, "65", "NFCe"),
    (TipoChave::CteOs, "67", "CTeOS"),
    (TipoChave::Outros, "", "OUTROS"),
];

impl TipoChave {
    /// Modelo do documento (dois dígitos); vazio para `Outros`.
    pub const fn modelo(self) -> &'static str {
        TABELA[self as usize].1
    }

    /// Sigla do documento (`NFe`, `CTe`, ...).
    pub const fn sigla(self) -> &'static str {
        TABELA[self as usize].2
    }

    /// Identifica o tipo pelo modelo (posições 21 e 22) de uma chave de 44 dígitos.
    ///
    /// Chaves que não tenham exatamente 44 dígitos ou cujo modelo seja desconhecido são `Outros`.
    pub fn from_chave(chave: &str) -> Self {
        if chave.len() != TAMANHO_CHAVE || !chave.bytes().all(|b| b.is_ascii_digit()) {
            return Self::Outros;
        }
        let modelo = &chave[INICIO_MODELO..FIM_MODELO];
        TABELA
            .iter()
            .find(|(_, m, _)| !m.is_empty() && *m == modelo)
            .map_or(Self::Outros, |&(tipo, _, _)| tipo)
    }
}

/// Normaliza o campo "Chave do Documento" para os 44 dígitos crus.
///
/// Aceita a chave crua (`0123...`) e a já formatada por `DocsFiscais::format`
/// (`01-2345-67.890.123/4567-89-...`), cujos únicos separadores são `-`, `.` e `/`.
/// Retorna `None` para campo vazio, com outros caracteres ou com nº de dígitos
/// diferente de 44.
pub fn normalizar_chave(campo: &str) -> Option<String> {
    let mut chave = String::with_capacity(TAMANHO_CHAVE);

    for c in campo.trim().chars() {
        match c {
            '0'..='9' => {
                if chave.len() == TAMANHO_CHAVE {
                    return None; // dígitos demais
                }
                chave.push(c);
            }
            '-' | '.' | '/' => {}
            _ => return None,
        }
    }

    (chave.len() == TAMANHO_CHAVE).then_some(chave)
}

/// Chaves únicas e ordenadas dos documentos que sobrevivem aos filtros de `config`.
pub fn extrair_chaves(docs: &[DocsFiscais], config: &AppConfig) -> BTreeSet<String> {
    docs.iter()
        .filter(|doc| should_keep_record(doc, config))
        .filter_map(|doc| normalizar_chave(&doc.chave_doc))
        .collect()
}

/// Separa as chaves por tipo de documento, mantendo a ordem crescente em cada grupo.
pub fn agrupar_por_tipo(chaves: &BTreeSet<String>) -> BTreeMap<TipoChave, Vec<&str>> {
    let mut grupos: BTreeMap<TipoChave, Vec<&str>> = BTreeMap::new();
    for chave in chaves {
        grupos
            .entry(TipoChave::from_chave(chave))
            .or_default()
            .push(chave);
    }
    grupos
}

/// Nome de uma parte (`indice` a partir de 1): `chaves-nfe-parte01.txt`.
///
/// O índice tem ao menos dois dígitos e, com 100 partes ou mais, a largura de `total`,
/// para que a ordem alfabética dos arquivos seja a ordem das partes.
pub fn nome_da_parte(tipo: TipoChave, indice: usize, total: usize) -> String {
    let largura = (total.max(1).ilog10() as usize + 1).max(2);
    format!(
        "{PREFIXO_ARQUIVO}{}{SEPARADOR_PARTE}{indice:0largura$}{EXTENSAO_ARQUIVO}",
        tipo.sigla().to_ascii_lowercase()
    )
}

/// Indica se `nome` é um arquivo de parte gerado por este modo (`chaves-<tipo>-parte<NN>.txt`).
fn eh_arquivo_de_parte(nome: &str) -> bool {
    let Some(resto) = nome
        .strip_prefix(PREFIXO_ARQUIVO)
        .and_then(|r| r.strip_suffix(EXTENSAO_ARQUIVO))
    else {
        return false;
    };
    let Some((tipo, numero)) = resto.rsplit_once(SEPARADOR_PARTE) else {
        return false;
    };

    TABELA
        .iter()
        .any(|(_, _, sigla)| sigla.eq_ignore_ascii_case(tipo))
        && !numero.is_empty()
        && numero.bytes().all(|b| b.is_ascii_digit())
}

/// Uma parte gravada em disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParteGravada {
    pub caminho: PathBuf,
    pub linhas: usize,
}

/// Resumo dos arquivos gravados para um tipo de documento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumoDoTipo {
    pub tipo: TipoChave,
    pub total: usize,
    pub partes: Vec<ParteGravada>,
}

/// Remove arquivos de chaves de execuções anteriores (`chaves.txt` e `chaves-*-parteNN.txt`).
fn remover_arquivos_antigos(diretorio: &Path) -> EFDResult<()> {
    for entrada in fs::read_dir(diretorio).loc()? {
        let caminho = entrada.loc()?.path();
        let antigo = caminho
            .file_name()
            .and_then(|nome| nome.to_str())
            .is_some_and(|nome| nome == ARQUIVO_CHAVES_UNICO || eh_arquivo_de_parte(nome));

        if antigo && caminho.is_file() {
            fs::remove_file(&caminho).loc()?;
        }
    }
    Ok(())
}

/// Cria o diretório de saída e remove arquivos de chaves de execuções anteriores.
fn preparar_diretorio_de_chaves(diretorio: &Path) -> EFDResult<()> {
    fs::create_dir_all(diretorio)
        .map_loc(|e| EFDError::DirectoryCreationFailed(diretorio.display().to_string(), e))?;
    remover_arquivos_antigos(diretorio)
}

/// Grava uma sequência de chaves em `caminho`, uma chave por linha.
fn gravar_arquivo_de_chaves<S: AsRef<str>>(
    caminho: &Path,
    chaves: impl IntoIterator<Item = S>,
) -> EFDResult<()> {
    let mut arquivo = BufWriter::new(File::create(caminho).loc()?);
    for chave in chaves {
        writeln!(arquivo, "{}", chave.as_ref()).loc()?;
    }
    arquivo.flush().loc()
}

/// Grava todas as chaves únicas e ordenadas em `diretorio/chaves.txt`, sem particionamento.
pub fn gravar_chaves_completo(
    chaves: &BTreeSet<String>,
    diretorio: &Path,
) -> EFDResult<Option<ParteGravada>> {
    preparar_diretorio_de_chaves(diretorio)?;

    if chaves.is_empty() {
        return Ok(None);
    }

    let caminho = diretorio.join(ARQUIVO_CHAVES_UNICO);
    gravar_arquivo_de_chaves(&caminho, chaves)?;
    Ok(Some(ParteGravada {
        caminho,
        linhas: chaves.len(),
    }))
}

/// Grava as chaves em `diretorio`, um conjunto de arquivos por tipo de documento,
/// com no máximo `linhas_por_parte` linhas cada (valor 0 é tratado como 1).
pub fn gravar_chaves_particionadas(
    chaves: &BTreeSet<String>,
    diretorio: &Path,
    linhas_por_parte: usize,
) -> EFDResult<Vec<ResumoDoTipo>> {
    let linhas_por_parte = linhas_por_parte.max(1);
    preparar_diretorio_de_chaves(diretorio)?;

    agrupar_por_tipo(chaves)
        .into_iter()
        .map(|(tipo, lista)| {
            let total_de_partes = lista.len().div_ceil(linhas_por_parte);

            let partes = lista
                .chunks(linhas_por_parte)
                .enumerate()
                .map(|(i, bloco)| {
                    let caminho = diretorio.join(nome_da_parte(tipo, i + 1, total_de_partes));
                    gravar_arquivo_de_chaves(&caminho, bloco)?;
                    Ok(ParteGravada {
                        caminho,
                        linhas: bloco.len(),
                    })
                })
                .collect::<EFDResult<Vec<_>>>()?;

            Ok(ResumoDoTipo {
                tipo,
                total: lista.len(),
                partes,
            })
        })
        .collect()
}

/// Escreve o resumo da gravação: chaves e arquivos por tipo de documento.
pub fn escrever_resumo(
    resumos: &[ResumoDoTipo],
    linhas_por_parte: usize,
    write: &mut dyn Write,
) -> EFDResult<()> {
    if resumos.is_empty() {
        writeln!(write, "Nenhuma chave de documento fiscal foi encontrada.")?;
        write.flush()?;
        return Ok(());
    }

    let total: usize = resumos.iter().map(|r| r.total).sum();
    writeln!(
        write,
        "Chaves únicas: {total} (máximo de {linhas_por_parte} linhas por arquivo)\n"
    )?;

    for resumo in resumos {
        let modelo = match resumo.tipo.modelo() {
            "" => "-",
            modelo => modelo,
        };
        writeln!(
            write,
            "  • {:<6} (modelo {modelo}): {} chave(s) -> {} arquivo(s)",
            resumo.tipo.sigla(),
            resumo.total,
            resumo.partes.len()
        )?;
        for parte in &resumo.partes {
            writeln!(
                write,
                "      {} ({} linhas)",
                parte.caminho.display(),
                parte.linhas
            )?;
        }
    }

    writeln!(write)?;
    write.flush()?;
    Ok(())
}

/// Analisa um arquivo EFD e devolve apenas as suas chaves (o restante é descartado).
fn chaves_do_arquivo(
    config: &AppConfig,
    multi: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<BTreeSet<String>> {
    let info = analyze_one_file(multi, arquivo, index, total).map_loc(|error| {
        EFDError::AnalyzeFileError {
            source: Box::new(error),
            arquivo: arquivo.to_path_buf(),
        }
    })?;

    Ok(extrair_chaves(&info.all_docs, config))
}

/// Nº de arquivos analisados simultaneamente no modo padrão.
fn workers_padrao(config: &AppConfig) -> usize {
    config
        .jobs
        .unwrap_or_else(|| thread::available_parallelism().map_or(1, |n| n.get()))
        .max(1)
        .min(config.all_files.len().max(1))
}

/// Analisa todos os arquivos com `workers` threads e une as chaves de todos eles.
///
/// Uma barra de progresso por arquivo é desenhada em stderr (stdout fica livre para o resumo).
pub fn coletar_chaves(config: &AppConfig, workers: usize) -> EFDResult<BTreeSet<String>> {
    let files = &config.all_files;
    let total = files.len();

    let multi = MultiProgress::new();

    let proximo = AtomicUsize::new(0);
    let abortar = AtomicBool::new(false);

    thread::scope(|scope| {
        let handles: Vec<_> = (0..workers.max(1))
            .map(|_| {
                scope.spawn(|| -> EFDResult<BTreeSet<String>> {
                    let mut locais = BTreeSet::new();

                    while !abortar.load(Ordering::Relaxed) {
                        let index = proximo.fetch_add(1, Ordering::Relaxed);
                        let Some(arquivo) = files.get(index) else {
                            break;
                        };

                        match chaves_do_arquivo(config, &multi, arquivo, index, total) {
                            Ok(mut chaves) => locais.append(&mut chaves),
                            Err(error) => {
                                abortar.store(true, Ordering::Relaxed);
                                return Err(error);
                            }
                        }
                    }

                    Ok(locais)
                })
            })
            .collect();

        let mut todas = BTreeSet::new();
        for handle in handles {
            let parciais = handle
                .join()
                .map_err(|_| EFDError::Other("thread de análise terminou com panic".into()))??;
            todas.extend(parciais);
        }
        Ok(todas)
    })
}

/// Chaves únicas de todos os arquivos de `config` (modo padrão ou `--stream`); nada é gravado.
pub fn obter_chaves(config: &AppConfig) -> EFDResult<BTreeSet<String>> {
    let workers = if config.stream {
        planejar_workers(config, &config.all_files)
    } else {
        workers_padrao(config)
    };

    coletar_chaves(config, workers)
}

/// Escreve o resumo quando `--keys` gera o arquivo único `chaves.txt`.
pub fn escrever_resumo_unico(
    arquivo: Option<&ParteGravada>,
    write: &mut dyn Write,
) -> EFDResult<()> {
    let Some(parte) = arquivo else {
        writeln!(write, "Nenhuma chave de documento fiscal foi encontrada.")?;
        write.flush()?;
        return Ok(());
    };

    writeln!(write, "Chaves únicas: {} (arquivo único)\n", parte.linhas)?;
    writeln!(
        write,
        "  • {} ({} linhas)\n",
        parte.caminho.display(),
        parte.linhas
    )?;
    write.flush()?;
    Ok(())
}

/// Ponto de entrada do modo `--keys`: coleta as chaves, grava em `config.output_dir`
/// (`chaves.txt` único se `--keys-lines` não for informado, ou particionado por tipo)
/// e escreve o resumo em `write`.
pub fn executar_chaves(config: &AppConfig, write: &mut dyn Write) -> EFDResult<()> {
    let chaves = obter_chaves(config)?;

    match config.keys_lines {
        Some(linhas_por_parte) => {
            let resumos =
                gravar_chaves_particionadas(&chaves, &config.output_dir, linhas_por_parte)?;
            escrever_resumo(&resumos, linhas_por_parte, write)
        }
        None => {
            let arquivo = gravar_chaves_completo(&chaves, &config.output_dir)?;
            escrever_resumo_unico(arquivo.as_ref(), write)
        }
    }
}

#[cfg(test)]
mod tests_keys_modo_unico_e_padding {
    use super::*;

    fn chave_ficticia(modelo: &str, numero: usize) -> String {
        format!("35240100000000000191{modelo}001{numero:09}1000000010")
    }

    #[test]
    fn padding_dinamico_de_zeros_nas_particoes() {
        assert_eq!(
            nome_da_parte(TipoChave::Nfe, 1, 1),
            "chaves-nfe-parte01.txt"
        );
        assert_eq!(
            nome_da_parte(TipoChave::Nfe, 7, 99),
            "chaves-nfe-parte07.txt"
        );
        assert_eq!(
            nome_da_parte(TipoChave::Nfe, 7, 100),
            "chaves-nfe-parte007.txt"
        );
        assert_eq!(
            nome_da_parte(TipoChave::Nfe, 42, 999),
            "chaves-nfe-parte042.txt"
        );
        assert_eq!(
            nome_da_parte(TipoChave::Cte, 12, 1000),
            "chaves-cte-parte0012.txt"
        );
    }

    #[test]
    fn gravar_chaves_completo_grava_unico_ordenado_e_limpa_partes_antigas() -> EFDResult<()> {
        let dir = std::env::temp_dir().join(format!("efd_keys_unico_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);

        let chaves: BTreeSet<String> = [
            chave_ficticia("57", 2),
            chave_ficticia("55", 1),
            chave_ficticia("55", 3),
        ]
        .into_iter()
        .collect();

        // 1. Primeiro particionado
        let resumos = gravar_chaves_particionadas(&chaves, &dir, 1)?;
        assert_eq!(resumos.len(), 2);
        assert!(dir.join("chaves-nfe-parte01.txt").is_file());
        assert!(dir.join("chaves-nfe-parte02.txt").is_file());
        assert!(dir.join("chaves-cte-parte01.txt").is_file());

        // 2. Depois completo (sem -y): cria chaves.txt e remove partes antigas
        let parte = gravar_chaves_completo(&chaves, &dir)?.expect("deve gravar chaves.txt");
        assert_eq!(parte.caminho, dir.join("chaves.txt"));
        assert_eq!(parte.linhas, 3);
        assert!(!dir.join("chaves-nfe-parte01.txt").exists());
        assert!(!dir.join("chaves-cte-parte01.txt").exists());

        let conteudo = fs::read_to_string(&parte.caminho)?;
        let linhas: Vec<&str> = conteudo.lines().collect();
        assert_eq!(
            linhas,
            vec![
                chave_ficticia("55", 1),
                chave_ficticia("55", 3),
                chave_ficticia("57", 2),
            ]
        );

        // 3. Volta para particionado: remove chaves.txt antigo
        let _ = gravar_chaves_particionadas(&chaves, &dir, 2)?;
        assert!(!dir.join("chaves.txt").exists());
        assert!(dir.join("chaves-nfe-parte01.txt").is_file());

        // 4. Conjunto vazio remove arquivos antigos e não grava arquivo vazio
        let vazio = BTreeSet::new();
        assert!(gravar_chaves_completo(&vazio, &dir)?.is_none());
        assert!(!dir.join("chaves.txt").exists());
        assert!(!dir.join("chaves-nfe-parte01.txt").exists());

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}

/// Run tests with:
/// cargo test -- --show-output keys_tests
#[cfg(test)]
#[path = "tests/keys_tests.rs"]
mod keys_tests;
