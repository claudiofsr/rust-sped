# rust-sped

Analisador de arquivos **SPED EFD Contribuições** (PIS/Pasep e Cofins) em linha de comando, escrito em Rust. O programa lê vários arquivos TXT e gera relatórios em Excel e CSV. O executável chama-se `efd_contribuicoes`.

## Recursos

- Planilha Excel com as abas **Itens de Docs Fiscais**, **Consolidação CST** e **Análise dos Créditos**.
- Exportação opcional em CSV, com campos separados por `|`.
- Filtros para excluir saídas ou reter, entre entradas e saídas, somente operações de crédito.
- Extração das chaves de acesso de documentos fiscais.
- Processamento paralelo, com planejamento conforme a RAM disponível.
- Modo streaming para grandes volumes de arquivos.
- Suporte ao **CNPJ alfanumérico**.

## Instalação

Requer Rust **1.100.0** ou superior (`rustup update stable`).

```console
git clone https://github.com/claudiofsr/rust-sped
cd rust-sped
cargo install --path . --locked
```

O executável é instalado em `$HOME/.cargo/bin`. Se necessário, inclua esse diretório no `PATH` (em `~/.bashrc` ou `~/.zshrc`):

```bash
export PATH="$HOME/.cargo/bin:$PATH"
```

Para apenas compilar, use `cargo build --release`. O binário fica em `target/release/`.

## Uso rápido

Execute o programa no diretório que contém os arquivos SPED.

```console
efd_contribuicoes -f              # lista e numera os arquivos encontrados
efd_contribuicoes -r 1            # analisa o arquivo nº 1
efd_contribuicoes -r 1 12         # analisa os arquivos de 1 a 12
efd_contribuicoes -r 1 12 -p      # gera Excel e CSV
efd_contribuicoes -r 1 12 -pn     # gera somente CSV
efd_contribuicoes -r 1 12 -o      # detalhes somente das operações de crédito
```

São localizados, inclusive em subdiretórios, os arquivos no padrão `PISCOFINS_<dígitos…>_<dígitos…>.txt`: cada um dos dois trechos após `_` deve começar com ao menos dois dígitos. A busca não diferencia maiúsculas de minúsculas.

## Opções

| Opção | Descrição |
|---|---|
| `-f`, `--find` | Lista os arquivos SPED EFD encontrados |
| `-r`, `--range X [Y]` | Seleciona o arquivo X ou o intervalo de X a Y |
| `-p`, `--csv` | Gera CSV (requer `-r`) |
| `-n`, `--no-excel` | Não gera Excel (requer `-r`) |
| `-e`, `--excluir-saidas` | Remove as operações de saída dos detalhes e das chaves |
| `-o`, `--operacoes-de-creditos` | Entre entradas e saídas, retém nos detalhes e nas chaves somente as que geram crédito (com natureza da base de cálculo) |
| `-t`, `--excluir-cst-49` | No rateio da receita bruta, considera CST 1 a 9 em vez de 1 a 49 |
| `-m`, `--memory-mode MODO` | Modo de memória do Excel: `low-memory` (padrão), `constant-memory` ou `in-memory` |
| `-j`, `--jobs N` | Limita o número de workers paralelos |
| `--mem-factor F` | Estimativa de pico de RAM por tamanho de arquivo (padrão: 6) |
| `-s`, `--stream` | Ativa o modo streaming |
| `--xlsx-mensal` | Gera um Excel completo por arquivo (requer `-s`) |
| `--concat-csv` | Gera um CSV final único (requer `-s` e `-p`) |
| `-k`, `--keys` | Extrai somente as chaves de acesso (requer `-r`) |
| `-y`, `--keys-lines [N]` | Divide as chaves por tipo, com até N linhas por arquivo (padrão: 999; requer `-k`) |
| `-c`, `--clear_terminal` | Limpa a tela antes da análise |
| `-d`, `--debug` | Exibe mensagens de depuração |
| `-g`, `--generate SHELL` | Gera o script de autocompletar |
| `-h`, `--help` | Exibe a ajuda |
| `-V`, `--version` | Exibe a versão |

## Arquivos gerados

| Caminho | Conteúdo |
|---|---|
| `novo/Info do Contribuinte EFD Contribuicoes.xlsx` | Planilha Excel |
| `novo/Info do Contribuinte EFD Contribuicoes.csv` | CSV (com `-p`; no streaming, também requer `--concat-csv`) |
| `efd_contribuicoes-output.txt` | Resumo da execução, no diretório atual |
| `novo/spill/` | Arquivos intermediários e por EFD do modo streaming |
| `novo/chaves.txt` | Chaves de acesso (`-k`) |
| `novo/chaves-<tipo>-parte<NN>.txt` | Chaves divididas por tipo (`-k -y`) |

## Modo streaming

Indicado para muitos arquivos ou arquivos grandes. Cada EFD é analisado, reduzido a um checkpoint (`.agg`) em `novo/spill/` e descartado da memória. Ao final, os checkpoints são consolidados.

