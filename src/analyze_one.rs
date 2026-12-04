use crate::{
    BUFFER_CAPACITY, Bloco0, DocsFiscais, EFDError, EFDResult, Informacoes, NEWLINE_BYTE,
    Registro0000, ResultExt, SpedContext, SpedFile, SpedRecord, extractor::process_block_lines,
    parser::parse_sped_fields,
};

use chrono::Datelike;
use claudiofsr_lib::{FileExtension, digit_count, get_style, open_file};
use encoding_rs::WINDOWS_1252;
use indicatif::{MultiProgress, ProgressBar};
use rayon::prelude::*;
use std::{
    fs::File,
    io::{BufRead, BufReader, ErrorKind, Read},
    path::Path,
    sync::Arc,
};

/// Analisa um único arquivo EFD, extraindo informações e gerando
/// documentos fiscais, DocsFiscais.
///
/// O processo é dividido em:
/// 1. Leitura e Parsing Paralelo do arquivo para memória (`SpedFile`).
/// 2. Ordenação dos registros para garantir integridade hierárquica.
/// 3. Criação do Contexto (Lookup Tables) baseado no Bloco 0.
/// 4. Processamento Paralelo dos Blocos de Movimento (A, C, D, F, I, M, P, 1, 9).
pub fn analyze_one_file(
    multiprogressbar: &MultiProgress,
    arquivo: &Path,
    index: usize,
    total: usize,
) -> EFDResult<Informacoes> {
    // 1. Leitura e Parsing do Arquivo (IO + CPU Paralelo)
    let mut sped_file = read_and_parse_file(arquivo, multiprogressbar, index, total)?;

    // 2. Ordenação (Essencial para garantir hierarquia Pai -> Filho)
    // Crucial: Garante que C100 venha antes de C170, mesmo após parse paralelo.
    // O processamento paralelo de leitura pode embaralhar as linhas dentro dos blocos.
    sped_file.sort_records_by_line_number();

    // 3. Construção do Contexto (tabelas globais) passando o Bloco0.
    // Necessário processar sequencialmente o Bloco0 antes dos demais.
    // Ao final desta função, Bloco0 sairá de escopo e será LIBERADO da memória.
    // Passa bloco0 POR VALOR (move ownership).
    let context = Arc::new(SpedContext::new(sped_file.take_bloco_0(), arquivo)?);
    // println!("sped_context: {sped_context:?}");

    // Aqui, Bloco0 já foi destruído automaticamente pelo Rust!
    // A memória está limpa para o Rayon começar o trabalho pesado.

    // 4. Agora o sped_file (sem o Bloco0) vai para o Arc.
    // As threads do Rayon não carregarão o peso do Bloco0 morto.
    // Encapsula em Arc para compartilhamento barato entre threads
    let sped_file_arc = Arc::new(sped_file);

    // 5. Processamento dos Blocos em Paralelo
    // Definimos a ordem de blocos. Bloco 0 já foi processado no contexto.
    let blocks_to_process = ['A', 'C', 'D', 'F', 'I', 'M', '1'];

    // println!("processar blocos do arquivo EFD: {:?}", arquivo);

    // 1. Scatter (Paralelo)
    // O unzip() ou collect() aqui é muito eficiente e mantém a ordem dos blocos
    // unzip() separa os (Vec<Docs>, Vec<String>) em dois Vec<Vec<...>>
    let (docs_vecs, msgs_vecs): (Vec<Vec<DocsFiscais>>, Vec<Vec<String>>) = blocks_to_process
        .into_par_iter()
        .map(|bloco| process_block_lines(bloco, &sped_file_arc, &context))
        .unzip();

    // std::process::exit(0);

    // 2. Gather de Documentos (Sequencial e Otimizado)
    let total_docs: usize = docs_vecs.iter().map(|v| v.len()).sum();
    let mut all_docs = Vec::with_capacity(total_docs);
    for mut docs in docs_vecs {
        all_docs.append(&mut docs); // Move os ponteiros, zero cópia de dados
    }

    // 3. Gather de Mensagens (Sequencial e Otimizado)
    let total_msg_len: usize = msgs_vecs
        .iter()
        .flat_map(|v| v.iter().map(|s| s.len()))
        .sum();
    let mut all_messages = String::with_capacity(total_msg_len);
    for msgs in msgs_vecs {
        for msg in msgs {
            all_messages.push_str(&msg);
        }
    }

    // Enumerar todas as linhas
    // all_docs.par_iter_mut().enumerate().for_each(|(index, docs)| {docs.linhas = index + 2;});

    // 3. Agregação final das mensagens
    // Se o relatório existir, adicionamos ao final das mensagens acumuladas
    if let Some(registro_0111) = &context.registro_0111 {
        all_messages.push_str(&registro_0111.generate_report());
        all_messages.push('\n');
    }

    let cnpj_base = Arc::clone(&context.estabelecimento_cnpj_base);

    // Return the aggregated results.
    Ok(Informacoes {
        cnpj_base,
        periodo_de_apuracao: context.periodo_de_apuracao.unwrap_or_default(),
        messages: all_messages, // Mensagens acumuladas
        all_docs,
    })
}

