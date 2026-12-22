use super::*;
use crate::{Chave, ModeloDoc, NaturezaBaseCalculo, TAMANHO_CHAVE, TipoDeOperacao};
use std::sync::Arc;

// Todas as chaves destes testes são fictícias (CNPJ 12345678000190 e numeração sequencial).
const K1: &str = "35200112345678000190550010000012341000012345";
const K2: &str = "35200112345678000190550010000012341000012346";
const K3: &str = "41240398765432000155570010000045671000045679";

/// Chave presente em `examples/efd_data_random` (vide `executar_chaves_modo_padrao`):
/// "74-3014-23.125.825/8364-49-12-016-867.204.387-416.648.086-8".
const CHAVE_DO_EXEMPLO: &str = "74301423125825836449120168672043874166480868";

const EXEMPLO: &str = "examples/efd_data_random";

/// Chave fictícia de 44 dígitos com o `modelo` dado nas posições 21 e 22.
fn chave_ficticia(modelo: &str, seq: usize) -> String {
    format!("35200112345678000190{modelo}001{seq:09}1{seq:08}0")
}

/// `quantidade` chaves distintas e fictícias do `modelo`.
fn conjunto(modelo: &str, quantidade: usize) -> BTreeSet<Chave> {
    (1..=quantidade)
        .map(|seq| Chave::new(&chave_ficticia(modelo, seq)).unwrap())
        .collect()
}

/// Diretório temporário removido ao final do teste (com ou sem falha).
struct DirTemporario(PathBuf);

