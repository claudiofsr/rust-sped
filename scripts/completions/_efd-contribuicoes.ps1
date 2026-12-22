
using namespace System.Management.Automation
using namespace System.Management.Automation.Language

Register-ArgumentCompleter -Native -CommandName 'efd-contribuicoes' -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)

    $commandElements = $commandAst.CommandElements
    $command = @(
        'efd-contribuicoes'
        for ($i = 1; $i -lt $commandElements.Count; $i++) {
            $element = $commandElements[$i]
            if ($element -isnot [StringConstantExpressionAst] -or
                $element.StringConstantType -ne [StringConstantType]::BareWord -or
                $element.Value.StartsWith('-') -or
                $element.Value -eq $wordToComplete) {
                break
        }
        $element.Value
    }) -join ';'

    $completions = @(switch ($command) {
        'efd-contribuicoes' {
            [CompletionResult]::new('-r', '-r', [CompletionResultType]::ParameterName, 'Analisa o arquivo N ou o intervalo entre dois números')
            [CompletionResult]::new('--range', '--range', [CompletionResultType]::ParameterName, 'Analisa o arquivo N ou o intervalo entre dois números')
            [CompletionResult]::new('-m', '-m', [CompletionResultType]::ParameterName, 'Modo de memória usado na geração do Excel')
            [CompletionResult]::new('--memory-mode', '--memory-mode', [CompletionResultType]::ParameterName, 'Modo de memória usado na geração do Excel')
            [CompletionResult]::new('-y', '-y', [CompletionResultType]::ParameterName, 'Separa as chaves por tipo, com até N linhas por arquivo (requer `-k`)')
            [CompletionResult]::new('--keys-lines', '--keys-lines', [CompletionResultType]::ParameterName, 'Separa as chaves por tipo, com até N linhas por arquivo (requer `-k`)')
            [CompletionResult]::new('-j', '-j', [CompletionResultType]::ParameterName, 'Limita o número de workers paralelos (padrão: número de CPUs)')
            [CompletionResult]::new('--jobs', '--jobs', [CompletionResultType]::ParameterName, 'Limita o número de workers paralelos (padrão: número de CPUs)')
            [CompletionResult]::new('--mem-factor', '--mem-factor', [CompletionResultType]::ParameterName, 'Estimativa do pico de RAM: tamanho do arquivo × F')
            [CompletionResult]::new('-g', '-g', [CompletionResultType]::ParameterName, 'Imprime o script de autocompletar do shell indicado')
            [CompletionResult]::new('--generate', '--generate', [CompletionResultType]::ParameterName, 'Imprime o script de autocompletar do shell indicado')
            [CompletionResult]::new('-f', '-f', [CompletionResultType]::ParameterName, 'Lista os arquivos SPED EFD encontrados')
            [CompletionResult]::new('--find', '--find', [CompletionResultType]::ParameterName, 'Lista os arquivos SPED EFD encontrados')
            [CompletionResult]::new('-e', '-e', [CompletionResultType]::ParameterName, 'Remove as operações de saída dos detalhes e das chaves')
            [CompletionResult]::new('--excluir-saidas', '--excluir-saidas', [CompletionResultType]::ParameterName, 'Remove as operações de saída dos detalhes e das chaves')
            [CompletionResult]::new('-o', '-o', [CompletionResultType]::ParameterName, 'Retém, entre entradas e saídas, somente as que geram crédito')
            [CompletionResult]::new('--operacoes-de-creditos', '--operacoes-de-creditos', [CompletionResultType]::ParameterName, 'Retém, entre entradas e saídas, somente as que geram crédito')
            [CompletionResult]::new('-t', '-t', [CompletionResultType]::ParameterName, 'Exclui o CST 49 do rateio da receita bruta')
            [CompletionResult]::new('--excluir-cst-49', '--excluir-cst-49', [CompletionResultType]::ParameterName, 'Exclui o CST 49 do rateio da receita bruta')
            [CompletionResult]::new('-p', '-p', [CompletionResultType]::ParameterName, 'Gera o arquivo CSV')
            [CompletionResult]::new('--csv', '--csv', [CompletionResultType]::ParameterName, 'Gera o arquivo CSV')
            [CompletionResult]::new('-n', '-n', [CompletionResultType]::ParameterName, 'Não gera a planilha Excel')
            [CompletionResult]::new('--no-excel', '--no-excel', [CompletionResultType]::ParameterName, 'Não gera a planilha Excel')
            [CompletionResult]::new('-k', '-k', [CompletionResultType]::ParameterName, 'Grava somente as chaves de acesso dos documentos fiscais (requer `-r`)')
            [CompletionResult]::new('--keys', '--keys', [CompletionResultType]::ParameterName, 'Grava somente as chaves de acesso dos documentos fiscais (requer `-r`)')
            [CompletionResult]::new('-s', '-s', [CompletionResultType]::ParameterName, 'Processa os arquivos com uso limitado de RAM')
            [CompletionResult]::new('--stream', '--stream', [CompletionResultType]::ParameterName, 'Processa os arquivos com uso limitado de RAM')
            [CompletionResult]::new('--xlsx-mensal', '--xlsx-mensal', [CompletionResultType]::ParameterName, 'Gera um Excel completo por arquivo EFD em `novo/spill` (requer `-s`)')
            [CompletionResult]::new('--concat-csv', '--concat-csv', [CompletionResultType]::ParameterName, 'Gera o CSV final único (requer `-s` e `-p`)')
            [CompletionResult]::new('-c', '-c', [CompletionResultType]::ParameterName, 'Limpa a tela do terminal antes da análise')
            [CompletionResult]::new('--clear-terminal', '--clear-terminal', [CompletionResultType]::ParameterName, 'Limpa a tela do terminal antes da análise')
            [CompletionResult]::new('-d', '-d', [CompletionResultType]::ParameterName, 'Exibe mensagens de depuração')
            [CompletionResult]::new('--debug', '--debug', [CompletionResultType]::ParameterName, 'Exibe mensagens de depuração')
            [CompletionResult]::new('-X', '-X ', [CompletionResultType]::ParameterName, 'Exibe exemplos típicos e completos de uso (dados fictícios)')
            [CompletionResult]::new('--exemplos', '--exemplos', [CompletionResultType]::ParameterName, 'Exibe exemplos típicos e completos de uso (dados fictícios)')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Exibe a ajuda (`-h` resumida, `--help` detalhada)')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Exibe a ajuda (`-h` resumida, `--help` detalhada)')
            [CompletionResult]::new('-V', '-V ', [CompletionResultType]::ParameterName, 'Exibe a versão')
            [CompletionResult]::new('--version', '--version', [CompletionResultType]::ParameterName, 'Exibe a versão')
            break
        }
    })

    $completions.Where{ $_.CompletionText -like "$wordToComplete*" } |
        Sort-Object -Property ListItemText
}
