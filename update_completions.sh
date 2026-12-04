#!/usr/bin/env bash
# Gera os scripts de autocompletar a partir do código-fonte e, opcionalmente, instala-os.
set -euo pipefail
cd "$(dirname "$0")"

readonly APP=efd-contribuicoes
readonly OUT=completions
readonly -A FILES=(
    [bash]="$APP.bash"
    [elvish]="$APP.elv"
    [fish]="$APP.fish"
    [powershell]="_$APP.ps1"
    [zsh]="_$APP"
)

usage() {
    cat <<EOF
Uso: ./update_completions.sh [--install]

  (sem opções)  gera os scripts em $OUT/
  --install     gera e instala para os shells disponíveis (zsh, bash, fish)
  -h, --help    exibe esta ajuda
EOF
}

generate() {
    cargo build --quiet # falha antes de alterar qualquer arquivo
    mkdir -p "$OUT"

    local shell file content
    for shell in "${!FILES[@]}"; do
        file="$OUT/${FILES[$shell]}"
        # Só grava depois que a geração termina com sucesso.
        content=$(cargo run --quiet -- --generate="$shell")
        [[ -n $content ]] || { echo "Erro: saída vazia para $shell" >&2; exit 1; }
        printf '%s\n' "$content" >"$file"
        echo "Gerado: $file"
    done
}

# Instala com permissão de leitura para todos; usa sudo somente se necessário.
install_file() {
    local src=$1 dst=$2 dir
    dir=$(dirname "$dst")
    while [[ ! -e $dir ]]; do dir=$(dirname "$dir"); done

    if [[ -w $dir ]]; then
        install -Dm644 "$src" "$dst"
    else
        sudo install -Dm644 "$src" "$dst"
    fi
    echo "Instalado: $dst"
}

install_completions() {
    if command -v zsh >/dev/null; then
        install_file "$OUT/${FILES[zsh]}" "/usr/local/share/zsh/site-functions/${FILES[zsh]}"
        # O compinit pode não notar a mudança: remove o cache para ser recriado.
        rm -f -- "${ZDOTDIR:-${HOME:?}}"/.zcompdump* "${XDG_CACHE_HOME:-${HOME:?}/.cache}"/zcompdump*
        echo "Cache do zsh removido. Execute: exec zsh"
    fi
    if command -v bash >/dev/null; then
        install_file "$OUT/${FILES[bash]}" \
            "${XDG_DATA_HOME:-$HOME/.local/share}/bash-completion/completions/$APP"
    fi
    if command -v fish >/dev/null; then
        install_file "$OUT/${FILES[fish]}" \
            "${XDG_CONFIG_HOME:-$HOME/.config}/fish/completions/${FILES[fish]}"
    fi
}

case "$#:${1-}" in
    0:) generate ;;
    1:--install)
        generate
        install_completions
        ;;
    1:-h | 1:--help) usage ;;
    *)
        usage >&2
        exit 2
        ;;
esac
