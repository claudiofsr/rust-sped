use clap::{
    ArgAction, CommandFactory, Parser,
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

use crate::{EFDResult, ExcelMemoryMode, MEMORY_FACTOR};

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
{before-help}{about-with-newline}{author-with-newline}
Uso: {usage}

{all-args}";

const EXEMPLOS_COMPLETOS: &str = "\
EXEMPLOS TÍPICOS E COMPLETOS DE USO (dados fictícios)

Fluxo recomendado:
  1) Descubra e numere os arquivos SPED (`-f`).
  2) Analise um intervalo (`-r`), aplicando filtros (`-e`, `-o`, `-t`) se necessário.
  3) Para dezenas/centenas de arquivos grandes, ative `--stream` (`-s`) e/ou `--keys` (`-k`).

1) Descoberta e listagem dos arquivos SPED encontrados (`-f`):
   # Lista e numera os arquivos `PISCOFINS_*.txt` (inclusive em subdiretórios):
   efd-contribuicoes -f

2) Análise padrão e geração de Excel / CSV (`-r`, `-p`, `-n`, `-c`):
   # Analisa apenas o arquivo nº 1 e gera `novo/Info do Contribuinte EFD Contribuicoes.xlsx`:
   efd-contribuicoes -r 1

   # Limpa a tela, analisa os arquivos de 1 a 3 e gera Excel:
   efd-contribuicoes -cr 1 3

   # Analisa de 1 a 12 gerando Excel e CSV (delimitador `|`):
   efd-contribuicoes -pr 1 12

   # Gera somente o CSV, sem planilha Excel (`-pn`):
   efd-contribuicoes -pnr 1 12

3) Filtros de operação e rateio da receita bruta (`-e`, `-o`, `-t`):
   # Retém nos detalhes e nas chaves apenas operações geradoras de crédito (`-o`):
   efd-contribuicoes -or 1 12

   # Remove operações de saída dos detalhes e das chaves (`-e`):
   efd-contribuicoes -er 1 12

   # Exclui saídas e exclui o CST 49 do rateio da receita bruta (considera CST 01 a 09):
   efd-contribuicoes -ter 1 12

4) Extração de chaves de acesso de 44 dígitos (`-k`, `-y`):
   # Grava arquivo único `novo/chaves.txt` apenas das operações de crédito:
   efd-contribuicoes -kor 1 12

   # Separa por tipo (NFe, CTe, MDFe, NFCe, CTeOS, OUTROS) com até 999 linhas por parte:
   efd-contribuicoes -kyor 1 3

   # Separa por tipo definindo o limite de 5000 linhas por arquivo:
   efd-contribuicoes -kor 1 3 -y 5000

   # Extrai chaves respeitando o orçamento de RAM e `--jobs`:
   efd-contribuicoes -ksr 1 12 -j 4

5) Modo streaming para grandes volumes (`-s`, `--xlsx-mensal`, `--concat-csv`):
   # Processa em streaming gerando o Excel consolidado (ou por CNPJ base, se exceder RAM):
   efd-contribuicoes -sr 1 100

   # Gera CSVs parciais em `novo/spill/` e concatena no CSV final único em `novo/`:
   efd-contribuicoes -psr 4 6 --concat-csv

   # Gera um Excel completo por arquivo EFD em `novo/spill/`, sem Excel consolidado:
   efd-contribuicoes -sr 1 100 --xlsx-mensal -n

6) Estratégia de memória do Excel, paralelismo e depuração (`-m`, `-j`, `--mem-factor`, `-d`):
   # Grava linhas progressivamente em disco (menor uso de RAM no Excel):
   efd-contribuicoes -r 1 12 -m constant-memory

   # Padrão equilibrado (`low-memory`) ou máximo desempenho em paralelo (`in-memory`):
   efd-contribuicoes -r 1 12 -m in-memory

   # Limita workers paralelos e calibra fator de estimativa de RAM, com log de depuração:
   efd-contribuicoes -dr 1 12 -j 4 --mem-factor 8

