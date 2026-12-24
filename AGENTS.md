# Mandamentos Definitivos do Projeto (efd-contribuicoes)

## 01. Sigilo e Segurança de Dados (Prioridade Máxima)

Ofuscar obrigatoriamente dados sigilosos de EFD Contribuições, documentos fiscais
(NF-e, NFC-e, CT-e, MDF-e, CT-e OS) e arquivos XML, utilizando exclusivamente dados
fictícios no código e nos testes do projeto.

## 02. A EFD Contribuições é a Fonte da Verdade (Fidelidade de Extração, CSV e XLSX)

Se a EFD não contém determinado campo, o campo correspondente no CSV/XLSX deve ser
reconhecido como ausente — nunca preenchido, inventado, inferido ou convertido em zero.
Distinguir rigorosamente três situações:

- Campo inexistente: registrar como ausente, None.
- Campo existente com valor qualquer (inclusive Zero): preservar valor, Some(valor).
- Campo existente composto por espaços em branco ou vazio: registrar como ausente, None.

Vale para todos os blocos e registros (0, A, C, D, F, I, M, P, 1 e 9), para os detalhes,
para as consolidações e para as chaves de acesso. Não substituir ausência de informação
por zero, `00000000`, `<N/D>` ou qualquer outra coisa.
Trata-se de auditoria fiscal: nada pode ser inventado.

Exceções (lista fechada):

1. (src/structures/sped_context.rs) fn consolidar_nomes_mais_frequentes() (maioria simples, desempate alfanumérico)
2. Data de Emissão: quando nem o registro nem o seu registro pai declaram a data,
   usar o Período de Apuração (campo DT_INI do registro 0000). Vale somente para
   a Data de Emissão; a Data de Entrada ausente permanece None.

Seguir o
'GUIA PRATICO DA EFD Contribuicoes - PIS e COFINS', versão 1.35 ou superior.

## 03. Proibição de Inferências Divergentes e Sobrescritas Indevidas

Não aplicar inferências que divirjam do que a EFD declara e nunca sobrescrever campos
cadastrais com informação fantasiosa, imprecisa ou incorreta, fora das exceções do item 02.
Classificações derivadas (natureza da base de cálculo, tipo de crédito,
correlação PIS/COFINS) seguem o Guia Prático e jamais contradizem campo declarado.

## 04. Formatação Estrita de Chaves

Não formatar chaves com adição de aspas (") ou apóstrofos. CNPJ e CPF são códigos
alfanuméricos com dígito verificador. `src/fiscal/chave.rs` concentra a `struct Chave`
com todas as suas propriedades como métodos.

## 05. Melhores Práticas, Arquitetura, Desempenho e Concorrência (Rayon)

Adotar as melhores práticas de Rust, preservando desempenho, segurança de memória e
segurança de tipos. Analisar continuamente arquitetura, concorrência com Rayon, consumo
de memória, segurança e qualidade do código, investigando bugs e refatorando quando
necessário.

## 06. Simplicidade, Beleza e Clareza Idiomática

Clareza, elegância, simplicidade, legibilidade e intenção explícita. Evitar abstrações
desnecessárias, complexidade artificial, excesso de comentários e construções difíceis
de compreender. Preferir o código simples ao engenhoso; abstrações somente quando
agregarem valor; funções pequenas, coesas e com responsabilidade clara.
Princípio orientador: o melhor código resolve corretamente o problema com o mínimo de
complexidade.

## 07. Deep DRY (Zero Duplicidade)

Não admitir duplicidade de struct, enum, método, função, constante ou alias. Cada regra
(máscara de CNPJ/CPF/NCM/chave, módulo 11, catálogo de modelos, tabela CST) tem uma única
autoridade no projeto.

## 08. Remoção de Código Morto e Zero Compatibilidade Retroativa

Não guardar compatibilidade com versões anteriores nem manter código velho, temporário,
morto ou obsoleto — inclusive documentação e testes de código removido.

## 09. Blindagem por Testes Automatizados e de Regressão

Toda funcionalidade essencial ou recém-implementada tem teste automatizado; toda correção
de bug tem teste de regressão. Testes claros, simples e fáceis de manter, em `src/tests/`,
ligados ao módulo por `#[path]`, garantindo os resultados caso futuros `fixnn.py` alterem
o código.

## 10. Isolamento de Caracteres nos fixnn.py

Nos scripts, isolar com `chr(x)` as sequências que causam conflito no navegador
(cercas de código, `###`, `---`, `===`), nunca literais no fonte do script.
Usar o dicionário `MARCAS` e a função `expandir`.

### Caracteres que causam conflito no navegador ficam isolados: nunca literais no codigo-fonte deste script.

````python
MARCAS = {
    "#": chr(35) * 1,
    "##": chr(35) * 2,
    "###": chr(35) * 3,
    "```": chr(96) * 3,
    "---": chr(45) * 3,
    "===": chr(61) * 3,
}

def expandir(texto: str) -> str:
    for marca, valor in MARCAS.items():
        texto = texto.replace(marca, valor)
    return texto
````

## 11. Identificar Correlações e Associações Declaradas na EFD

Correlacionar somente o que os registros declaram:

- C100 → C170/C175; C180 → C181/C185; C190 → C191/C195, com C198/C199 posteriores.
- C380, C400/C405, C490 (com C499), C600, C860 → seus itens.
- C500 → C501/C505; D100 → D101/D105; D200, D500, D600 → seus itens.
- M100 → M105 e M500 → M505: correlação das alíquotas de PIS e COFINS.
- 1100/1500: crédito apurado em período anterior, distinto do próprio mês.
- 0111: receita bruta para rateio; 0200/0150: item e participante por código declarado.

Regra: a EFD é a única fonte da verdade. Não inferir, criar nem completar relações que
não estejam declaradas nela.

## 12. Struct e Enum com Serde; Sem macro! nas Construções

Adotar `struct` e `enum` com `serde` em todo o projeto e evitar `macro!` em suas
construções. Exceções: src/structures e src/sped_file.rs

## 13. Execução Direta de Alterações via fixnn.py (nn: 01, 02, 03, ...)

Ao executar `./fix01.py` (02, 03, em diante) em `~/Documents/Rust/projects/efd_contribuicoes`,
aplicar as alterações diretamente nos arquivos do projeto, em estrita conformidade com
todos os mandamentos anteriores. O que já foi corretamente implementado não é
reapresentado, por economia e agilidade. Cada `fixnn.py` é idempotente e cirúrgico.