impl DirTemporario {
    fn novo(nome: &str) -> Self {
        let caminho = std::env::temp_dir().join(format!("efd_keys_{}_{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&caminho);
        Self(caminho)
    }
}

impl Drop for DirTemporario {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn linhas_do_arquivo(caminho: &Path) -> Vec<String> {
    fs::read_to_string(caminho)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}

fn nomes_dos_arquivos(diretorio: &Path) -> Vec<String> {
    let mut nomes: Vec<String> = fs::read_dir(diretorio)
        .unwrap()
        .map(|entrada| entrada.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    nomes.sort();
    nomes
}

fn doc(
    chave: &str,
    tipo: Option<TipoDeOperacao>,
    natureza: Option<NaturezaBaseCalculo>,
) -> DocsFiscais {
    DocsFiscais {
        chave_doc: (!chave.is_empty()).then(|| Arc::from(chave)),
        tipo_de_operacao: tipo,
        natureza_bc: natureza,
        ..Default::default()
    }
}

fn chaves_do_exemplo(config: &AppConfig) -> EFDResult<Vec<String>> {
    Ok(obter_chaves(config)?
        .into_iter()
        .map(|c| c.to_string())
        .collect())
}

fn config_exemplo(copias: usize) -> AppConfig {
    AppConfig {
        all_files: vec![PathBuf::from(EXEMPLO); copias],
        output_dir: std::env::temp_dir().join(format!("efd_keys_nao_criar_{}", std::process::id())),
        jobs: Some(2),
        ..Default::default()
    }
}

// ------------------------------------------------------------------ //
// normalizar_chave
// ------------------------------------------------------------------ //

#[test]
fn normalizar_aceita_chave_crua_e_alfanumerica() {
    assert_eq!(normalizar_chave(K1).as_ref().map(Chave::as_str), Some(K1));
    assert_eq!(
        normalizar_chave(&format!("  {K1}\t"))
            .as_ref()
            .map(Chave::as_str),
        Some(K1)
    );
    assert_eq!(
        normalizar_chave(&format!("{} {}", &K1[..22], &K1[22..]))
            .as_ref()
            .map(Chave::as_str),
        Some(K1)
    );
    let alnum = "35260112ABC345000188550010000012341000012345";
    assert_eq!(
        normalizar_chave(alnum).as_ref().map(Chave::as_str),
        Some(alnum)
    );
}

#[test]
fn normalizar_aceita_chave_formatada_pelo_programa() {
    let mut formatada = String::new();
    Chave::format(K1, &mut formatada);
    let d = doc(&formatada, None, None);
    assert_ne!(d.chave_doc.as_deref(), Some(K1));
    assert_eq!(
        d.chave_doc
            .as_deref()
            .and_then(normalizar_chave)
            .as_ref()
            .map(Chave::as_str),
        Some(K1)
    );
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
        .map(|c| c.to_string())
        .collect();

    assert_eq!(chaves, vec![K1, K2, K3]);
    assert!(chaves.is_sorted());
}

#[test]
fn chave_formatada_e_crua_do_mesmo_documento_contam_uma_vez() {
    let mut formatada = String::new();
    Chave::format(K1, &mut formatada);
    let docs = vec![doc(K1, None, None), doc(&formatada, None, None)];
    assert_eq!(extrair_chaves(&docs, &AppConfig::default()).len(), 1);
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
    let chaves: Vec<String> = extrair_chaves(&docs, &config)
        .into_iter()
        .map(|c| c.to_string())
        .collect();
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
    let chaves: Vec<String> = extrair_chaves(&docs, &config)
        .into_iter()
        .map(|c| c.to_string())
        .collect();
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
    let chaves: Vec<String> = extrair_chaves(&docs, &config)
        .into_iter()
        .map(|c| c.to_string())
        .collect();
    assert_eq!(chaves, vec![K1]);
}

#[test]
fn tipo_da_chave_segue_o_modelo_das_posicoes_21_e_22() {
    for (modelo, esperado) in [
        ("55", ModeloDoc::Nfe55),
        ("57", ModeloDoc::Cte57),
        ("58", ModeloDoc::Mdfe58),
        ("65", ModeloDoc::Nfce65),
        ("67", ModeloDoc::CteOs67),
        ("99", ModeloDoc::Outro("OUTROS".to_string())),
        ("00", ModeloDoc::Outro("OUTROS".to_string())),
    ] {
        let ch = Chave::new(&chave_ficticia(modelo, 1)).unwrap();
        assert_eq!(ch.modelo().particao_chave(), esperado, "modelo {modelo}");
    }
    assert_eq!(
        Chave::new(K1).unwrap().modelo().particao_chave(),
        ModeloDoc::Nfe55
    );
    assert_eq!(
        Chave::new(K3).unwrap().modelo().particao_chave(),
        ModeloDoc::Cte57
    );
}

// ------------------------------------------------------------------ //
// Nomes dos arquivos
// ------------------------------------------------------------------ //

#[test]
fn nome_da_parte_tem_ao_menos_dois_digitos() {
    assert_eq!(
        nome_da_parte(&ModeloDoc::Nfe55, 1, 7),
        "chaves-nfe-parte01.txt"
    );
    assert_eq!(
        nome_da_parte(&ModeloDoc::Nfe55, 7, 7),
        "chaves-nfe-parte07.txt"
    );
    assert_eq!(
        nome_da_parte(&ModeloDoc::CteOs67, 1, 1),
        "chaves-cteos-parte01.txt"
    );
    assert_eq!(
        nome_da_parte(&ModeloDoc::Outro("OUTROS".to_string()), 12, 12),
        "chaves-outros-parte12.txt"
    );
}

#[test]
fn nome_da_parte_usa_a_largura_do_total_a_partir_de_100_partes() {
    assert_eq!(
        nome_da_parte(&ModeloDoc::Nfe55, 5, 120),
        "chaves-nfe-parte005.txt"
    );
    assert!(nome_da_parte(&ModeloDoc::Nfe55, 99, 120) < nome_da_parte(&ModeloDoc::Nfe55, 100, 120));
}

#[test]
fn reconhece_somente_arquivos_de_parte() {
    for nome in [
        "chaves-nfe-parte01.txt",
        "chaves-cteos-parte12.txt",
        "chaves-outros-parte005.txt",
        "chaves-mdfe-parte99.txt",
    ] {
        assert!(eh_arquivo_de_parte(nome), "{nome}");
    }
    for nome in [
        "chaves-nfe-parte.txt",
        "chaves-xyz-parte01.txt",
        "chaves-nfe-parte01.csv",
        "chaves-nfe.txt",
        "chaves-nfe-parte0a.txt",
        "Info do Contribuinte EFD Contribuicoes.xlsx",
        "relatorio.txt",
    ] {
        assert!(!eh_arquivo_de_parte(nome), "{nome}");
    }
}

// ------------------------------------------------------------------ //
// agrupar_por_tipo
// ------------------------------------------------------------------ //

#[test]
fn agrupa_por_tipo_mantendo_a_ordem_crescente() {
    let k1 = Chave::new(K1).unwrap();
    let k2 = Chave::new(K2).unwrap();
    let k3 = Chave::new(K3).unwrap();
    let chaves: BTreeSet<Chave> = [k3, k2, k1].into();
    let grupos = agrupar_por_tipo(&chaves);

    assert_eq!(grupos.len(), 2);
    assert_eq!(grupos[&ModeloDoc::Nfe55], vec![k1, k2]);
    assert_eq!(grupos[&ModeloDoc::Cte57], vec![k3]);
}

// ------------------------------------------------------------------ //
// gravar_chaves_particionadas
// ------------------------------------------------------------------ //

#[test]
fn divide_em_partes_de_no_maximo_n_linhas() -> EFDResult<()> {
    let tmp = DirTemporario::novo("divide");
    let mut chaves = conjunto("55", 2500);
    chaves.extend(conjunto("57", 1000));

    let resumos = gravar_chaves_particionadas(&chaves, &tmp.0, 999)?;

    assert_eq!(resumos.len(), 2);

    let nfe = &resumos[0];
    assert_eq!(nfe.tipo, ModeloDoc::Nfe55);
    assert_eq!(nfe.total, 2500);
    let linhas: Vec<usize> = nfe.partes.iter().map(|p| p.linhas).collect();
    assert_eq!(linhas, vec![999, 999, 502]);

    let cte = &resumos[1];
    assert_eq!(cte.tipo, ModeloDoc::Cte57);
    let linhas: Vec<usize> = cte.partes.iter().map(|p| p.linhas).collect();
    assert_eq!(linhas, vec![999, 1]);

    assert_eq!(
        nomes_dos_arquivos(&tmp.0),
        vec![
            "chaves-cte-parte01.txt",
            "chaves-cte-parte02.txt",
            "chaves-nfe-parte01.txt",
            "chaves-nfe-parte02.txt",
            "chaves-nfe-parte03.txt",
        ]
    );

    // A concatenação das partes reproduz o conjunto, sem perda, repetição ou mistura de tipos.
    let lidas: Vec<String> = nfe
        .partes
        .iter()
        .flat_map(|p| linhas_do_arquivo(&p.caminho))
        .collect();
    assert_eq!(
        lidas,
        conjunto("55", 2500)
            .into_iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
    );
    Ok(())
}

#[test]
fn limite_exato_nao_cria_parte_vazia() -> EFDResult<()> {
    let tmp = DirTemporario::novo("limite");

    let resumos = gravar_chaves_particionadas(&conjunto("55", 999), &tmp.0, 999)?;
    assert_eq!(resumos[0].partes.len(), 1);
    assert_eq!(resumos[0].partes[0].linhas, 999);

    let resumos = gravar_chaves_particionadas(&conjunto("55", 1000), &tmp.0, 999)?;
    let linhas: Vec<usize> = resumos[0].partes.iter().map(|p| p.linhas).collect();
    assert_eq!(linhas, vec![999, 1]);
    Ok(())
}

#[test]
fn limite_zero_equivale_a_uma_linha_por_arquivo() -> EFDResult<()> {
    let tmp = DirTemporario::novo("zero");

    let resumos = gravar_chaves_particionadas(&conjunto("55", 3), &tmp.0, 0)?;

    assert_eq!(resumos[0].partes.len(), 3);
    assert!(resumos[0].partes.iter().all(|p| p.linhas == 1));
    Ok(())
}

#[test]
fn modelos_desconhecidos_vao_para_o_arquivo_outros() -> EFDResult<()> {
    let tmp = DirTemporario::novo("outros");
    let chaves: BTreeSet<Chave> = [
        Chave::new(&chave_ficticia("99", 1)).unwrap(),
        Chave::new(&chave_ficticia("67", 1)).unwrap(),
    ]
    .into();

    gravar_chaves_particionadas(&chaves, &tmp.0, 999)?;

    assert_eq!(
        nomes_dos_arquivos(&tmp.0),
        vec!["chaves-cteos-parte01.txt", "chaves-outros-parte01.txt"]
    );
    Ok(())
}

#[test]
fn sem_chaves_nenhum_arquivo_e_criado() -> EFDResult<()> {
    let tmp = DirTemporario::novo("vazio");

    let resumos = gravar_chaves_particionadas(&BTreeSet::new(), &tmp.0, 999)?;

    assert!(resumos.is_empty());
    assert!(nomes_dos_arquivos(&tmp.0).is_empty());
    Ok(())
}

#[test]
fn partes_antigas_sao_removidas_e_outros_arquivos_preservados() -> EFDResult<()> {
    // Regressão: ao rodar de novo com menos chaves, sobravam partes da execução anterior.
    let tmp = DirTemporario::novo("antigas");
    fs::create_dir_all(&tmp.0).unwrap();
    for nome in [
        "chaves-nfe-parte09.txt",
        "chaves-mdfe-parte01.txt",
        "relatorio.txt",
    ] {
        fs::write(tmp.0.join(nome), "antigo\n").unwrap();
    }

    gravar_chaves_particionadas(&conjunto("55", 2), &tmp.0, 999)?;

    assert_eq!(
        nomes_dos_arquivos(&tmp.0),
        vec!["chaves-nfe-parte01.txt", "relatorio.txt"]
    );
    assert_eq!(
        linhas_do_arquivo(&tmp.0.join("chaves-nfe-parte01.txt")).len(),
        2
    );
    Ok(())
}

// ------------------------------------------------------------------ //
// escrever_resumo
// ------------------------------------------------------------------ //

#[test]
fn resumo_lista_tipos_chaves_e_arquivos() -> EFDResult<()> {
    let tmp = DirTemporario::novo("resumo");
    let mut chaves = conjunto("55", 5);
    chaves.extend(conjunto("99", 1));
    let resumos = gravar_chaves_particionadas(&chaves, &tmp.0, 2)?;

    let mut saida: Vec<u8> = Vec::new();
    escrever_resumo(&resumos, 2, &mut saida)?;
    let texto = String::from_utf8(saida).unwrap();

    assert!(texto.contains("Chaves únicas: 6 (máximo de 2 linhas por arquivo)"));
    assert!(texto.contains("NFe    (modelo 55): 5 chave(s) -> 3 arquivo(s)"));
    assert!(texto.contains("OUTROS (modelo -): 1 chave(s) -> 1 arquivo(s)"));
    assert!(texto.contains("chaves-nfe-parte03.txt (1 linhas)"));
    Ok(())
}

#[test]
fn resumo_sem_chaves_avisa_que_nada_foi_encontrado() -> EFDResult<()> {
    let mut saida: Vec<u8> = Vec::new();
    escrever_resumo(&[], 999, &mut saida)?;

    assert!(String::from_utf8(saida).unwrap().contains("Nenhuma chave"));
    Ok(())
}

// ------------------------------------------------------------------ //
// Configuração
// ------------------------------------------------------------------ //

#[test]
fn limite_padrao_de_linhas_e_999() {
    let args = crate::Arguments::try_parse_norm(["efd", "-kyr", "1"]).unwrap();
    assert_eq!(args.keys_lines, Some(999));
    assert_eq!(AppConfig::default().keys_lines, None);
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
fn obter_chaves_modo_padrao_nao_grava_nada() -> EFDResult<()> {
    let config = config_exemplo(1);
    let chaves = chaves_do_exemplo(&config)?;

    valida_formato(&chaves);
    assert!(chaves.iter().any(|c| c == CHAVE_DO_EXEMPLO));
    assert!(
        !config.output_dir.exists(),
        "a coleta de chaves não deve criar diretórios nem arquivos"
    );
    Ok(())
}

#[test]
fn obter_chaves_stream_e_identico_ao_modo_padrao() -> EFDResult<()> {
    let padrao = chaves_do_exemplo(&config_exemplo(1))?;

    let config_stream = AppConfig {
        stream: true,
        jobs: Some(1),
        ..config_exemplo(1)
    };
    let stream = chaves_do_exemplo(&config_stream)?;

    valida_formato(&stream);
    assert_eq!(padrao, stream);
    Ok(())
}

#[test]
fn arquivos_repetidos_nao_duplicam_chaves() -> EFDResult<()> {
    let uma = chaves_do_exemplo(&config_exemplo(1))?;
    let tres = chaves_do_exemplo(&config_exemplo(3))?;
    let tres_stream = chaves_do_exemplo(&AppConfig {
        stream: true,
        ..config_exemplo(3)
    })?;

    assert_eq!(uma, tres);
    assert_eq!(uma, tres_stream);
    Ok(())
}

#[test]
fn filtros_so_removem_chaves_e_valem_nos_dois_modos() -> EFDResult<()> {
    let todas = chaves_do_exemplo(&config_exemplo(1))?;

    for stream in [false, true] {
        for (excluir_saidas, operacoes_de_creditos) in [(true, false), (false, true), (true, true)]
        {
            let config = AppConfig {
                stream,
                excluir_saidas,
                operacoes_de_creditos,
                ..config_exemplo(1)
            };
            let filtradas = chaves_do_exemplo(&config)?;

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
fn executar_chaves_grava_as_partes_e_o_resumo() -> EFDResult<()> {
    let tmp = DirTemporario::novo("executar");
    let config = AppConfig {
        output_dir: tmp.0.clone(),
        keys_lines: Some(2),
        ..config_exemplo(1)
    };
    let mut saida: Vec<u8> = Vec::new();

    executar_chaves(&config, &mut saida)?;

    let esperadas = chaves_do_exemplo(&config_exemplo(1))?;
    let mut lidas: Vec<String> = Vec::new();
    for nome in nomes_dos_arquivos(&tmp.0) {
        assert!(eh_arquivo_de_parte(&nome), "{nome}");
        let linhas = linhas_do_arquivo(&tmp.0.join(&nome));
        assert!(!linhas.is_empty() && linhas.len() <= 2, "{nome}");
        lidas.extend(linhas);
    }
    lidas.sort();

    assert_eq!(lidas, esperadas);
    let texto = String::from_utf8(saida).unwrap();
    assert!(texto.contains(&format!("Chaves únicas: {}", esperadas.len())));
    Ok(())
}

#[test]
fn todos_os_arquivos_sao_analisados_em_ambos_os_modos() {
    // Um arquivo ruim DEPOIS de um bom: se algum arquivo fosse pulado
    // (lista truncada, índice perdido), a execução terminaria sem erro.
    for stream in [false, true] {
        for jobs in [1, 2, 4] {
            let tmp = DirTemporario::novo(&format!("falha_{stream}_{jobs}"));
            let config = AppConfig {
                all_files: vec![
                    PathBuf::from(EXEMPLO),
                    PathBuf::from(EXEMPLO),
                    PathBuf::from("nao/existe/PISCOFINS_0_0.txt"),
                ],
                output_dir: tmp.0.clone(),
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
            assert!(!tmp.0.exists(), "em caso de erro nada deve ser gravado");
        }
    }
}

#[test]
fn arquivo_inexistente_e_erro_e_nada_e_escrito() {
    let tmp = DirTemporario::novo("inexistente");
    let config = AppConfig {
        all_files: vec![PathBuf::from("nao/existe/PISCOFINS_0_0.txt")],
        output_dir: tmp.0.clone(),
        ..Default::default()
    };
    let mut saida: Vec<u8> = Vec::new();

    assert!(executar_chaves(&config, &mut saida).is_err());
    assert!(saida.is_empty());
    assert!(!tmp.0.exists());
}
