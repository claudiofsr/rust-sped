#compdef efd_contribuicoes

autoload -U is-at-least

_efd_contribuicoes() {
    typeset -A opt_args
    typeset -a _arguments_options
    local ret=1

    if is-at-least 5.2; then
        _arguments_options=(-s -S -C)
    else
        _arguments_options=(-s -C)
    fi

    local context curcontext="$curcontext" state line
    _arguments "${_arguments_options[@]}" : \
'-y+[Máximo de linhas (chaves) por arquivo de saída do modo \`--keys\`]:N:_default' \
'--keys-lines=[Máximo de linhas (chaves) por arquivo de saída do modo \`--keys\`]:N:_default' \
'-g+[Gera o arquivo de auto-complete para o shell especificado (bash, zsh, fish, etc)]:GENERATOR:(bash elvish fish powershell zsh)' \
'--generate=[Gera o arquivo de auto-complete para o shell especificado (bash, zsh, fish, etc)]:GENERATOR:(bash elvish fish powershell zsh)' \
'-m+[Seleciona o modo de consumo de memória para a geração da planilha Excel.]:MEMORY_MODE:((constant-memory\:"Constant memory profile that writes row data progressively to disk. Best for processing very large files under tight system memory constraints"
low-memory\:"Low memory profile focused on compact structures utilizing shared strings"
in-memory\:"Fully buffered in-memory structure processed in parallel via Rayon. Offers the highest throughput at the cost of transient memory usage"))' \
'--memory-mode=[Seleciona o modo de consumo de memória para a geração da planilha Excel.]:MEMORY_MODE:((constant-memory\:"Constant memory profile that writes row data progressively to disk. Best for processing very large files under tight system memory constraints"
low-memory\:"Low memory profile focused on compact structures utilizing shared strings"
in-memory\:"Fully buffered in-memory structure processed in parallel via Rayon. Offers the highest throughput at the cost of transient memory usage"))' \
'*-r+[Selecione arquivos SPED EFD para analisar especificando o intervalo]:RANGE:_default' \
'*--range=[Selecione arquivos SPED EFD para analisar especificando o intervalo]:RANGE:_default' \
'--mem-factor=[Fator de expansão estimado\: RAM de pico = tamanho do arquivo x fator (modo --stream)]:MEM_FACTOR:_default' \
'-j+[Máximo de arquivos analisados simultaneamente (padrão\: nº de CPUs)]:JOBS:_default' \
'--jobs=[Máximo de arquivos analisados simultaneamente (padrão\: nº de CPUs)]:JOBS:_default' \
'-c[Limpa a tela do terminal antes de apresentar a análise]' \
'--clear_terminal[Limpa a tela do terminal antes de apresentar a análise]' \
'-d[Ativar mensagens de debug (ex\: detalhes de correlações do Bloco M)]' \
'--debug[Ativar mensagens de debug (ex\: detalhes de correlações do Bloco M)]' \
'-e[Exclui itens de operações de SAÍDA dos arquivos finais (Excel/CSV).]' \
'--excluir-saidas[Exclui itens de operações de SAÍDA dos arquivos finais (Excel/CSV).]' \
'-t[Excluir CST 49 do Rateio da Receita Bruta.]' \
'--excluir-cst-49[Excluir CST 49 do Rateio da Receita Bruta.]' \
'-f[Listar arquivos SPED EFD encontrados no diretório atual.]' \
'--find[Listar arquivos SPED EFD encontrados no diretório atual.]' \
'(-f --find -d --debug)-k[Grava apenas as chaves dos documentos fiscais (NFe, CTe, ...), em arquivos por tipo.]' \
'(-f --find -d --debug)--keys[Grava apenas as chaves dos documentos fiscais (NFe, CTe, ...), em arquivos por tipo.]' \
'-o[Retém apenas itens que geram crédito (50 <= CST <= 66).]' \
'--operacoes-de-creditos[Retém apenas itens que geram crédito (50 <= CST <= 66).]' \
'-p[Gerar arquivo CSV.]' \
'--csv[Gerar arquivo CSV.]' \
'-n[Desativar a criação da planilha Excel (habilitada por padrão).]' \
'--no-excel[Desativar a criação da planilha Excel (habilitada por padrão).]' \
'-s[Modo streaming\: processa arquivos com uso limitado de RAM]' \
'--stream[Modo streaming\: processa arquivos com uso limitado de RAM]' \
'--xlsx-mensal[Gera um arquivo Excel mensal (com as 3 abas) por arquivo EFD em \`novo/spill\` (modo --stream)]' \
'--concat-csv[Gera o CSV final único, idêntico ao do modo global (modo --stream; requer -p)]' \
'-h[Print help (see more with '\''--help'\'')]' \
'--help[Print help (see more with '\''--help'\'')]' \
'-V[Print version]' \
'--version[Print version]' \
&& ret=0
}

(( $+functions[_efd_contribuicoes_commands] )) ||
_efd_contribuicoes_commands() {
    local commands; commands=()
    _describe -t commands 'efd_contribuicoes commands' commands "$@"
}

if [ "$funcstack[1]" = "_efd_contribuicoes" ]; then
    _efd_contribuicoes "$@"
else
    compdef _efd_contribuicoes efd_contribuicoes
fi
