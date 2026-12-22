
use builtin;
use str;

set edit:completion:arg-completer[efd-contribuicoes] = {|@words|
    fn spaces {|n|
        builtin:repeat $n ' ' | str:join ''
    }
    fn cand {|text desc|
        edit:complex-candidate $text &display=$text' '(spaces (- 14 (wcswidth $text)))$desc
    }
    var command = 'efd-contribuicoes'
    for word $words[1..-1] {
        if (str:has-prefix $word '-') {
            break
        }
        set command = $command';'$word
    }
    var completions = [
        &'efd-contribuicoes'= {
            cand -r 'Analisa o arquivo N ou o intervalo entre dois números'
            cand --range 'Analisa o arquivo N ou o intervalo entre dois números'
            cand -m 'Modo de memória usado na geração do Excel'
            cand --memory-mode 'Modo de memória usado na geração do Excel'
            cand -y 'Separa as chaves por tipo, com até N linhas por arquivo (requer `-k`)'
            cand --keys-lines 'Separa as chaves por tipo, com até N linhas por arquivo (requer `-k`)'
            cand -j 'Limita o número de workers paralelos (padrão: número de CPUs)'
            cand --jobs 'Limita o número de workers paralelos (padrão: número de CPUs)'
            cand --mem-factor 'Estimativa do pico de RAM: tamanho do arquivo × F'
            cand -g 'Imprime o script de autocompletar do shell indicado'
            cand --generate 'Imprime o script de autocompletar do shell indicado'
            cand -f 'Lista os arquivos SPED EFD encontrados'
            cand --find 'Lista os arquivos SPED EFD encontrados'
            cand -e 'Remove as operações de saída dos detalhes e das chaves'
            cand --excluir-saidas 'Remove as operações de saída dos detalhes e das chaves'
            cand -o 'Retém, entre entradas e saídas, somente as que geram crédito'
            cand --operacoes-de-creditos 'Retém, entre entradas e saídas, somente as que geram crédito'
            cand -t 'Exclui o CST 49 do rateio da receita bruta'
            cand --excluir-cst-49 'Exclui o CST 49 do rateio da receita bruta'
            cand -p 'Gera o arquivo CSV'
            cand --csv 'Gera o arquivo CSV'
            cand -n 'Não gera a planilha Excel'
            cand --no-excel 'Não gera a planilha Excel'
            cand -k 'Grava somente as chaves de acesso dos documentos fiscais (requer `-r`)'
            cand --keys 'Grava somente as chaves de acesso dos documentos fiscais (requer `-r`)'
            cand -s 'Processa os arquivos com uso limitado de RAM'
            cand --stream 'Processa os arquivos com uso limitado de RAM'
            cand --xlsx-mensal 'Gera um Excel completo por arquivo EFD em `novo/spill` (requer `-s`)'
            cand --concat-csv 'Gera o CSV final único (requer `-s` e `-p`)'
            cand -c 'Limpa a tela do terminal antes da análise'
            cand --clear-terminal 'Limpa a tela do terminal antes da análise'
            cand -d 'Exibe mensagens de depuração'
            cand --debug 'Exibe mensagens de depuração'
            cand -X 'Exibe exemplos típicos e completos de uso (dados fictícios)'
            cand --exemplos 'Exibe exemplos típicos e completos de uso (dados fictícios)'
            cand -h 'Exibe a ajuda (`-h` resumida, `--help` detalhada)'
            cand --help 'Exibe a ajuda (`-h` resumida, `--help` detalhada)'
            cand -V 'Exibe a versão'
            cand --version 'Exibe a versão'
        }
    ]
    $completions[$command]
}