/// Lê o arquivo e converte em estrutura SpedFile usando Rayon.
///
/// Padrão "Hybrid Iterator" (Sequencial para o Header -> Paralelo para o Body),
/// que é a forma mais eficiente de processar arquivos lineares onde o início dita o contexto.
/// Tamanho alvo de cada bloco de linhas lido para distribuição via Rayon (~1 MiB).
const CHUNK_BYTES: usize = 1024 * 1024;

/// Lê o arquivo em blocos contíguos de linhas completas, interrompendo no registro `|9999|`.
/// Evita milhões de alocações individuais de `Vec<u8>` e reduz a contenção em `par_bridge()`.
struct ChunkReader<'a> {
    reader: BufReader<File>,
    path: &'a Path,
    next_line: usize,
    stopped: bool,
}

/// Varre `chunk` com `memchr` (via `.position()`) para contar linhas e detectar `|9999|`.
fn analisar_chunk_ate_9999(chunk: &[u8]) -> (Option<usize>, usize) {
    let mut pos = 0usize;
    let mut linhas = 0usize;

    while pos < chunk.len() {
        let fim_linha = match chunk[pos..].iter().position(|&b| b == NEWLINE_BYTE) {
            Some(rel) => pos + rel + 1,
            None => chunk.len(),
        };
        linhas += 1;

        if chunk[pos..fim_linha]
            .trim_ascii_start()
            .starts_with(b"|9999|")
        {
            return (Some(fim_linha), linhas);
        }
        pos = fim_linha;
    }

    (None, linhas)
}

impl Iterator for ChunkReader<'_> {
    type Item = EFDResult<(usize, Vec<u8>)>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.stopped {
            return None;
        }

        let start_line = self.next_line;
        let mut chunk = vec![0u8; CHUNK_BYTES];
        let mut filled = 0usize;

        while filled < CHUNK_BYTES {
            match self.reader.read(&mut chunk[filled..]) {
                Ok(0) => {
                    self.stopped = true;
                    break;
                }
                Ok(n) => filled += n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.stopped = true;
                    return Some(
                        Err(EFDError::InOutDetalhado {
                            source: e,
                            path: self.path.to_path_buf(),
                            line_number: start_line,
                        })
                        .loc(),
                    );
                }
            }
        }
        chunk.truncate(filled);

        // Completa a linha que cruzou a fronteira de 1 MiB.
        if !self.stopped
            && filled > 0
            && chunk.last() != Some(&NEWLINE_BYTE)
            && let Err(e) = self.reader.read_until(NEWLINE_BYTE, &mut chunk)
        {
            self.stopped = true;
            return Some(
                Err(EFDError::InOutDetalhado {
                    source: e,
                    path: self.path.to_path_buf(),
                    line_number: start_line,
                })
                .loc(),
            );
        }

        if chunk.is_empty() {
            return None;
        }

        let (corte_9999, linhas_validas) = analisar_chunk_ate_9999(&chunk);
        if let Some(corte) = corte_9999 {
            chunk.truncate(corte);
            self.stopped = true;
        }

        self.next_line += linhas_validas;
        Some(Ok((start_line, chunk)))
    }
}

