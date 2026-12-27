#!/usr/bin/env bash
# Prints the CHANGELOG.md section of the version asked for. Fails if there is none, or if it has no items.
set -euo pipefail
versao="${1:?usage: notas-da-release.sh <version>}"
arquivo="$(dirname "$0")/../CHANGELOG.md"
notas="$(awk -v t="## [$versao]" '
  index($0, t) == 1 { dentro = 1; next }
  dentro && (/^## \[/ || /^\[(Unreleased|[0-9]+\.[^]]*)\]: /) { exit }
  dentro { print }
' "$arquivo")"
if ! grep -q '^- ' <<< "$notas"; then
  echo "CHANGELOG.md has no [$versao] section with items" >&2
  exit 1
fi
printf '%s\n' "$notas"