7) Autocompletar de shell (`-g`, `./scripts/update_completions.sh`):
   # Imprime o script de completions para Zsh (ou instale via `./scripts/update_completions.sh --install`):
   efd-contribuicoes -g zsh

8) Integração com `read-xml`, `cruzamento-fiscal` e `join_with_assignments`:
   efd-contribuicoes -pnr 1 3
   read-xml -catrb --collapse-spaces
   cruzamento-fiscal -e \"novo/Info do Contribuinte EFD Contribuicoes.csv\"
   join_with_assignments -1 \"novo/Info do Contribuinte EFD Contribuicoes.csv\" -2 \"Info da Receita sobre o Contribuinte.csv\" -c true -p true";

// Seções da ajuda, exibidas na ordem em que aparecem em `Arguments`.
const SELECAO: &str = "Seleção de arquivos";
const FILTROS: &str = "Filtros e rateio";
const SAIDA: &str = "Arquivos de saída";
const CHAVES: &str = "Chaves de acesso";
const STREAMING: &str = "Modo streaming";
const DESEMPENHO: &str = "Memória e paralelismo";
const GERAL: &str = "Geral";

#[derive(Parser, Debug)]
#[command(
    author,
    version,
    about = "Analisa arquivos SPED EFD Contribuições (PIS/Pasep e Cofins).",
    long_about = concat!(
        "Analisa arquivos SPED EFD Contribuições (PIS/Pasep e Cofins).\n\n\
        Execute no diretório dos arquivos `PISCOFINS_*.txt` (subdiretórios incluídos). \
        Os relatórios em Excel e CSV são gravados em `novo/`.\n\n\
        Repositório: ",
        env!("CARGO_PKG_REPOSITORY")
    ),
    override_usage = concat!(env!("CARGO_PKG_NAME"), " [OPÇÕES]"),
    help_template = APPLET_TEMPLATE,
    styles = get_styles(),
    max_term_width = 100,
    disable_help_flag = true,
    disable_version_flag = true,
)]
pub struct Arguments {
    /// Lista os arquivos SPED EFD encontrados.
    #[arg(short, long, help_heading = SELECAO)]
    pub find: bool,

    /// Analisa o arquivo N ou o intervalo entre dois números.
    ///
    /// Use os números exibidos por `--find`.
    ///
    /// Exemplos: `-r 1` (apenas o primeiro) e `-r 1 5` (do primeiro ao quinto).
    #[arg(short, long, value_name = "N", num_args = 1..=2, help_heading = SELECAO)]
    pub range: Option<Vec<usize>>,

    /// Remove as operações de saída dos detalhes e das chaves.
    #[arg(short, long, help_heading = FILTROS)]
    pub excluir_saidas: bool,

    /// Retém, entre entradas e saídas, somente as que geram crédito.
    ///
    /// São as operações com Natureza da Base de Cálculo dos Créditos.
    #[arg(short, long, help_heading = FILTROS)]
    pub operacoes_de_creditos: bool,

    /// Exclui o CST 49 do rateio da receita bruta.
    ///
    /// A receita bruta passa a considerar os CST 1 a 9, em vez de 1 a 49.
    #[arg(short = 't', long, help_heading = FILTROS)]
    pub excluir_cst_49: bool,

    /// Gera o arquivo CSV.
    #[arg(short = 'p', long = "csv", requires = "range", help_heading = SAIDA)]
    pub print_csv: bool,

    /// Não gera a planilha Excel.
    #[arg(short, long, requires = "range", help_heading = SAIDA)]
    pub no_excel: bool,