pub fn read_and_parse_file(
    path: &Path,
    multiprogressbar: &MultiProgress,
    index: usize,
    total: usize,
) -> EFDResult<SpedFile> {
    let file = open_file(path).map_loc(|e| EFDError::InOut {
        source: e,
        path: path.to_path_buf(),
    })?;

    let file_number = index + 1;
    let (progressbar, _number_of_lines) = initialize_progressbar(multiprogressbar, index, path)?;

    let mut reader = BufReader::with_capacity(BUFFER_CAPACITY, file);

    // 1. HEADER SEQUENCIAL até encontrar o Registro 0000
    let (mut sped_file, next_line) =
        parse_header_sequentially(&mut reader, path, &progressbar, file_number, total)?;

    // 2. PROCESSAMENTO PARALELO EM BLOCOS DE ~1 MiB
    let chunk_reader = ChunkReader {
        reader,
        path,
        next_line,
        stopped: false,
    };

    let parallel_results = chunk_reader
        .par_bridge()
        .try_fold(
            || (SpedFile::new(), String::with_capacity(1024), [0u8; 4]),
            |state, chunk_result| -> EFDResult<(SpedFile, String, [u8; 4])> {
                let (mut acc, mut line_buf, mut reg_buf) = state;
                let (start_line, chunk) = chunk_result?;
                let mut linhas_processadas: u64 = 0;

                for (offset, line_bytes) in
                    chunk.split_inclusive(|&b| b == NEWLINE_BYTE).enumerate()
                {
                    let line_number = start_line + offset;
                    linhas_processadas += 1;
                    let trimmed = line_bytes.trim_ascii();
                    if !trimmed.is_empty() {
                        get_string_utf8(trimmed, &mut line_buf, line_number, path)?;
                        if let Some(record) =
                            parse_sped_fields(path, line_number, &line_buf, &mut reg_buf)?
                        {
                            acc.add_record(record);
                        }
                    }
                }

                progressbar.inc(linhas_processadas);
                Ok((acc, line_buf, reg_buf))
            },
        )
        .try_reduce(
            || (SpedFile::new(), String::new(), [0u8; 4]),
            |mut main_tuple, thread_tuple| {
                main_tuple.0.merge(thread_tuple.0);
                Ok(main_tuple)
            },
        )?;

    // 3. MERGE FINAL: Unir o Header (sequencial) com o Body (paralelo)
    sped_file.merge(parallel_results.0);

    progressbar.finish();
    Ok(sped_file)
}

/// Processa o início do arquivo sequencialmente até encontrar o Registro 0000,
/// devolvendo o `SpedFile` parcial e o número da próxima linha (1-based).
fn parse_header_sequentially(
    reader: &mut BufReader<File>,
    path: &Path,
    progressbar: &ProgressBar,
    file_number: usize,
    total: usize,
) -> EFDResult<(SpedFile, usize)> {
    let mut sped_file = SpedFile::new();
    let mut bytes_buf = Vec::with_capacity(1024);
    let mut line_buf = String::with_capacity(1024);
    let mut reg_buf = [0u8; 4];
    let mut line_number: usize = 0;

    loop {
        bytes_buf.clear();
        let n = reader
            .read_until(NEWLINE_BYTE, &mut bytes_buf)
            .map_loc(|e| EFDError::InOut {
                source: e,
                path: path.to_path_buf(),
            })?;
        if n == 0 {
            break;
        }
        line_number += 1;

        let trimmed = bytes_buf.trim_ascii();
        if trimmed.is_empty() {
            continue;
        }

        get_string_utf8(trimmed, &mut line_buf, line_number, path)?;

        if let Some(record) = parse_sped_fields(path, line_number, &line_buf, &mut reg_buf)? {
            let eh_0000 = matches!(
                &record,
                SpedRecord::Bloco0(boxed_bloco) if matches!(boxed_bloco.as_ref(), Bloco0::R0000(_))
            );
            if let SpedRecord::Bloco0(boxed_bloco) = &record
                && let Bloco0::R0000(reg_0000) = boxed_bloco.as_ref()
            {
                update_progressbar_header(progressbar, reg_0000, file_number, total);
            }
            sped_file.add_record(record);
            if eh_0000 {
                break;
            }
        }
    }

    Ok((sped_file, line_number + 1))
}

/// Initializes and configures an `indicatif::ProgressBar` for a given file.
///
/// # Arguments
/// * `multiprogressbar` - The `MultiProgress` instance to add the progress bar to.
/// * `index` - The index of the file in the batch (used for insertion order).
/// * `arquivo` - The path to the file, used to get the total number of lines.
///
/// # Returns
/// An `EFDResult<ProgressBar>` on success, or `EFDError` if style cannot be retrieved or file cannot be opened.
fn initialize_progressbar(
    multiprogressbar: &MultiProgress,
    index: usize,
    arquivo: &Path,
) -> EFDResult<(ProgressBar, u64)> {
    let file: File = open_file(arquivo)?;
    let number_of_lines: u64 = file.count_lines()?;

    let progressbar: ProgressBar =
        multiprogressbar.insert(index, ProgressBar::new(number_of_lines));
    let style = get_style(0, 0, 33).map_loc(|_| EFDError::InvalidStyle)?;
    progressbar.set_style(style);

    Ok((progressbar, number_of_lines))
}

/// Configurar o título de progressbar
fn update_progressbar_header(
    progressbar: &ProgressBar,
    reg_0000: &Registro0000,
    file_number: usize,
    total: usize,
) {
    let periodo = reg_0000.obter_periodo_de_apuracao();
    let msg = format!(
        "EFD Contribuição nº {:0>width$} de {mes:02}/{ano:04}",
        file_number,
        mes = periodo.month(),
        ano = periodo.year(),
        width = digit_count(total)
    );
    progressbar.set_message(msg);
}

