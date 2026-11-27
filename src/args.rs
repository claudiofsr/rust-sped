use clap::{
    CommandFactory, Parser,
    builder::styling::{AnsiColor, Color, Style},
};
use clap_complete::{Generator, Shell, generate};
use claudiofsr_lib::clear_terminal_screen;
use colored::Colorize;
use std::{
    io,
    process, // process::exit(1)
    str,
};

use crate::{EFDResult, ExcelMemoryMode};

/// Define os estilos de cores para o terminal (Interface Moderna).
///
/// <https://stackoverflow.com/questions/74068168/clap-rs-not-printing-colors-during-help>
pub fn get_styles() -> clap::builder::Styles {
    let cyan = Color::Ansi(AnsiColor::Cyan);
    let green = Color::Ansi(AnsiColor::Green);
    let yellow = Color::Ansi(AnsiColor::Yellow);

    clap::builder::Styles::styled()
        .placeholder(Style::new().fg_color(Some(yellow)))
        .usage(Style::new().fg_color(Some(cyan)).bold())
        .header(Style::new().fg_color(Some(cyan)).bold().underline())
        .literal(Style::new().fg_color(Some(green)))
}

/// Template para customizar a exibição do Help.
const APPLET_TEMPLATE: &str = "\
{before-help}
{about}
{author-with-newline}
{usage-heading} {usage}

{all-args}
{after-help}";

#[derive(Parser, Debug)]
#[command(
    author,
    version,
    about,
    long_about = "Lê, processa e consolida múltiplos arquivos TXT do SPED, \
    gerando relatórios em Excel e CSV.",
    next_line_help = true,
    help_template = APPLET_TEMPLATE,
    styles = get_styles(),
)]
pub struct Arguments {
    /// Limpa a tela do terminal antes de apresentar a análise.
    ///
    /// Clear the terminal screen before presenting the analysis of EFD files.
    #[arg(short('c'), long("clear_terminal"), default_value_t = false)]
    pub clear_terminal: bool,

    /// Ativar mensagens de debug (ex: detalhes de correlações do Bloco M).
    #[arg(short = 'd', long)]
    pub debug: bool,

