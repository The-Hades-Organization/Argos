#!/usr/bin/env bash
# Escreve a seção do CHANGELOG.md da versão pedida. Falha se ela não existe ou não tem nenhum item.
set -euo pipefail
versao="${1:?uso: notas-da-release.sh <versão>}"
arquivo="$(dirname "$0")/../CHANGELOG.md"
notas="$(awk -v t="## [$versao]" '
  index($0, t) == 1 { dentro = 1; next }
  dentro && (/^## \[/ || /^\[(Unreleased|[0-9]+\.[^]]*)\]: /) { exit }
  dentro { print }
' "$arquivo")"
if ! grep -q '^- ' <<< "$notas"; then
  echo "CHANGELOG.md não tem a seção [$versao] com itens" >&2
  exit 1
fi
printf '%s\n' "$notas"
