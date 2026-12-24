#!/usr/bin/env bash
# Escreve a seção do CHANGELOG.md da versão pedida. Falha se ela não existe ou está vazia.
set -euo pipefail
versao="${1:?uso: notas-da-release.sh <versão>}"
arquivo="$(dirname "$0")/../CHANGELOG.md"
notas="$(awk -v t="## [$versao]" '
  index($0, t) == 1 { dentro = 1; next }
  dentro && (/^## \[/ || /^\[[^]]+\]: /) { exit }
  dentro { print }
' "$arquivo")"
if [ -z "${notas//[[:space:]]/}" ]; then
  echo "CHANGELOG.md não tem a seção [$versao]" >&2
  exit 1
fi
printf '%s\n' "$notas"