```console
efd_contribuicoes -s -r 1 100                      # Excel de consolidação
efd_contribuicoes -s -r 1 100 -p                   # + um CSV por arquivo em novo/spill
efd_contribuicoes -s -r 1 100 -p --concat-csv      # + CSV final único em novo/
efd_contribuicoes -s -r 1 100 --xlsx-mensal        # + um Excel completo por arquivo
efd_contribuicoes -s -r 1 100 --xlsx-mensal -n     # somente os Excel por arquivo
```

- O Excel consolidado contém somente as abas **Consolidação CST** e **Análise dos Créditos**.
- Se a consolidação única não couber no orçamento de RAM estimado, é gerado um Excel por CNPJ base em `novo/<cnpj_base>/`.
- O CSV de `--concat-csv` segue o mesmo formato, ordem e numeração de linhas do modo padrão.

> **Atenção:** cada execução em streaming começa removendo os arquivos `.agg`, `.csv`, `.xlsx` e `.tmp` de `novo/spill/`. Não há retomada de uma execução anterior. Copie o que quiser preservar antes de executar novamente.

## Chaves de acesso

```console
efd_contribuicoes -k -r 1 12              # arquivo único: novo/chaves.txt
efd_contribuicoes -ko -r 1 12             # somente operações de crédito
efd_contribuicoes -ky -r 1 12             # por tipo, 999 linhas por arquivo
efd_contribuicoes -k -y 5000 -r 1 12      # por tipo, 5000 linhas por arquivo
```

As chaves têm 44 dígitos, não se repetem e são gravadas em ordem crescente. Os tipos são NFe (55), CTe (57), MDFe (58), NFCe (65), CTeOS (67) e OUTROS.

Neste modo não são gerados Excel nem CSV, e `-k` não pode ser combinado com `-f` ou `-d`. Arquivos de chaves de execuções anteriores são removidos antes da gravação.

## Memória e paralelismo

O número de arquivos analisados simultaneamente é limitado a partir de uma estimativa: tamanho do arquivo × `--mem-factor`, dentro de 90% da RAM disponível. Se o maior arquivo exceder esse limite, o programa avisa e processa um arquivo por vez. Trata-se de uma estimativa, não de um teto garantido.

Para calibrar o fator, divida o *Maximum resident set size* pelo tamanho do arquivo:

```console
/usr/bin/time -v efd_contribuicoes -r 1
```

## CNPJ alfanumérico

- São aceitos 14 caracteres: 12 alfanuméricos seguidos de 2 dígitos verificadores numéricos.
- Os separadores `.`, `/`, `-`, espaço e tabulação são removidos, e letras minúsculas são convertidas em maiúsculas.
- Quando há letras, os dois dígitos verificadores são conferidos (módulo 11).
- CNPJs somente numéricos têm o formato validado, mas **os dígitos verificadores não são conferidos**.

A validação pela trait `ToCNPJ` é aplicada ao CNPJ do Registro 0000. Exemplo: `12.ABC.345/01DE-35`.

### Testes relacionados

| Teste | Arquivo | O que verifica |
|---|---|---|
| `aceita_cnpj_alfanumerico_com_dv_oficial` | `src/blocos/bloco_0/registro_0000.rs` | Aceitação, normalização e CNPJ base |
| `rejeita_dv_invalido_no_cnpj_alfanumerico` | `src/blocos/bloco_0/registro_0000.rs` | Rejeição de dígito verificador incorreto |
| `formata_cnpj_alfanumerico_sem_trocar_os_caracteres` | `src/structures/docs_fiscais.rs` | Formatação para exibição |
| `cabecalho_shard_preserva_raiz_cnpj_alfanumerica` | `src/spill.rs` | Preservação da raiz no checkpoint |
| `escrita_direta_docs_fiscais_funciona_com_todos_os_campos_em_todos_os_modos` | `src/excel_worksheets.rs` | Geração de Excel com dados que incluem CNPJ alfanumérico |

```console
cargo test alfanumeric     # testes com "alfanumeric" no nome
cargo test cnpj            # testes com "cnpj" no nome
```

## Autocompletar

Exemplo para Zsh:

```console
mkdir -p ~/.zfunc
efd_contribuicoes -g zsh > ~/.zfunc/_efd_contribuicoes
```

Em `~/.zshrc`, antes de `compinit`, adicione `fpath=(~/.zfunc $fpath)`. Há scripts prontos para Bash, Elvish, Fish, PowerShell e Zsh em [`completions/`](completions/).

## Desenvolvimento

```console
cargo fmt
cargo clippy --all-targets
cargo test
cargo bench
cargo doc --open
cargo run --example run examples/efd_data_random   # exemplo com dados fictícios
```

O código proíbe `unsafe` (`unsafe_code = "forbid"`).

## Privacidade

Arquivos SPED contêm dados fiscais e cadastrais. Não os publique em *issues* ou no repositório, e revise os relatórios gerados antes de compartilhá-los.

## Licença

[BSD-3-Clause](LICENSE).
