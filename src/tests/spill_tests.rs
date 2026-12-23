use super::*;
use crate::sysmem::{GIB, KIB, MIB};
use crate::{
    CodigoSituacaoTributaria, TipoDeOperacao,
    structures::{
        analise_dos_creditos::{consolidar_natureza_da_base_de_calculo, finalizar_natureza},
        consolidacao_cst::{consolidar_operacoes_por_cst, finalizar_cst},
    },
};
use indicatif::ProgressDrawTarget;
use rust_decimal_macros::dec;

const TIPOS: [TipoDeOperacao; 7] = [
    TipoDeOperacao::Entrada,
    TipoDeOperacao::Saida,
    TipoDeOperacao::AjusteAcrescimo,
    TipoDeOperacao::AjusteReducao,
    TipoDeOperacao::DescontoNoPeriodo,
    TipoDeOperacao::DescontoPosterior,
    TipoDeOperacao::Detalhamento,
];

#[test]
fn chaves_preserva_tipo_de_operacao() {
    for tipo in TIPOS {
        let chaves = Chaves {
            cnpj_base: "12345678".into(),
            ano: Some(2020),
            tipo_de_operacao: Some(tipo),
            aliq_pis: Some(dec!(1.65)),
            ..Default::default()
        };

        // Ida e volta pelo JSON, como no checkpoint.
        let json = serde_json::to_string(&chaves).unwrap();
        let volta: Chaves = serde_json::from_str(&json).unwrap();

        assert_eq!(volta, chaves, "tipo: {tipo:?}");
    }
}

#[test]
fn rateio_o_ultimo_vence() {
    let mut a = Rateio::default();
    a.atribuir(crate::TipoDeRateio::RecBrutaNCumTribMercInterno, dec!(1));

    let mut b = Rateio::default();
    b.atribuir(crate::TipoDeRateio::RecBrutaNCumTribMercInterno, dec!(2));
    b.atribuir(crate::TipoDeRateio::RecBrutaNCumDeExportacao, dec!(3));

    a.sobrepor(b);

    assert_eq!(a.trib, Some(dec!(2)));
    assert_eq!(a.exp, Some(dec!(3)));
    assert_eq!(a.ntrib, None);
}

#[test]
fn corpo_shard_ida_e_volta_json() {
    let chave = Keys {
        cnpj_base: "12345678".into(),
        ano: Some(2020),
        cst: Some(CodigoSituacaoTributaria::TotalReceitasSaidas),
        ..Default::default()
    };
    let corpo = CorpoShard {
        arquivo: "a.txt".into(),
        mensagens: "linha 1\nlinha \"2\"\n".into(),
        cst: vec![(chave.clone(), Values::default())],
        nat: NatShard::default(),
    };

    let json = serde_json::to_string(&corpo).unwrap();
    let volta: CorpoShard = serde_json::from_str(&json).unwrap();

    assert_eq!(volta.cst[0].0, chave);
    assert_eq!(volta.mensagens, corpo.mensagens);
    assert_eq!(serde_json::to_string(&volta).unwrap(), json);
}

/// Fundir acumuladores de duas metades == consolidar tudo de uma vez.
#[test]
fn acumuladores_fundidos_equivalem_a_consolidacao_global() -> EFDResult<()> {
    let multi = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
    let info = analyze_one_file(&multi, Path::new("examples/efd_data_random"), 0, 1)?;
    let docs = info.all_docs;
    let config = AppConfig::default();

    let (_, cst_global) = consolidar_operacoes_por_cst(&docs)?;
    let (_, _, nat_global) = consolidar_natureza_da_base_de_calculo(&config, &docs)?;

    let (a, b) = docs.split_at(docs.len() / 2);

    let mut cst = acumular_cst(a);
    mesclar_cst(&mut cst, acumular_cst(b));
    let (_, cst_fundido) = finalizar_cst(cst)?;

    let mut nat = acumular_natureza(a);
    nat.mesclar(acumular_natureza(b));
    let (_, _, nat_fundido) = finalizar_natureza(&config, nat)?;

    assert_eq!(
        serde_json::to_string(&cst_global).unwrap(),
        serde_json::to_string(&cst_fundido).unwrap()
    );
    assert_eq!(
        serde_json::to_string(&nat_global).unwrap(),
        serde_json::to_string(&nat_fundido).unwrap()
    );

    Ok(())
}

