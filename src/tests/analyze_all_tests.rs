use super::*;
use crate::OUTPUT_DIRECTORY;
use claudiofsr_lib::{blake3_hash, my_print};
use rust_decimal_macros::dec;

// cargo test -- --help
// cargo test -- --nocapture
// cargo test -- --show-output test_executar_programa

#[test]
fn test_executar_programa() -> EFDResult<()> {
    let filename: &str = "examples/efd_data_random";
    let arquivo: PathBuf = PathBuf::from(filename);

    let mut write_buffer: Vec<u8> = vec![];

    let config = AppConfig {
        app_name: env!("CARGO_PKG_NAME").to_string(),
        all_files: vec![arquivo.clone()],
        print_csv: true,
        ..Default::default()
    };

    let all_lines: Vec<DocsFiscais> = executar_programa(&config, &mut write_buffer)?;

    // Imprimir todos os registros.
    // println!("all_lines:\n{all_lines:#?}");

    // Imprimir os primeiros 5 registros de cada bloco.
    // chunk_by agrupa elementos consecutivos que satisfazem a condição.
    all_lines
        .chunk_by(|a, b| {
            // Otimização: comparar o primeiro byte é mais rápido que chars().next()
            a.registro.as_bytes().first() == b.registro.as_bytes().first()
        })
        .for_each(|chunk| {
            // Como o chunk não é vazio, pegamos o caractere do primeiro item
            let bloco = chunk[0].bloco();

            println!("=== Bloco {bloco} ===");

            // Esta parte interna é a forma mais idiomática de limitar os itens
            chunk
                .iter()
                .take(5)
                .enumerate()
                .for_each(|(i, doc)| println!("  {}. {:#?}", i + 1, doc));

            if chunk.len() > 5 {
                println!("  ... e mais {} registros", chunk.len() - 5);
            }
        });

    let output_name = [&config.app_name, "-output.txt"].concat();
    let output_file: PathBuf = PathBuf::from(output_name);

    my_print(&write_buffer, &output_file)?;

    let csv_file: PathBuf = [
        OUTPUT_DIRECTORY,
        "Info do Contribuinte EFD Contribuicoes.csv",
    ]
    .iter()
    .collect();

    let arq_file_hash = blake3_hash(&arquivo)?;
    let csv_text = std::fs::read_to_string(&csv_file)?;

    assert_eq!(
        all_lines[0].descr_item.as_deref(),
        Some("MANTER DE 50ºC À 90ºC")
    );
    assert_eq!(
        all_lines[1].descr_item.as_deref(),
        Some("“ASPAS”, SÍMBOLO EUROPEU (€) E TRAÇOS FANTASIA (– E —)")
    );
    assert_eq!(all_lines[22].num_linha_efd, Some(121));
    assert_eq!(all_lines[22].registro, "C170".into());
    assert_eq!(
        all_lines[22].chave_doc.as_deref(),
        Some("74301423125825836449120168672043874166480868")
    );
    assert!(all_lines[22].valor_item.is_some_and(|v| v == dec!(27256.0)));
    assert_eq!(all_lines[45].num_linha_efd, Some(193));
    assert!(all_lines[45].valor_item.is_some_and(|v| v == dec!(58051.0)));
    assert_eq!(
        "2612118ea298d2365a30808e9e2227a7c210d9e91e6580ec3efc6ef875ca35c7",
        arq_file_hash
    );
    assert!(csv_text.contains("MANTER DE 50ºC À 90ºC"));
    assert!(csv_text.contains("“ASPAS”, SÍMBOLO EUROPEU (€) E TRAÇOS FANTASIA (– E —)"));
    assert!(csv_text.contains("27256"));

    Ok(())
}

#[test]
fn write_csv_paralelo_em_ondas_produz_saida_identica_ao_sequencial() -> EFDResult<()> {
    use std::sync::Arc;
    let base = std::env::temp_dir().join(format!("efd_csv_wave_{}", std::process::id()));
    std::fs::create_dir_all(&base)?;

    let docs: Vec<DocsFiscais> = (0..10_000)
        .map(|i| DocsFiscais {
            linhas: i + 2,
            arquivo_efd: Arc::from("ficticio.txt"),
            estabelecimento_cnpj: Arc::from("00.000.000/0001-91"),
            estabelecimento_nome: Some(Arc::from("EMPRESA FICTICIA")),
            descr_item: Some(Arc::from(format!("ITEM {i} COM | PIPE"))),
            valor_item: Some(dec!(123.45)),
            valor_iss: Some(rust_decimal::Decimal::ZERO),
            ..Default::default()
        })
        .collect();

    let path_paralelo = base.join("paralelo.csv");
    write_csv(&path_paralelo, &docs)?;

    let path_seq = base.join("sequencial.csv");
    {
        let file = File::create(&path_seq)?;
        let mut wtr = csv::WriterBuilder::new()
            .delimiter(DELIMITER_CHAR as u8)
            .has_headers(true)
            .quote_style(csv::QuoteStyle::NonNumeric)
            .from_writer(BufWriter::new(file));
        wtr.write_record(&DocsFiscais::header_record())?;
        for doc in &docs {
            wtr.write_record(doc.get_values())?;
        }
        wtr.flush()?;
    }

    let bytes_par = std::fs::read(&path_paralelo)?;
    let bytes_seq = std::fs::read(&path_seq)?;
    let _ = std::fs::remove_dir_all(&base);

    assert_eq!(bytes_par, bytes_seq);
    Ok(())
}

