#!/usr/bin/env bash
# upgrade-test.sh <old argos> <new argos>
# Leaves real state with a released binary, and goes on with the new one: files, a supervisor of the old version that
# is still running, squad waits across a crash, and the way back.
set -euo pipefail
OLD=$(realpath "$1") NEW=$(realpath "$2")
R=$(mktemp -d) # short, for the path of the socket
export HOME=$R/home ARGOS_CONFIG_DIR=$R/cfg ARGOS_STATE_DIR=$R/st SHELL=/bin/sh
unset ARGOS_LANG ARGOS_SESSAO ARGOS_PAPEL ARGOS_BIN
P=$R/proj
mkdir -p "$HOME" "$ARGOS_CONFIG_DIR/adapters" "$ARGOS_STATE_DIR" "$P"
pid() { cat "$ARGOS_STATE_DIR/argos-serve.pid" 2>/dev/null; }
trap 'kill "$(pid)" 2>/dev/null || true; rm -rf "$R"' EXIT
fail() { echo "FAILED: $*" >&2; tail -20 "$ARGOS_STATE_DIR/argos-serve.log" >&2 || true; exit 1; }
has() { # what, text, expected
  case "$2" in *"$3"*) echo "ok: $1" ;; *) fail "$1: no \"$3\" in: $2" ;; esac
}
wait_for() { # what, expected, command...
  local what=$1 expected=$2 out=
  shift 2
  for _ in $(seq 100); do
    out=$("$@" 2>&1 || true)
    case "$out" in *"$expected"*) echo "ok: $what"; return ;; esac
    sleep 0.1
  done
  fail "$what: no \"$expected\" in: $out"
}
code() { # what, expected exit code, command...
  local what=$1 expected=$2 got=0
  shift 2
  "$@" >/dev/null 2>&1 || got=$?
  [ "$got" = "$expected" ] || fail "$what: exit $got, not $expected"
  echo "ok: $what"
}

echo "== state left by $("$OLD" --version)"
cat > "$ARGOS_CONFIG_DIR/adapters/mine.toml" <<'T'
contrato = 1
[identidade]
id = "mine"
nome = "My agent"
[iniciar]
programa = "cat"
argumentos_modelo = ["-u"]
[mandar_prompt]
modo = "digitar"
enviar = "<enter>"
[iniciar.prompt_inicial]
modo = "colar"
T
mkdir -p "$R/pair/membros"
for m in author reviewer; do
  printf '# Brief\n\n## Objetivo\n{tarefa} in {dir}.\n\n## O que lê\nThe code.\n\n## O que entrega\n{entrega:author}\n\n## Pronto quando\nDone.\n\n## Limites\nNone.\n' > "$R/pair/membros/$m.md"
done
cat > "$R/pair/squad.toml" <<'T'
contrato = 1
id = "pair"
nome = "Pair"
especialidade = "Upgrade"
estado = "ativo"
revisao = 1
pronto_quando = "Both files exist"
[entrada]
tarefa = "The task"
dir = "Root"
[[membros]]
papel = "author"
adaptador = "mine"
modelo = "m1"
brief = "membros/author.md"
le = ["the code"]
entrega = { descricao = "Change", arquivo = "author.md" }
[[membros]]
papel = "reviewer"
adaptador = "mine"
modelo = "m1"
brief = "membros/reviewer.md"
le = ["{entrega:author}"]
entrega = { descricao = "Review", arquivo = "reviewer.md" }
depende_de = ["author"]
T
cd "$P"
"$OLD" squad salvar "$R/pair"
"$OLD" recrutar shell --nome before --dir "$P"
wait_for "the old version sees its agent" before "$OLD" listar

echo "== $("$NEW" --version) with the old supervisor still running"
has "list" "$("$NEW" list)" before
has "list --json" "$("$NEW" list --json)" '"nome": "before"'
case "$("$NEW" list --json)" in
  *'"state": "working"'* | *'"state": "idle"'*) echo "ok: codes" ;;
  *) fail "no code for the state" ;;
esac
"$NEW" prompt before 'echo from-the-$((40+2))'
wait_for "prompt and screen" from-the-42 "$NEW" screen before
"$NEW" recruit mine --name second --dir "$P"
wait_for "recruit" second "$NEW" list
"$NEW" stop
code "stop" 3 "$NEW" screen before

echo "== the new supervisor on the old files"
has "squads" "$("$NEW" squad list)" pair
has "adapters" "$("$NEW" adapters list)" "My agent"
"$NEW" squad summon pair --task "issue 7" --dir "$P"
wait_for "summon" "pair · author" "$NEW" list
"$NEW" stop

echo "== the names that scripts of 0.2.0 use"
"$NEW" recrutar shell --nome old-name --dir "$P"
wait_for "listar" old-name "$NEW" listar
"$NEW" adaptadores listar > /dev/null
"$NEW" parar

# The waits are kept on disk from 0.3.0 on.
if [ "$("$OLD" --version)" = "argos 0.2.0" ]; then
  echo "== squad waits across a crash: skipped, 0.2.0 does not keep them"
else
  echo "== a squad wait of the old version, across a crash"
  "$OLD" squad summon pair --task "issue 8" --dir "$P"
  wait_for "author" "pair · author" "$OLD" list
  before=$(ls -d "$P"/.argos/convocacoes/* | tail -1)
  D=$(sed -n 's/.*"\([^"]*author\.md\)".*/\1/p' "$ARGOS_STATE_DIR/convocacoes.json" | tail -1)
  kill -9 "$(pid)"
  echo done > "${D:-$before/author.md}"
  "$NEW" serve
  wait_for "the member that waited is recruited" "pair · reviewer" "$NEW" list
  "$NEW" stop
fi

echo "== back to the old version"
has "squads" "$("$OLD" squad listar)" pair
"$OLD" recrutar shell --nome again --dir "$P"
wait_for "recruit" again "$OLD" listar
"$OLD" parar
echo "Upgrade from $("$OLD" --version): all good."
