//! Modo `--keys` (`-k`): extrai as chaves dos documentos fiscais.
//!
//! * Sem `--keys-lines` (`-y`): grava todas as chaves em `novo/chaves.txt`, sem particionamento.
//! * Com `--keys-lines N` (`-y N`): segrega por tipo de documento (NFe, CTe, MDFe, NFCe, CTeOS
//!   e OUTROS), cada arquivo com no máximo `N` linhas (`chaves-nfe-parte01.txt`, ...).
//!
//! Usa [`Chave`] em pilha (`Copy`, compatível com CNPJ numérico e alfanumérico) e
//! [`ModeloDoc`] (fonte única, sem enum duplicado).

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

use indicatif::MultiProgress;

use crate::{
    AppConfig, Chave, DocsFiscais, EFDError, EFDResult, ModeloDoc, ResultExt,
    analyze_all::should_keep_record,
    analyze_one_file,
    sysmem::{
        PlanejamentoParalelo, criar_pool_rayon, planejar_paralelismo,
        processar_arquivos_em_paralelo,
    },
};

/// Nome do arquivo único quando `--keys` é usado sem `--keys-lines` (`-y`).
pub const ARQUIVO_CHAVES_UNICO: &str = "chaves.txt";

/// Partes do nome dos arquivos de saída: `chaves-<tipo>-parte<NN>.txt`.
const PREFIXO_ARQUIVO: &str = "chaves-";
const SEPARADOR_PARTE: &str = "-parte";
const EXTENSAO_ARQUIVO: &str = ".txt";

/// Normaliza uma chave crua ou formatada (`DocsFiscais::format`), retornando [`Chave`] (44 chars).
#[inline]
pub fn normalizar_chave(campo: &str) -> Option<Chave> {
    Chave::new(campo)
}

/// Chaves únicas e ordenadas dos documentos que sobrevivem aos filtros de `config`.
pub fn extrair_chaves(docs: &[DocsFiscais], config: &AppConfig) -> BTreeSet<Chave> {
    docs.iter()
        .filter(|doc| should_keep_record(doc, config))
        .filter_map(|doc| doc.chave_doc.as_deref().and_then(Chave::new))
        .collect()
}

/// Separa as chaves por categoria de modelo, mantendo a ordem crescente em cada grupo.
pub fn agrupar_por_tipo(chaves: &BTreeSet<Chave>) -> BTreeMap<ModeloDoc, Vec<Chave>> {
    let mut grupos: BTreeMap<ModeloDoc, Vec<Chave>> = BTreeMap::new();
    for &chave in chaves {
        grupos
            .entry(chave.modelo().particao_chave())
            .or_default()
            .push(chave);
    }
    grupos
}