/// Regressão: modo padrão e `--stream` produzem o mesmo resumo e o mesmo CSV
/// com vários CNPJs (numérico e alfanumérico) e vários períodos fora de ordem.
#[test]
fn modo_padrao_e_streaming_produzem_mesma_saida_com_multiplos_cnpjs_e_periodos() -> EFDResult<()> {
    use encoding_rs::WINDOWS_1252;

    fn massa_ficticia(caminho: &Path) -> EFDResult<String> {
        let bytes = fs::read(caminho)?;
        Ok(match String::from_utf8(bytes) {
            Ok(texto) => texto,
            Err(erro) => WINDOWS_1252.decode(erro.as_bytes()).0.into_owned(),
        })
    }

    /// Troca a raiz do CNPJ do declarante e dos estabelecimentos (DV recalculado)
    /// e o período de apuração no registro 0000. Demais campos ficam intactos.
    fn variar(origem: &str, raiz: &str, ini: &str, fim: &str) -> String {
        const CNPJS: [(&str, usize); 7] = [
            ("0000", 9),
            ("0140", 4),
            ("A010", 2),
            ("C010", 2),
            ("D010", 2),
            ("F010", 2),
            ("I010", 2),
        ];
        let mut saida = String::with_capacity(origem.len());
        for linha in origem.lines() {
            let mut campos: Vec<String> = linha.split('|').map(str::to_string).collect();
            let registro = campos.get(1).map(String::as_str).unwrap_or_default();
            let eh_0000 = registro == "0000";
            let indice_cnpj = CNPJS
                .iter()
                .find(|(reg, _)| *reg == registro)
                .map(|(_, indice)| *indice);
            if eh_0000 && campos.len() > 9 {
                campos[6] = ini.to_string();
                campos[7] = fim.to_string();
            }
            if let Some(indice) = indice_cnpj
                && let Some(campo) = campos.get_mut(indice)
                && campo.len() == 14
                && campo.bytes().all(|b| b.is_ascii_alphanumeric())
            {
                let mut novo = format!("{raiz}{}", &campo[8..12]).into_bytes();
                novo.push(crate::calcular_dv_cnpj(&novo));
                novo.push(crate::calcular_dv_cnpj(&novo));
                *campo = String::from_utf8(novo).expect("CNPJ ASCII");
            }
            saida.push_str(&campos.join("|"));
            saida.push('\n');
        }
        saida
    }

    let base = std::env::temp_dir().join(format!("efd_padrao_vs_stream_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    let dir_in = base.join("inputs");
    let dir_saida = base.join("novo");
    fs::create_dir_all(&dir_in)?;

    let origem = massa_ficticia(Path::new("examples/efd_data_random"))?;
    let arquivos: Vec<PathBuf> = [
        (
            "PISCOFINS_202402_01.txt",
            "11222333",
            "01022024",
            "29022024",
        ),
        (
            "PISCOFINS_202401_01.txt",
            "11222333",
            "01012024",
            "31012024",
        ),
        (
            "PISCOFINS_202401_02.txt",
            "12ABC345",
            "01012024",
            "31012024",
        ),
    ]
    .into_iter()
    .map(|(nome, raiz, ini, fim)| {
        let caminho = dir_in.join(nome);
        fs::write(&caminho, variar(&origem, raiz, ini, fim))?;
        Ok(caminho)
    })
    .collect::<EFDResult<_>>()?;

    // Mesmo diretório de saída: os caminhos impressos fazem parte do texto comparado.
    let cfg_padrao = AppConfig {
        all_files: arquivos.clone(),
        output_dir: dir_saida.clone(),
        print_csv: true,
        no_excel: true,
        ..Default::default()
    };
    let cfg_stream = AppConfig {
        all_files: arquivos,
        output_dir: dir_saida,
        print_csv: true,
        no_excel: true,
        stream: true,
        concat_csv: true,
        jobs: Some(2),
        ..Default::default()
    };

    let mut log_padrao = Vec::new();
    executar_programa(&cfg_padrao, &mut log_padrao)?;
    let csv_padrao = fs::read(cfg_padrao.path_csv())?;

    let mut log_stream = Vec::new();
    executar_programa(&cfg_stream, &mut log_stream)?;
    let csv_stream = fs::read(cfg_stream.path_csv())?;

    let _ = fs::remove_dir_all(&base);

    let texto_padrao = String::from_utf8_lossy(&log_padrao).into_owned();
    let texto_stream = String::from_utf8_lossy(&log_stream).into_owned();

    assert_eq!(texto_padrao, texto_stream);
    assert!(!csv_padrao.is_empty());
    assert_eq!(csv_padrao, csv_stream);
    assert_eq!(
        texto_padrao
            .lines()
            .filter(|l| l.starts_with("EFD 0"))
            .count(),
        3
    );
    assert!(texto_padrao.contains("Período de Apuração Total (3 arquivos): 01/2024 a 02/2024"));
    assert!(texto_padrao.contains("11.222.333"));
    assert!(texto_padrao.contains("12.ABC.345"));
    Ok(())
}
