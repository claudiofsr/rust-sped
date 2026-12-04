# TODO: desempenho e uso de RAM

> Origem: leitura do código, sem profiling. **Todos os ganhos são hipóteses** até serem medidos.
> Regras: `MANDAMENTOS.md` (em especial 3, 4, 5, 6 a 8 e 11).

## Critérios para concluir um item

- [ ] `cargo test` e `cargo clippy --all-targets` sem erros.
- [ ] Teste automatizado do comportamento alterado.
- [ ] CSV, chaves, XLSX e resumo equivalentes antes e depois (`benchmark.py compare`).
- [ ] Tempo ou pico de RAM melhora além da variação entre execuções.
- [ ] Sem ganho mensurável e sem simplificar o código: descartar a mudança.

## 0. Linha de base (antes de qualquer mudança)

- [ ] Medir os cenários: `-r 1 N -p` (padrão), `-sr 1 N -p --concat-csv` (streaming) e `-kr 1 N` (chaves).
- [ ] Usar massa real e grande. `examples/efd_data_random` serve apenas como teste rápido.
- [ ] Separar o custo das fases com `-d` (análise, consolidação, XLSX e CSV).

## 1. Fazer primeiro

### 1.1 Compartilhar textos repetidos em `DocsFiscais` (RAM e tempo)

- [ ] CNPJ do estabelecimento e do participante, CPF e NCM: formatar uma vez e compartilhar o `Arc<str>`.
- [ ] Manter as chaves de busca do `SpedContext` com o valor original (sem formatação).
- [ ] Cobrir o participante informado direto no registro, sem cadastro no 0150.
- [ ] Modelo do documento fiscal: usar tabela pronta, sem `format!` por documento.
- [ ] Registro: avaliar `CompactString` (sem alocação, mas 8 bytes maior que `Arc<str>`) ou um `Arc` compartilhado.
- [ ] Teste: `Arc::ptr_eq` entre documentos do mesmo estabelecimento.

Estimativa não medida: até cerca de 200 bytes por documento (cerca de 200 MB por milhão).

### 1.2 Compartilhar a chave do documento (RAM e tempo)

- [ ] Formatar a chave uma vez no registro pai.
- [ ] Teste: itens da mesma nota compartilham o `Arc`; `normalizar_chave` continua válida.

O ganho depende do número de itens por nota. Pode ir junto com 1.1.

### 1.3 Ler cada arquivo uma só vez (tempo e E/S)

- [ ] `initialize_progressbar`: trocar a contagem de linhas pelo tamanho em bytes.
- [ ] Avançar a barra pelo tamanho de cada bloco lido, incluindo o cabeçalho.
- [ ] Teste: a leitura continua parando em `|9999|`.

Com o arquivo já em cache, o ganho tende a ser menor. Medir também em disco lento.

### 1.4 Alocar o vetor de campos uma vez por linha (tempo)

- [ ] `parse_sped_fields`: `Vec::with_capacity(48)` seguido de `extend`.
- [ ] Teste: linha com mais de 48 campos continua íntegra.

## 2. Maior retorno estrutural (fazer isoladamente)

### 2.1 Consolidar uma única vez (tempo e simplicidade)

- [ ] Somar acumuladores por arquivo e fundi-los, como no `--stream`, nos dois modos.
- [ ] Preservar a ordem (CNPJ, ano, mês, arquivo): no rateio, o último valor atribuído vence.
- [ ] Remover `decidir_consolidacao_paralela` e os testes que só existem para ela.
- [ ] Teste: saída do modo padrão igual à do streaming com vários CNPJs e períodos.

## 3. Ganho menor ou localizado

- [ ] `get_string_utf8`: retornar `Cow<str>` e não copiar linhas UTF-8.
- [ ] `ChunkReader`: reservar folga no bloco de 1 MiB para completar a última linha sem realocar.
- [ ] Reduzir o `BufReader` de 8 MiB na leitura (economia de poucos MiB por arquivo simultâneo).
- [ ] Liberar cada bloco ao fim da sua extração. Como os blocos rodam em paralelo, o efeito no pico pode ser pequeno.
- [ ] Liberar os blocos P e 9 logo após a leitura (continuam sendo analisados; ganho provavelmente pequeno).

## 4. Experimentos (só adotar com medição)

- [ ] Remover o `Box` de `SpedRecord`. Evita uma alocação por linha, mas passa a mover por valor um tipo do tamanho da maior variante; o saldo é incerto.
- [ ] `incremental = false` no perfil `release`.
- [ ] Alocador `mimalloc`: comparar tempo **e** RAM.
- [ ] Otimização guiada por perfil (PGO).

## 5. Somente se a medição justificar

- [ ] Manter um `Vec<DocsFiscais>` por arquivo, sem concatenar. É a mudança mais invasiva.

## Sem alterar o código

- `-m constant-memory`: menos RAM na geração do Excel.
- `-s`: indicado para muitos arquivos.

## Não fazer

- Ignorar registros no parse ou omitir dados (mandamentos 6 e 8).
- Usar `f64` nos cálculos monetários.
- Trocar os registros por referências ao texto original, pela complexidade (mandamento 11).

## Ordem sugerida

| Entrega | Itens |
|---|---|
| Linha de base | 0 |
| `fix03.py` | 1.1 e 1.2 |
| `fix04.py` | 1.3 e 1.4 |
| `fix05.py` | 2.1 |
| Depois, um por vez | 3, 4 e 5 |
