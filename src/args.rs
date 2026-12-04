use clap::{
    CommandFactory, Parser,
    builder::styling::{AnsiColor, Color, Style},
};
use clap_complete::{Generator, Shell, generate};
use claudiofsr_lib::clear_terminal_screen;
use colored::Colorize;
use std::{
    ffi::OsString,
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

const EXEMPLOS_USO: &str = "\
Exemplos:
  efd_contribuicoes -f
      Lista os arquivos SPED EFD encontrados no diretório atual.

  efd_contribuicoes -cr 1 3
      Limpa a tela e analisa os arquivos 1 a 3, gerando o Excel consolidado.

  efd_contribuicoes -psr 4 6 --concat-csv
      Processa em streaming (RAM limitada) e gera o CSV único consolidado 
      além das planilhas de consolidação.

  efd_contribuicoes -kor 1 12
      Extrai todas as chaves únicas ordenadas de operações
      de crédito (CST 50 a 66) em `novo/chaves.txt`.

  efd_contribuicoes -kyor 1 3
      Particiona as chaves por tipo em `novo/chaves-<tipo>-parte<NN>.txt`
      com o padrão de 999 linhas por arquivo.

  efd_contribuicoes -kor 1 3 -y 5000
      Mesmo particionamento por tipo, definindo o máximo de 5000 linhas por arquivo.";

#[derive(Parser, Debug)]
#[command(
    author,
    version,
    about,
    long_about = "Lê, processa e consolida múltiplos arquivos TXT do SPED, \
    gerando relatórios em Excel e CSV.",
    next_line_help = true,
    help_template = APPLET_TEMPLATE,
    after_help = EXEMPLOS_USO,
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

    /// Grava apenas as chaves dos documentos fiscais (NFe, CTe, ...).
    ///
    /// Write only the access keys of the fiscal documents.
    ///
    /// Sem `--keys-lines` (`-y`), grava todas as chaves de 44 dígitos numéricos, únicas e em
    /// ordem crescente, em `novo/chaves.txt` (sem particionamento).
    ///
    /// Com `--keys-lines N` (`-y N`), particiona por tipo (NFe, CTe, MDFe, NFCe, CTeOS e
    /// OUTROS) em `novo/chaves-<tipo>-parte<NN>.txt`, com no máximo `N` linhas por arquivo e
    /// padding dinâmico de zeros (`01`..`99`, `001`..`999`, ...).
    ///
    /// Sem tabelas: Excel e CSV são desativados automaticamente. O progresso é exibido em stderr.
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

    /// Particiona as chaves por tipo em `novo/chaves-<tipo>-parte<NN>.txt` (padrão: 999 linhas se omitido N).
    ///
    /// Split keys by document type into `novo/chaves-<tipo>-parte<NN>.txt` (default: 999 lines if N is omitted).
    #[arg(
        short = 'y',
        long = "keys-lines",
        value_name = "N",
        requires = "keys",
        num_args = 0..=1,
        default_missing_value = "999",
        value_parser = clap::value_parser!(u32).range(1..)
    )]
    pub keys_lines: Option<u32>,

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

    /// Fator de expansão estimado: RAM de pico = tamanho do arquivo x fator (modo global, --stream e --keys).
    ///
    /// Calibre com: /usr/bin/time -v efd_contribuicoes -r 1 (ou -sr 1 no streaming).
    /// (Maximum resident set size / tamanho do arquivo).
    #[arg(long = "mem-factor", default_value_t = 6.0)]
    pub mem_factor: f64,

    /// Limite de workers paralelos (padrão: nº de CPUs); o orçamento de RAM pode reduzi-lo.
    #[arg(short = 'j', long)]
    pub jobs: Option<usize>,
}

/// Flags curtas que consomem o restante do mesmo token quando agrupadas (ex.: `-gzsh`, `-j4`).
const SHORT_FLAGS_COM_VALOR_IMEDIATO: &[char] = &['g', 'm', 'j'];

/// Separa `-y` de agrupamentos de flags curtas quando usado sem número colado
/// (ex.: `-kyopnr 1 3` -> `-y -kopnr 1 3`), permitindo que `clap` aplique o padrão `999`
/// e mantendo compatibilidade com `-y 5000` e `-ky 5000`.
pub fn normalizar_args<I, T>(args: I) -> Vec<OsString>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString>,
{
    let mut resultado = Vec::new();
    let mut apos_duplo_hifen = false;

    for arg in args {
        let os = arg.into();
        if apos_duplo_hifen {
            resultado.push(os);
            continue;
        }

        let Some(s) = os.to_str() else {
            resultado.push(os);
            continue;
        };

        if s == "--" {
            apos_duplo_hifen = true;
            resultado.push(os);
            continue;
        }

        if let Some(rest) = s.strip_prefix('-')
            && !rest.starts_with('-')
            && rest.len() > 1
            && !rest.contains('=')
            && let Some(sem_y) = extrair_y_do_cluster(rest)
        {
            resultado.push(OsString::from("-y"));
            resultado.push(OsString::from(format!("-{sem_y}")));
            continue;
        }

        resultado.push(os);
    }

    resultado
}

fn extrair_y_do_cluster(cluster: &str) -> Option<String> {
    let mut chars = cluster.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if SHORT_FLAGS_COM_VALOR_IMEDIATO.contains(&ch) {
            return None;
        }
        if ch == 'y' {
            let proximo = chars.peek().map(|&(_, c)| c);
            let tem_r_antes = cluster[..idx].contains('r');
            let seguido_de_nao_digito = proximo.is_some_and(|c| !c.is_ascii_digit());
            if seguido_de_nao_digito || (proximo.is_none() && tem_r_antes) {
                let mut sem_y = String::with_capacity(cluster.len() - 1);
                sem_y.push_str(&cluster[..idx]);
                sem_y.push_str(&cluster[idx + 1..]);
                return Some(sem_y);
            }
            return None;
        }
    }
    None
}

impl Arguments {
    /// Faz o parsing dos argumentos da linha de comando com normalização de clusters `-y`.
    pub fn parse_args() -> Self {
        Self::parse_from(normalizar_args(std::env::args_os()))
    }

    /// Faz o parsing a partir de um iterador arbitrário com normalização de clusters `-y`.
    pub fn try_parse_norm<I, T>(itr: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString>,
    {
        Self::try_parse_from(normalizar_args(itr))
    }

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
#[path = "tests/args_cli_tests.rs"]
mod args_cli_tests;

/// Run tests with:
/// cargo test -- --show-output args_tests
#[cfg(test)]
#[path = "tests/args_tests.rs"]
mod args_tests;
