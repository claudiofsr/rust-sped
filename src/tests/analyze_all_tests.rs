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

    assert_eq!(all_lines[0].descr_item, "MANTER DE 50ºC À 90ºC".into());
    assert_eq!(
        all_lines[1].descr_item,
        "“ASPAS”, SÍMBOLO EUROPEU (€) E TRAÇOS FANTASIA (– E —)".into()
    );
    assert_eq!(all_lines[22].num_linha_efd, Some(121));
    assert_eq!(all_lines[22].registro, "C170".into());
    assert_eq!(
        all_lines[22].chave_doc,
        "74-3014-23.125.825/8364-49-12-016-867.204.387-416.648.086-8".into()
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
            estabelecimento_nome: Arc::from("EMPRESA FICTICIA"),
            descr_item: Arc::from(format!("ITEM {i} COM | PIPE")),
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