/// Decodifica bytes para um buffer String pré-alocado (Scratchpad).
///
/// # Argumentos
/// * `slice_bytes` - Os bytes brutos da linha (sem o terminador \n).
/// * `buffer` - Referência mutável para a String que será limpa e preenchida.
/// * `line_number` - Para fins de relatório de erro.
/// * `path` - Caminho do arquivo para fins de relatório de erro.
pub fn get_string_utf8(
    slice_bytes: &[u8],
    buffer: &mut String,
    line_number: usize,
    path: &Path,
) -> EFDResult<()> {
    // 1. Limpa o conteúdo anterior sem liberar a capacidade alocada (reuso de memória).
    buffer.clear();

    // 2. FAST PATH: Tenta decodificar como UTF-8 (Padrão mais comum).
    // Usamos std::str::from_utf8 que é extremamente otimizado (muitas vezes via SIMD).
    match str::from_utf8(slice_bytes) {
        Ok(valid_str) => {
            // Se for UTF-8 válido, apenas copiamos para o buffer existente.
            buffer.push_str(valid_str);
        }
        Err(utf8_error) => {
            // 3. SLOW PATH: Fallback para WINDOWS-1252 (Padrão de arquivos SPED antigos).
            // Em vez de DecodeReaderBytesBuilder (que é para Streams), usamos
            // encoding_rs diretamente para processar o slice de bytes em memória.

            // O método decode() retorna um Cow<str>.
            // - Se o dado for apenas ASCII, ele não aloca.
            // - Se houver caracteres especiais, ele cria uma String temporária apenas para a conversão.
            let (decoded_res, _encoding_used, has_errors) = WINDOWS_1252.decode(slice_bytes);

            if has_errors {
                // Se nem o Windows-1252 conseguiu processar, emitimos erro estrutural.
                return Err(EFDError::Utf8DecodeError {
                    arquivo: path.to_path_buf(),
                    linha_num: line_number,
                    utf8_error,
                    // Criamos um erro sintético para o campo win_1252_error
                    win_1252_error: std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "Falha crítica: Codificação não reconhecida (UTF-8/WIN1252)",
                    ),
                })
                .loc();
            }

            // Copia o resultado decodificado para o nosso scratchpad.
            buffer.push_str(&decoded_res);
        }
    }

    Ok(())
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//
//
// cargo test -- --help
// cargo test -- --nocapture
// cargo test -- --show-output

/// Run tests with:
/// cargo test -- --show-output analyze_one_tests
#[cfg(test)]
#[path = "tests/analyze_one_tests.rs"]
mod analyze_one_tests;

#[cfg(test)]
mod tests_chunk_reader {
    use super::*;
    use crate::create_a_temp_file;
    use indicatif::ProgressDrawTarget;
    use std::fmt::Write as _;

    #[test]
    fn read_and_parse_file_multichunk_preserva_linhas_e_corta_em_9999() -> EFDResult<()> {
        // Gera conteúdo > CHUNK_BYTES (1 MiB) para exercitar múltiplos chunks sem quebra de linha final.
        let mut conteudo = String::from(
            "|0000|003|1||8A131222555502D2CD834A204E6666E4BFF8B99A1|01012018|31012018|EMPRESA FICTICIA|12345678000195|SP|3550308||00|0|
             |C001|0|
             |C010|12345678000195|1|
",
        );
        let padrao =
            "|C100|0|1|PART1|55|00|001|100||15012018|15012018|100,00|0|||100,00|9||0|||||||0|0|0|0|
";
        let repeticoes = (CHUNK_BYTES / padrao.len()) + 50;
        for _ in 0..repeticoes {
            conteudo.push_str(padrao);
        }
        let linha_9999_esperada = 4 + repeticoes;
        let _ = writeln!(conteudo, "|9999|{linha_9999_esperada}|");
        conteudo.push_str(
            "ASSINATURA_BINARIA_APOS_9999
|C100|0|1|PART1|55|00|001|999||15012018|15012018|999,00|0|||999,00|9||0|||||||0|0|0|0|",
        );

        let tmp = create_a_temp_file(&conteudo, false)?;
        let multi = MultiProgress::with_draw_target(ProgressDrawTarget::hidden());
        let mut sped = read_and_parse_file(tmp.path(), &multi, 0, 1)?;
        sped.sort_records_by_line_number();

        let c100s = sped.obter_lista_registros::<crate::RegistroC100>("C100");
        assert_eq!(c100s.len(), repeticoes);
        assert_eq!(c100s[0].line_number, 4);
        assert_eq!(c100s[repeticoes - 1].line_number, 3 + repeticoes);

        let r9999 = sped.obter_registro::<crate::Registro9999>("9999")?;
        assert_eq!(r9999.line_number, linha_9999_esperada);
        Ok(())
    }
}