    /// Modo de memória usado na geração do Excel.
    #[arg(
        short = 'm',
        long,
        value_enum,
        value_name = "MODO",
        default_value_t = ExcelMemoryMode::default(),
        help_heading = SAIDA
    )]
    pub memory_mode: ExcelMemoryMode,

    /// Grava somente as chaves de acesso dos documentos fiscais (requer `-r`).
    ///
    /// As chaves de 44 dígitos são gravadas sem repetição e em ordem crescente em
    /// `novo/chaves.txt`. Excel e CSV não são gerados. Combine com `-e` ou `-o` para filtrar.
    #[arg(
        short,
        long,
        requires = "range",
        conflicts_with_all = ["find", "debug"],
        help_heading = CHAVES
    )]
    pub keys: bool,

    /// Separa as chaves por tipo, com até N linhas por arquivo (requer `-k`).
    ///
    /// Sem N, usa 999. Os tipos são NFe, CTe, MDFe, NFCe, CTeOS e OUTROS, gravados em
    /// `novo/chaves-<tipo>-parte<NN>.txt`.
    #[arg(
        short = 'y',
        long = "keys-lines",
        value_name = "N",
        requires = "keys",
        num_args = 0..=1,
        default_missing_value = "999",
        value_parser = clap::value_parser!(u32).range(1..),
        help_heading = CHAVES
    )]
    pub keys_lines: Option<u32>,

    /// Processa os arquivos com uso limitado de RAM.
    ///
    /// O Excel consolidado contém somente as abas de consolidação. Se não couber na RAM
    /// estimada, é gerado um Excel por CNPJ base.
    ///
    /// Atenção: cada execução remove os arquivos `.agg`, `.csv`, `.xlsx` e `.tmp` de
    /// `novo/spill/`.
    #[arg(short, long, help_heading = STREAMING)]
    pub stream: bool,

    /// Gera um Excel completo por arquivo EFD em `novo/spill` (requer `-s`).
    ///
    /// Respeita `-e`, `-o`, `-t` e `-m`. Com `-n`, o Excel consolidado não é gerado.
    #[arg(long, requires = "stream", help_heading = STREAMING)]
    pub xlsx_mensal: bool,

    /// Gera o CSV final único (requer `-s` e `-p`).
    #[arg(long, requires_all = ["stream", "print_csv"], help_heading = STREAMING)]
    pub concat_csv: bool,

    /// Limita o número de workers paralelos (padrão: número de CPUs).
    ///
    /// O limite de RAM pode reduzir o número de arquivos simultâneos.
    #[arg(short, long, value_name = "N", help_heading = DESEMPENHO)]
    pub jobs: Option<usize>,

    /// Estimativa do pico de RAM: tamanho do arquivo × F.
    ///
    /// Para calibrar, divida o "Maximum resident set size" de
    /// `/usr/bin/time -v efd-contribuicoes -r 1` pelo tamanho do arquivo.
    #[arg(long, value_name = "F", default_value_t = MEMORY_FACTOR, help_heading = DESEMPENHO)]
    pub mem_factor: f64,

    /// Limpa a tela do terminal antes da análise.
    #[arg(short, long, help_heading = GERAL)]
    pub clear_terminal: bool,

    /// Exibe mensagens de depuração.
    #[arg(short, long, help_heading = GERAL)]
    pub debug: bool,

    /// Imprime o script de autocompletar do shell indicado.
    ///
    /// Para gerar e instalar a partir do código-fonte: `./scripts/update_completions.sh --install`.
    #[arg(
        short = 'g',
        long = "generate",
        value_enum,
        value_name = "SHELL",
        help_heading = GERAL
    )]
    pub generator: Option<Shell>,

    /// Exibe exemplos típicos e completos de uso (dados fictícios).
    #[arg(short = 'X', long = "exemplos", help_heading = GERAL)]
    pub exemplos: bool,

    /// Exibe a ajuda (`-h` resumida, `--help` detalhada).
    #[arg(short = 'h', long = "help", action = ArgAction::Help, help_heading = GERAL)]
    pub ajuda: Option<bool>,

    /// Exibe a versão.
    #[arg(short = 'V', long = "version", action = ArgAction::Version, help_heading = GERAL)]
    pub versao: Option<bool>,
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

    /// Formata os exemplos completos de uso com cabeçalho da aplicação.
    pub fn formatar_exemplos() -> String {
        format!(
            "{} v{} — analisador de arquivos SPED EFD Contribuições (PIS/Pasep e Cofins)\n{}\n\n{}\n",
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION"),
            env!("CARGO_PKG_AUTHORS"),
            EXEMPLOS_COMPLETOS,
        )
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