    /// Exclui itens de operações de SAÍDA dos arquivos finais (Excel/CSV).
    ///
    /// Delete output operations items from Excel and CSV files.
    ///
    /// Ou seja, não imprimir nos arquivos finais as operações em que:
    ///
    /// Tipo de Operação = Saídas
    #[arg(
        short,
        long,
        value_parser,
        verbatim_doc_comment,
        default_value_t = false
    )]
    pub excluir_saidas: bool,

    /// Excluir CST 49 do Rateio da Receita Bruta.
    ///
    /// Ou seja, restringir o intervalo de '1 <= CST <= 49'
    /// para '1 <= CST <= 9' no cálculo da Receita Bruta utilizada
    /// no rateio dos créditos.
    #[arg(
        short('t'),
        long,
        value_parser,
        verbatim_doc_comment,
        default_value_t = false
    )]
    pub excluir_cst_49: bool,

    /// Listar arquivos SPED EFD encontrados no diretório atual.
    ///
    /// Find SPED EFD files.
    #[arg(
        short,
        long,
        value_parser,
        verbatim_doc_comment,
        default_value_t = false
    )]
    pub find: bool,

    /// Exibe apenas as chaves dos documentos fiscais (NFe, CTe, ...), uma por linha.
    ///
    /// Print only the access keys of the fiscal documents, one per line.
    ///
    /// Imprime exclusivamente chaves de 44 dígitos numéricos, únicas e em ordem
    /// crescente (sem tabelas; Excel e CSV são desativados automaticamente).
    ///
    /// Combine com -o e/ou -e para filtrar as chaves como nos arquivos finais.
    ///
    /// Funciona também com --stream.
    #[arg(
        short = 'k',
        long,
        verbatim_doc_comment,
        requires = "range",
        conflicts_with_all = ["find", "debug"]
    )]
    pub keys: bool,

    /**
    Gera o arquivo de auto-complete para o shell especificado (bash, zsh, fish, etc).

    If provided, outputs the completion file for given shell.

    Usage example with Z-shell ou Zsh:

    #### Example (as root):

    Generate completions to efd_contribuicoes.

    Visible to all system users.

    ```console

    mkdir -p /usr/local/share/zsh/site-functions

    efd_contribuicoes -g zsh > /usr/local/share/zsh/site-functions/_efd_contribuicoes

    rustup completions zsh > /usr/local/share/zsh/site-functions/_rustp

    rustup completions zsh cargo > /usr/local/share/zsh/site-functions/_cargo

    compinit && zsh

    ```

    See `rustup completions` for detailed help.
    */
    #[arg(short('g'), long("generate"), value_enum)]
    pub generator: Option<Shell>,

    /// Seleciona o modo de consumo de memória para a geração da planilha Excel.
    ///
    /// Select the memory consumption mode for generating the Excel spreadsheet.
    #[arg(
        short('m'),
        long("memory-mode"),
        value_enum,
        verbatim_doc_comment,
        default_value_t = ExcelMemoryMode::default()
    )]
    pub memory_mode: ExcelMemoryMode,

    /// Retém apenas itens que geram crédito (50 <= CST <= 66).
    ///
    /// Retain only credit entries (50 <= CST <= 66)
    ///
    /// Reter apenas itens de operações de crédito em arquivos Excel e CSV.
    ///
    /// Ou seja, imprimir nos arquivos finais itens de operações com alguma
    ///
    /// Natureza da Base de Cálculo.
    #[arg(
        short,
        long,
        value_parser,
        verbatim_doc_comment,
        default_value_t = false
    )]
    pub operacoes_de_creditos: bool,

    /// Gerar arquivo CSV.
    ///
    /// Print CSV (Comma Separated Values) file.
    #[arg(
        short('p'),
        long("csv"),
        value_parser,
        verbatim_doc_comment,
        default_value_t = false,
        requires = "range"
    )]
    pub print_csv: bool,

    /// Desativar a criação da planilha Excel (habilitada por padrão).
    ///
    /// Do NOT generate the Excel (.xlsx) file.
    ///
    /// Por padrão, o programa sempre gera o arquivo Excel.
    /// Use esta opção para desativar essa geração.
    #[arg(
        short,
        long,
        verbatim_doc_comment,
        default_value_t = false,
        requires = "range"
    )]
    pub no_excel: bool,

    /// Selecione arquivos SPED EFD para analisar especificando o intervalo
    ///
    /// Select SPED EFD files to analyze by specifying the range.
    ///
    /// Seja N o número de arquivos SPED EFD encontrados no diretório.
    ///
    /// Para analisar apenas um arquivo X (número inteiro de 1 a N) digite a opção: --range X ou -r X.
    ///
    /// Para analisar arquivos de X a Y (inteiros de 1 a N) digite a opção: --range X Y ou -r X Y.
    ///
    /// Exemplo: '-r 1' (apenas o primeiro), '-r 1 5' (do primeiro ao quinto).
    #[arg(short, long, value_parser, verbatim_doc_comment, required = false, num_args = 1..=2)]
    pub range: Option<Vec<usize>>,

    /// Modo streaming: processa arquivos com uso limitado de RAM.
    ///
    /// Cada arquivo gera dados temporários em `novo/spill` durante o processamento.
    /// Consolida todos os CNPJs em um único Excel (ou um por CNPJ base se exceder
    /// a RAM disponível), contendo apenas as abas de consolidação.
    #[arg(short = 's', long)]
    pub stream: bool,

    /// Gera um arquivo Excel mensal (com as 3 abas) por arquivo EFD em `novo/spill` (modo --stream).
    ///
    /// Inclui a aba detalhada `Itens de Docs Fiscais`, respeitando -e, -o, -t e -m.
    /// Pode ser combinado com -n (--no-excel) para gerar apenas os arquivos mensais.
    #[arg(long = "xlsx-mensal", requires = "stream")]
    pub xlsx_mensal: bool,

    /// Gera o CSV final único, idêntico ao do modo global (modo --stream; requer -p).
    #[arg(long = "concat-csv", requires_all = ["stream", "print_csv"])]
    pub concat_csv: bool,

    /// Fator de expansão estimado: RAM de pico = tamanho do arquivo x fator (modo --stream).
    ///
    /// Calibre com: /usr/bin/time -v efd_contribuicoes -sr 1
    /// (Maximum resident set size / tamanho do arquivo).
    #[arg(long = "mem-factor", requires = "stream", default_value_t = 6.0)]
    pub mem_factor: f64,

    /// Máximo de arquivos analisados simultaneamente (padrão: nº de CPUs).
    ///
    /// O orçamento de RAM pode reduzir esse número automaticamente.
    #[arg(short = 'j', long)]
    pub jobs: Option<usize>,
}

