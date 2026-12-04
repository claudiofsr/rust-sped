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
