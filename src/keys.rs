//! Modo `--keys` (`-k`): imprime SOMENTE as chaves dos documentos fiscais
//! (NFe, CTe, ...), uma por linha, em stdout.
//!
//! Garantias:
//! * chaves de 44 dígitos numéricos (campos vazios/inválidos são ignorados);
//! * únicas (uma chave aparece uma vez, não uma vez por item) e em ordem crescente;
//! * respeita `-e` (`--excluir-saidas`) e `-o` (`--operacoes-de-creditos`), com a
//!   mesma regra de `should_keep_record` usada nos arquivos Excel/CSV;
//! * nenhuma tabela, rodapé, barra de progresso ou arquivo é produzido;
//! * funciona no modo padrão e no modo `--stream`: nos dois, cada arquivo EFD é
//!   analisado e descartado, retendo apenas o conjunto de chaves. No `--stream`
//!   o número de arquivos simultâneos respeita o orçamento de RAM.

use std::{
    collections::BTreeSet,
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
};

use indicatif::{MultiProgress, ProgressDrawTarget};

use crate::{
    AppConfig, DocsFiscais, EFDError, EFDResult, ResultExt, analyze_all::should_keep_record,
    analyze_one_file, spill::planejar_workers,
};

/// Nº de dígitos da chave de acesso de um documento fiscal eletrônico.
pub const TAMANHO_CHAVE: usize = 44;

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
pub fn coletar_chaves(config: &AppConfig, workers: usize) -> EFDResult<BTreeSet<String>> {
    let files = &config.all_files;
    let total = files.len();

    // Barras ocultas: stdout deve conter somente chaves.
    let multi = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());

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

/// Escreve uma chave por linha. `BrokenPipe` (ex.: `... | head`) não é erro.
pub fn escrever_chaves(chaves: &BTreeSet<String>, write: &mut dyn Write) -> EFDResult<()> {
    let resultado = chaves
        .iter()
        .try_for_each(|chave| writeln!(write, "{chave}"))
        .and_then(|()| write.flush());

    match resultado {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        outro => outro.loc(),
    }
}