/// Nome de uma parte (`indice` a partir de 1): `chaves-nfe-parte01.txt`.
pub fn nome_da_parte(modelo: &ModeloDoc, indice: usize, total: usize) -> String {
    let largura = (total.max(1).ilog10() as usize + 1).max(2);
    format!(
        "{PREFIXO_ARQUIVO}{}{SEPARADOR_PARTE}{indice:0largura$}{EXTENSAO_ARQUIVO}",
        modelo.sigla_particao().to_ascii_lowercase()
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

    ModeloDoc::SIGLAS_PARTICAO
        .iter()
        .any(|sigla| sigla.eq_ignore_ascii_case(tipo))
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
    pub tipo: ModeloDoc,
    pub total: usize,
    pub partes: Vec<ParteGravada>,
}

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

fn preparar_diretorio_de_chaves(diretorio: &Path) -> EFDResult<()> {
    fs::create_dir_all(diretorio)
        .map_loc(|e| EFDError::DirectoryCreationFailed(diretorio.display().to_string(), e))?;
    remover_arquivos_antigos(diretorio)
}

fn gravar_arquivo_de_chaves(
    caminho: &Path,
    chaves: impl IntoIterator<Item = Chave>,
) -> EFDResult<()> {
    let mut arquivo = BufWriter::new(File::create(caminho).loc()?);
    for chave in chaves {
        writeln!(arquivo, "{chave}").loc()?;
    }
    arquivo.flush().loc()
}

/// Grava todas as chaves únicas e ordenadas em `diretorio/chaves.txt`, sem particionamento.
pub fn gravar_chaves_completo(
    chaves: &BTreeSet<Chave>,
    diretorio: &Path,
) -> EFDResult<Option<ParteGravada>> {
    preparar_diretorio_de_chaves(diretorio)?;

    if chaves.is_empty() {
        return Ok(None);
    }

    let caminho = diretorio.join(ARQUIVO_CHAVES_UNICO);
    gravar_arquivo_de_chaves(&caminho, chaves.iter().copied())?;
    Ok(Some(ParteGravada {
        caminho,
        linhas: chaves.len(),
    }))
}

/// Grava as chaves em `diretorio`, particionadas por modelo, com até `linhas_por_parte` linhas.
pub fn gravar_chaves_particionadas(
    chaves: &BTreeSet<Chave>,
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
                    let caminho = diretorio.join(nome_da_parte(&tipo, i + 1, total_de_partes));
                    gravar_arquivo_de_chaves(&caminho, bloco.iter().copied())?;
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
        let modelo = match &resumo.tipo {
            ModeloDoc::Outro(_) => "-",
            outro => outro.code(),
        };
        writeln!(
            write,
            "  • {:<6} (modelo {modelo}): {} chave(s) -> {} arquivo(s)",
            resumo.tipo.sigla_particao(),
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

fn chaves_do_arquivo(
    config: &AppConfig,
    multi: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<BTreeSet<Chave>> {
    let info = analyze_one_file(multi, arquivo, index, total).map_loc(|error| {
        EFDError::AnalyzeFileError {
            source: Box::new(error),
            arquivo: arquivo.to_path_buf(),
        }
    })?;

    Ok(extrair_chaves(&info.all_docs, config))
}

/// Coleta chaves com um único pool Rayon compartilhado entre arquivos e parser interno.
pub fn coletar_chaves(
    config: &AppConfig,
    planejamento: PlanejamentoParalelo,
) -> EFDResult<BTreeSet<Chave>> {
    let files = &config.all_files;
    let total = files.len();
    let multi = MultiProgress::new();
    let pool = criar_pool_rayon(planejamento.threads_pool, "do modo --keys")?;

    let inicio = std::time::Instant::now();
    let conjuntos = processar_arquivos_em_paralelo(
        files,
        &pool,
        planejamento.arquivos_simultaneos,
        config.mem_factor,
        |index, arquivo| chaves_do_arquivo(config, &multi, arquivo, index, total),
    )?;

    let mut chaves = BTreeSet::new();
    for mut parciais in conjuntos {
        chaves.append(&mut parciais);
    }

    log::debug!(
        "Extração de chaves: {} arquivos, {} simultâneo(s), {} threads Rayon, {:?}.",
        total,
        planejamento.arquivos_simultaneos,
        planejamento.threads_pool,
        inicio.elapsed()
    );
    Ok(chaves)
}

/// Chaves únicas de todos os arquivos.
pub fn obter_chaves(config: &AppConfig) -> EFDResult<BTreeSet<Chave>> {
    if config.all_files.is_empty() {
        return Ok(BTreeSet::new());
    }
    let planejamento = planejar_paralelismo(config, &config.all_files);
    coletar_chaves(config, planejamento)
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

/// Ponto de entrada do modo `--keys`.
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
#[path = "tests/keys_modo_unico_e_padding_tests.rs"]
mod keys_modo_unico_e_padding_tests;

#[cfg(test)]
#[path = "tests/keys_tests.rs"]
mod keys_tests;

#[cfg(test)]
#[path = "tests/keys_parallelism_tests.rs"]
mod keys_parallelism_tests;
