#!/usr/bin/env bash
# Regenera os scripts de autocompletar a partir do código-fonte atual.
set -euo pipefail
cd "$(dirname "$0")"

mkdir -p completions
cargo build --quiet # falha antes de sobrescrever qualquer arquivo

for shell in bash elvish fish powershell zsh; do
    cargo run --quiet -- --generate="$shell" >"completions/completion_derive.$shell"
done