/// O CSV concatenado do modo --stream deve ser IDÊNTICO ao do modo global.
/// O mesmo arquivo é usado duas vezes para exercitar o deslocamento de "Linhas".
#[test]
fn csv_concatenado_e_identico_ao_modo_global() -> EFDResult<()> {
    let base = std::env::temp_dir().join(format!("efd_spill_test_{}", std::process::id()));
    let dir_global = base.join("global");
    let dir_stream = base.join("stream");
    fs::create_dir_all(&dir_global)?;
    fs::create_dir_all(&dir_stream)?;

    let arquivo = PathBuf::from("examples/efd_data_random");
    let ambos = vec![arquivo.clone(), arquivo];

    let global = AppConfig {
        all_files: ambos.clone(),
        output_dir: dir_global,
        print_csv: true,
        no_excel: true,
        ..Default::default()
    };
    let stream = AppConfig {
        all_files: ambos,
        output_dir: dir_stream,
        print_csv: true,
        no_excel: true,
        stream: true,
        concat_csv: true,
        jobs: Some(1),
        ..Default::default()
    };

    let mut log: Vec<u8> = Vec::new();
    crate::executar_programa(&global, &mut log)?;
    crate::executar_programa(&stream, &mut log)?;

    let csv_global = fs::read(global.path_csv())?;
    let csv_stream = fs::read(stream.path_csv())?;
    let _ = fs::remove_dir_all(&base);

    assert!(!csv_global.is_empty());
    assert!(
        csv_global == csv_stream,
        "o CSV do modo streaming difere do CSV do modo global"
    );

    Ok(())
}

#[test]
fn nome_base_e_estavel_e_distingue_caminhos() {
    let a = nome_base(Path::new("x/PISCOFINS_1.txt"));
    let b = nome_base(Path::new("y/PISCOFINS_1.txt"));
    assert_eq!(a, nome_base(Path::new("x/PISCOFINS_1.txt")));
    assert_ne!(a, b);
    assert!(a.starts_with("PISCOFINS_1-"));
}

#[test]
fn planejamento_usa_limite_de_90_por_cento_da_ram() {
    assert_eq!(crate::sysmem::FRACAO_MAX_RAM_DISPONIVEL, 0.90);
    assert_eq!(AGG_RAM_FACTOR, 6.0);

    let mut arquivo = tempfile::NamedTempFile::new().unwrap();
    arquivo.write_all(&[b'x'; 100]).unwrap();
    arquivo.flush().unwrap();
    let files = vec![arquivo.path().to_path_buf()];
    let config = AppConfig {
        max_ram_bytes: 100,
        mem_factor: 10.0,
        jobs: Some(4),
        ..Default::default()
    };
    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 1);
    assert_eq!(plan.threads_pool, 4);
}

#[test]
fn pool_global_preserva_paralelismo_interno_com_um_arquivo() {
    let arquivo = tempfile::NamedTempFile::new().unwrap();
    let files = vec![arquivo.path().to_path_buf()];
    let config = AppConfig {
        max_ram_bytes: crate::sysmem::GIB,
        mem_factor: 1.0,
        jobs: Some(4),
        ..Default::default()
    };

    let plan = planejar_paralelismo(&config, &files);
    assert_eq!(plan.arquivos_simultaneos, 1);
    assert_eq!(plan.threads_pool, 4);
}

#[test]
fn cabecalho_shard_preserva_raiz_cnpj_alfanumerica() {
    let cabecalho = CabecalhoShard {
        cnpj_base: "12ABC345".into(),
        ano: 2026,
        mes: 7,
        documentos: 1,
    };
    let json = serde_json::to_string(&cabecalho).unwrap();
    let restaurado: CabecalhoShard = serde_json::from_str(&json).unwrap();
    assert_eq!(restaurado.cnpj_base, "12ABC345");
}

#[test]
fn formatar_bytes_escolhe_unidade_adequada() {
    assert_eq!(formatar_bytes(512), "512 B");
    assert_eq!(formatar_bytes(2 * KIB), "2.0 KiB");
    assert_eq!(formatar_bytes(5 * MIB / 2), "2.50 MiB");
    assert_eq!(formatar_bytes(3 * GIB / 2), "1.50 GiB");
}