impl Arguments {
    /// Executa comandos iniciais
    pub fn start(&self) -> EFDResult<()> {
        if let Some(generator) = self.generator {
            self.print_completions(generator);
        }

        if self.clear_terminal {
            clear_terminal_screen();
        }

        Ok(())
    }

    /// Retorna o nome do executável definido no Cargo.toml.
    pub fn get_app_name(&self) -> String {
        Arguments::command().get_name().to_string()
    }

    /// Print shell completions to standard output
    pub fn print_completions<G>(&self, r#gen: G)
    where
        G: Generator + std::fmt::Debug,
    {
        let mut cmd = Arguments::command();
        let cmd_name = cmd.get_name().to_string();
        let mut stdout = io::stdout();

        let log_msg = format!("Gerando arquivo de auto-complete para {gen:?}...").green();
        log::debug!("{}", log_msg);

        generate(r#gen, &mut cmd, cmd_name, &mut stdout);
        process::exit(0);
    }

    /// Exibe a mensagem de ajuda padrão do clap.
    pub fn print_help_msg(&self) -> EFDResult<()> {
        let mut cmd = Arguments::command();
        cmd.print_help()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests_args {
    use super::*;

    /// Verifica se a estrutura do CLI está íntegra e sem conflitos de nomes/flags.
    #[test]
    fn verify_cli() {
        use clap::CommandFactory;
        Arguments::command().debug_assert()
    }

    #[test]
    fn dependencias_de_flags_no_cli() {
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "-s", "--concat-csv"]).is_err());
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "-p", "--concat-csv"]).is_err());
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "-s", "-p", "--concat-csv"]).is_ok());

        assert!(Arguments::try_parse_from(["efd", "-f"]).is_ok());
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "--mem-factor", "4"]).is_err());
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "-s", "--mem-factor", "4"]).is_ok());
    }

    #[test]
    fn keys_exige_range_e_nao_combina_com_find_nem_debug() {
        assert!(Arguments::try_parse_from(["efd", "-k"]).is_err());
        assert!(Arguments::try_parse_from(["efd", "--keys"]).is_err());
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k"]).is_ok());
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "--keys"]).is_ok());
        assert!(Arguments::try_parse_from(["efd", "-kr", "1"]).is_ok());
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k", "-f"]).is_err());
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k", "-d"]).is_err());
    }

    #[test]
    fn keys_combina_com_filtros_stream_e_aceita_flags_de_arquivo() {
        let args = Arguments::try_parse_from(["efd", "-r", "1", "-k", "-o", "-e", "-s"]).unwrap();
        assert!(args.keys && args.operacoes_de_creditos && args.excluir_saidas && args.stream);

        // Excel/CSV não conflitam no parse: a desativação é feita em `AppConfig`.
        assert!(Arguments::try_parse_from(["efd", "-r", "1", "-k", "-p", "-n"]).is_ok());

        let sem_keys = Arguments::try_parse_from(["efd", "-r", "1"]).unwrap();
        assert!(!sem_keys.keys);
    }
}
