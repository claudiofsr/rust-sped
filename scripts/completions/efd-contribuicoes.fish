complete -c efd-contribuicoes -s r -l range -d 'Analisa o arquivo N ou o intervalo entre dois números' -r
complete -c efd-contribuicoes -s m -l memory-mode -d 'Modo de memória usado na geração do Excel' -r -f -a "constant-memory\t'Grava as linhas progressivamente em disco: menor uso de RAM'
low-memory\t'Estruturas compactas com textos compartilhados: pouca RAM'
in-memory\t'Monta as abas em paralelo na memória: mais rápido, usa mais RAM'"
complete -c efd-contribuicoes -s y -l keys-lines -d 'Separa as chaves por tipo, com até N linhas por arquivo (requer `-k`)' -r
complete -c efd-contribuicoes -s j -l jobs -d 'Limita o número de workers paralelos (padrão: número de CPUs)' -r
complete -c efd-contribuicoes -l mem-factor -d 'Estimativa do pico de RAM: tamanho do arquivo × F' -r
complete -c efd-contribuicoes -s g -l generate -d 'Imprime o script de autocompletar do shell indicado' -r -f -a "bash\t''
elvish\t''
fish\t''
powershell\t''
zsh\t''"
complete -c efd-contribuicoes -s f -l find -d 'Lista os arquivos SPED EFD encontrados'
complete -c efd-contribuicoes -s e -l excluir-saidas -d 'Remove as operações de saída dos detalhes e das chaves'
complete -c efd-contribuicoes -s o -l operacoes-de-creditos -d 'Retém, entre entradas e saídas, somente as que geram crédito'
complete -c efd-contribuicoes -s t -l excluir-cst-49 -d 'Exclui o CST 49 do rateio da receita bruta'
complete -c efd-contribuicoes -s p -l csv -d 'Gera o arquivo CSV'
complete -c efd-contribuicoes -s n -l no-excel -d 'Não gera a planilha Excel'
complete -c efd-contribuicoes -s k -l keys -d 'Grava somente as chaves de acesso dos documentos fiscais (requer `-r`)'
complete -c efd-contribuicoes -s s -l stream -d 'Processa os arquivos com uso limitado de RAM'
complete -c efd-contribuicoes -l xlsx-mensal -d 'Gera um Excel completo por arquivo EFD em `novo/spill` (requer `-s`)'
complete -c efd-contribuicoes -l concat-csv -d 'Gera o CSV final único (requer `-s` e `-p`)'
complete -c efd-contribuicoes -s c -l clear-terminal -d 'Limpa a tela do terminal antes da análise'
complete -c efd-contribuicoes -s d -l debug -d 'Exibe mensagens de depuração'
complete -c efd-contribuicoes -s X -l exemplos -d 'Exibe exemplos típicos e completos de uso (dados fictícios)'
complete -c efd-contribuicoes -s h -l help -d 'Exibe a ajuda (`-h` resumida, `--help` detalhada)'
complete -c efd-contribuicoes -s V -l version -d 'Exibe a versão'