/// Ponto de entrada do modo `--keys` (padrão ou `--stream`).
pub fn executar_chaves(config: &AppConfig, write: &mut dyn Write) -> EFDResult<()> {
    let workers = if config.stream {
        planejar_workers(config, &config.all_files)
    } else {
        workers_padrao(config)
    };

    let chaves = coletar_chaves(config, workers)?;
    escrever_chaves(&chaves, write)
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//

/// Run tests with:
/// cargo test -- --show-output tests_keys
#[cfg(test)]
mod tests_keys {
    use super::*;
    use crate::{NaturezaBaseCalculo, TipoDeOperacao};
    use std::{path::PathBuf, sync::Arc};

    const K1: &str = "35200112345678000190550010000012341000012345";
    const K2: &str = "35200112345678000190550010000012341000012346";
    const K3: &str = "41240398765432000155570010000045671000045679";

    /// Chave presente em `examples/efd_data_random` (vide `test_executar_programa`):
    /// "74-3014-23.125.825/8364-49-12-016-867.204.387-416.648.086-8".
    const CHAVE_DO_EXEMPLO: &str = "74301423125825836449120168672043874166480868";

    const EXEMPLO: &str = "examples/efd_data_random";

    fn doc(
        chave: &str,
        tipo: Option<TipoDeOperacao>,
        natureza: Option<NaturezaBaseCalculo>,
    ) -> DocsFiscais {
        DocsFiscais {
            chave_doc: Arc::from(chave),
            tipo_de_operacao: tipo,
            natureza_bc: natureza,
            ..Default::default()
        }
    }

    fn linhas(saida: &[u8]) -> Vec<String> {
        String::from_utf8(saida.to_vec())
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    }

    fn chaves_do_exemplo(config: AppConfig) -> EFDResult<Vec<String>> {
        let mut saida: Vec<u8> = Vec::new();
        executar_chaves(&config, &mut saida)?;
        Ok(linhas(&saida))
    }

    fn config_exemplo(copias: usize) -> AppConfig {
        AppConfig {
            all_files: vec![PathBuf::from(EXEMPLO); copias],
            output_dir: std::env::temp_dir()
                .join(format!("efd_keys_nao_criar_{}", std::process::id())),
            jobs: Some(2),
            ..Default::default()
        }
    }

    // ------------------------------------------------------------------ //
    // normalizar_chave
    // ------------------------------------------------------------------ //

    #[test]
    fn normalizar_aceita_chave_crua_de_44_digitos() {
        assert_eq!(normalizar_chave(K1).as_deref(), Some(K1));
        assert_eq!(normalizar_chave(&format!("  {K1}\t")).as_deref(), Some(K1));
    }

    #[test]
    fn normalizar_aceita_chave_formatada_pelo_programa() {
        // O builder chama `DocsFiscais::format`: a chave chega com `-`, `.` e `/`.
        let mut d = doc(K1, None, None);
        d.format();
        assert_ne!(
            d.chave_doc.as_ref(),
            K1,
            "format() deveria ter inserido separadores"
        );
        assert_eq!(normalizar_chave(&d.chave_doc).as_deref(), Some(K1));
    }

    #[test]
    fn normalizar_ignora_campos_vazios_ou_invalidos() {
        let ruins: Vec<String> = vec![
            String::new(),
            "   ".into(),
            "-./".into(),
            K1[..43].into(),                        // 43 dígitos
            format!("{K1}0"),                       // 45 dígitos
            format!("{}X", &K1[..43]),              // letra
            format!("{} {}", &K1[..22], &K1[22..]), // espaço interno
            format!("{}_{}", &K1[..22], &K1[22..]), // outro separador
            format!("{}X{}", &K1[..22], &K1[22..]), // 44 dígitos + letra no meio
            format!("X{K1}"),                       // 44 dígitos + letra no início
            format!("{K1}x"),                       // 44 dígitos + letra no fim
            "ABCDEFGHIJKLMNOPQRSTUVWXYZABCDEFGHIJKLMNOPQR".into(),
            "٣".repeat(44), // dígitos não ASCII
        ];
        for ruim in &ruins {
            assert_eq!(normalizar_chave(ruim), None, "campo: {ruim:?}");
        }
    }

    // ------------------------------------------------------------------ //
    // extrair_chaves
    // ------------------------------------------------------------------ //

    #[test]
    fn chaves_sao_unicas_ordenadas_e_ignoram_invalidas() {
        use TipoDeOperacao::Entrada;

        // K3, K1 e K2 fora de ordem; K1 repetida em 3 itens do mesmo documento.
        let docs = vec![
            doc(K3, Some(Entrada), None),
            doc(K1, Some(Entrada), None),
            doc(K1, Some(Entrada), None),
            doc("", Some(Entrada), None),
            doc(K2, Some(Entrada), None),
            doc("123", Some(Entrada), None),
            doc(K1, Some(Entrada), None),
        ];

        let chaves: Vec<String> = extrair_chaves(&docs, &AppConfig::default())
            .into_iter()
            .collect();

        assert_eq!(chaves, vec![K1, K2, K3]);
        assert!(chaves.is_sorted());
    }

    #[test]
    fn chave_formatada_e_crua_do_mesmo_documento_contam_uma_vez() {
        let mut formatada = doc(K1, None, None);
        formatada.format();
        let docs = vec![doc(K1, None, None), formatada];

        let chaves = extrair_chaves(&docs, &AppConfig::default());
        assert_eq!(chaves.len(), 1);
    }

    #[test]
    fn excluir_saidas_filtra_as_chaves() {
        use TipoDeOperacao::{Entrada, Saida};

        let docs = vec![
            doc(K1, Some(Entrada), None),
            doc(K2, Some(Saida), None),
            doc(K3, Some(Saida), None),
        ];

        let sem_filtro = extrair_chaves(&docs, &AppConfig::default());
        assert_eq!(sem_filtro.len(), 3);

        let config = AppConfig {
            excluir_saidas: true,
            ..Default::default()
        };
        let chaves: Vec<String> = extrair_chaves(&docs, &config).into_iter().collect();
        assert_eq!(chaves, vec![K1]);
    }

    #[test]
    fn operacoes_de_creditos_filtra_as_chaves() {
        use NaturezaBaseCalculo::AquisicaoBensRevenda;
        use TipoDeOperacao::{Entrada, Saida};

        let docs = vec![
            doc(K1, Some(Entrada), Some(AquisicaoBensRevenda)), // gera crédito
            doc(K2, Some(Entrada), None),                       // sem natureza
            doc(K3, Some(Saida), None),                         // sem natureza
        ];

        let config = AppConfig {
            operacoes_de_creditos: true,
            ..Default::default()
        };
        let chaves: Vec<String> = extrair_chaves(&docs, &config).into_iter().collect();
        assert_eq!(chaves, vec![K1]);
    }

    #[test]
    fn filtros_combinados_e_independentes_do_tipo() {
        use NaturezaBaseCalculo::AquisicaoBensRevenda;
        use TipoDeOperacao::{Entrada, Saida};

        let docs = vec![
            doc(K1, Some(Entrada), Some(AquisicaoBensRevenda)),
            doc(K2, Some(Saida), Some(AquisicaoBensRevenda)), // saída: removida por -e
            doc(K3, Some(Entrada), None),                     // sem natureza: removida por -o
        ];

        let config = AppConfig {
            excluir_saidas: true,
            operacoes_de_creditos: true,
            ..Default::default()
        };
        let chaves: Vec<String> = extrair_chaves(&docs, &config).into_iter().collect();
        assert_eq!(chaves, vec![K1]);
    }

    // ------------------------------------------------------------------ //
    // escrever_chaves
    // ------------------------------------------------------------------ //

    #[test]
    fn saida_tem_exatamente_uma_chave_por_linha() {
        let chaves: BTreeSet<String> = [K2, K1, K3].map(String::from).into();
        let mut saida: Vec<u8> = Vec::new();

        escrever_chaves(&chaves, &mut saida).unwrap();

        assert_eq!(
            String::from_utf8(saida).unwrap(),
            format!("{K1}\n{K2}\n{K3}\n")
        );
    }

    #[test]
    fn sem_chaves_nada_e_escrito() {
        let mut saida: Vec<u8> = Vec::new();
        escrever_chaves(&BTreeSet::new(), &mut saida).unwrap();
        assert!(saida.is_empty());
    }

    struct EscritorQuebrado(io::ErrorKind);

    impl Write for EscritorQuebrado {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn broken_pipe_nao_e_erro_mas_outros_erros_de_io_sao() {
        let chaves: BTreeSet<String> = [K1].map(String::from).into();

        let mut pipe = EscritorQuebrado(io::ErrorKind::BrokenPipe);
        assert!(escrever_chaves(&chaves, &mut pipe).is_ok());

        let mut outro = EscritorQuebrado(io::ErrorKind::PermissionDenied);
        assert!(escrever_chaves(&chaves, &mut outro).is_err());
    }

    // ------------------------------------------------------------------ //
    // Ponto de entrada (modo padrão e --stream) sobre o arquivo de exemplo
    // ------------------------------------------------------------------ //

    fn valida_formato(chaves: &[String]) {
        assert!(
            !chaves.is_empty(),
            "o arquivo de exemplo deveria ter chaves"
        );
        for chave in chaves {
            assert_eq!(chave.len(), TAMANHO_CHAVE, "chave: {chave:?}");
            assert!(
                chave.bytes().all(|b| b.is_ascii_digit()),
                "chave: {chave:?}"
            );
        }
        assert!(
            chaves.windows(2).all(|par| par[0] < par[1]),
            "chaves devem ser únicas e estritamente crescentes"
        );
    }

    #[test]
    fn executar_chaves_modo_padrao() -> EFDResult<()> {
        let config = config_exemplo(1);
        let chaves = chaves_do_exemplo(config_exemplo(1))?;

        valida_formato(&chaves);
        assert!(chaves.iter().any(|c| c == CHAVE_DO_EXEMPLO));
        assert!(
            !config.output_dir.exists(),
            "--keys não deve criar diretórios nem arquivos"
        );
        Ok(())
    }

    #[test]
    fn executar_chaves_stream_e_identico_ao_modo_padrao() -> EFDResult<()> {
        let padrao = chaves_do_exemplo(config_exemplo(1))?;

        let config_stream = AppConfig {
            stream: true,
            jobs: Some(1),
            ..config_exemplo(1)
        };
        let stream = chaves_do_exemplo(config_stream)?;

        valida_formato(&stream);
        assert_eq!(padrao, stream);
        Ok(())
    }

    #[test]
    fn arquivos_repetidos_nao_duplicam_chaves() -> EFDResult<()> {
        let uma = chaves_do_exemplo(config_exemplo(1))?;
        let tres = chaves_do_exemplo(config_exemplo(3))?;
        let tres_stream = chaves_do_exemplo(AppConfig {
            stream: true,
            ..config_exemplo(3)
        })?;

        assert_eq!(uma, tres);
        assert_eq!(uma, tres_stream);
        Ok(())
    }

    #[test]
    fn filtros_so_removem_chaves_e_valem_nos_dois_modos() -> EFDResult<()> {
        let todas = chaves_do_exemplo(config_exemplo(1))?;

        for stream in [false, true] {
            for (excluir_saidas, operacoes_de_creditos) in
                [(true, false), (false, true), (true, true)]
            {
                let config = AppConfig {
                    stream,
                    excluir_saidas,
                    operacoes_de_creditos,
                    ..config_exemplo(1)
                };
                let filtradas = chaves_do_exemplo(config)?;

                assert!(filtradas.len() <= todas.len());
                assert!(
                    filtradas.iter().all(|c| todas.binary_search(c).is_ok()),
                    "filtrar não pode criar chaves novas (stream={stream}, -e={excluir_saidas}, -o={operacoes_de_creditos})"
                );
                assert!(filtradas.is_sorted());
            }
        }
        Ok(())
    }

    #[test]
    fn todos_os_arquivos_sao_analisados_em_ambos_os_modos() {
        // Um arquivo ruim DEPOIS de um bom: se algum arquivo fosse pulado
        // (lista truncada, índice perdido), a execução terminaria sem erro.
        for stream in [false, true] {
            for jobs in [1, 2, 4] {
                let config = AppConfig {
                    all_files: vec![
                        PathBuf::from(EXEMPLO),
                        PathBuf::from(EXEMPLO),
                        PathBuf::from("nao/existe/PISCOFINS_0_0.txt"),
                    ],
                    stream,
                    jobs: Some(jobs),
                    ..Default::default()
                };
                let mut saida: Vec<u8> = Vec::new();

                assert!(
                    executar_chaves(&config, &mut saida).is_err(),
                    "stream={stream}, jobs={jobs}"
                );
                assert!(saida.is_empty(), "em caso de erro nada deve ser impresso");
            }
        }
    }

    #[test]
    fn arquivo_inexistente_e_erro_e_nada_e_escrito() {
        let config = AppConfig {
            all_files: vec![PathBuf::from("nao/existe/PISCOFINS_0_0.txt")],
            ..Default::default()
        };
        let mut saida: Vec<u8> = Vec::new();

        assert!(executar_chaves(&config, &mut saida).is_err());
        assert!(saida.is_empty());
    }
}
