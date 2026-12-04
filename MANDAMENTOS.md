# Mandamentos do projeto

1. Ofuscar dados sigilosos de EFD Contribuições com dados fictícios.
2. Não manter compatibilidade com código velho, temporário, morto ou obsoleto. Removê-lo sempre.
3. Toda funcionalidade essencial deve ter teste automatizado.
4. Toda correção de bug deve incluir teste de regressão.
5. Deep DRY: nenhuma duplicidade de classe, método, função, constante ou alias.
6. Reter as informações dos arquivos EFD Contribuições (única fonte da verdade).
7. Seguir os Blocos, Registros e regras da versão mais atual do
   "Guia Prático da EFD Contribuições - PIS e Cofins".
8. Não omitir dados existentes na EFD Contribuições.
9. Não sobrescrever campos cadastrais com informação fantasiosa, imprecisa ou incorreta.
10. Não aplicar inferências que divirjam da EFD original, exceto nomes de participantes
    (e equivalentes) relativos a CPF ou CNPJ, quando ausentes.
11. Simplicidade, beleza e fácil compreensão: código claro, idiomático e direto;
    abstrações somente quando agregarem valor; funções pequenas e coesas; desempenho
    e segurança de memória e de tipos preservados; testes igualmente claros.

Princípio orientador: resolver corretamente o problema com o mínimo de complexidade.

## Testes

Os testes ficam em `src/tests/`, ligados ao módulo testado por `#[path]`.