#[test]
fn fallback_por_cnpj_quando_excede_orcamento() {
    let mut tmp = tempfile::NamedTempFile::new().unwrap();
    tmp.write_all(&[b'x'; 100]).unwrap();
    tmp.flush().unwrap();

    let item = ItemShard {
        index: 0,
        cab: CabecalhoShard {
            cnpj_base: "12345678".into(),
            ano: 2024,
            mes: 1,
            documentos: 1,
        },
        agg: tmp.path().to_path_buf(),
        csv: PathBuf::new(),
    };

    let config_pequeno = AppConfig {
        max_ram_bytes: 100,
        ..Default::default()
    };
    assert!(!cabe_no_orcamento_global(&config_pequeno, &[&item]));

    let config_grande = AppConfig {
        max_ram_bytes: 1000,
        ..Default::default()
    };
    assert!(cabe_no_orcamento_global(&config_grande, &[&item]));
}

#[test]
fn xlsx_mensal_e_gerado_no_spill_e_limpo_por_limpar_spill() -> EFDResult<()> {
    let base = std::env::temp_dir().join(format!("efd_xlsx_mensal_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);

    let arquivo = PathBuf::from("examples/efd_data_random");
    let config = AppConfig {
        all_files: vec![arquivo.clone()],
        output_dir: base.clone(),
        no_excel: true,
        stream: true,
        xlsx_mensal: true,
        jobs: Some(1),
        ..Default::default()
    };

    let mut log: Vec<u8> = Vec::new();
    crate::executar_programa(&config, &mut log)?;

    let paths = caminhos_do_shard(&config.spill_dir(), &arquivo);
    assert!(
        paths.xlsx.is_file(),
        "xlsx mensal não foi gerado em {}",
        paths.xlsx.display()
    );
    assert!(
        !config.path_xlsx().exists(),
        "-n não deve gerar Excel consolidado"
    );

    limpar_spill(&config.spill_dir())?;
    assert!(!paths.xlsx.exists(), "limpar_spill deve remover .xlsx");

    let _ = fs::remove_dir_all(&base);
    Ok(())
}

#[test]
fn ordenar_por_chave_e_deterministico() {
    let mapa: HashMap<Keys, Values> = (1990..2030)
        .map(|ano| {
            (
                Keys {
                    cnpj_base: "00.000.000".into(),
                    ano: Some(ano),
                    ..Default::default()
                },
                Values::default(),
            )
        })
        .collect();
    let a = ordenar_por_chave(mapa.clone());
    let b = ordenar_por_chave(mapa);
    assert_eq!(a.len(), 40);
    assert_eq!(a, b);
    assert!(a.windows(2).all(|w| w[0].0 < w[1].0));
}

/// Regressão: os `.agg` eram serializados na ordem de iteração do HashMap
/// (semente aleatória por instanciação), impedindo a auditoria por b3sum.
#[test]
fn agg_e_byte_a_byte_identico_entre_duas_execucoes() -> EFDResult<()> {
    let base = std::env::temp_dir().join(format!("efd_agg_estavel_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let arquivo = PathBuf::from("examples/efd_data_random");
    let mut bytes = Vec::new();
    for pasta in ["a", "b"] {
        let config = AppConfig {
            all_files: vec![arquivo.clone()],
            output_dir: base.join(pasta),
            no_excel: true,
            stream: true,
            jobs: Some(1),
            ..Default::default()
        };
        let mut log: Vec<u8> = Vec::new();
        crate::executar_programa(&config, &mut log)?;
        let agg = caminhos_do_shard(&config.spill_dir(), &arquivo).agg;
        let corpo = ler_corpo(&agg)?;
        assert!(
            corpo.cst.windows(2).all(|w| w[0].0 <= w[1].0),
            "cst deve ser serializado em ordem de chave"
        );
        bytes.push(fs::read(&agg)?);
    }
    let _ = fs::remove_dir_all(&base);
    assert_eq!(
        bytes[0], bytes[1],
        "o .agg deve ser estável entre execuções"
    );
    Ok(())
}
