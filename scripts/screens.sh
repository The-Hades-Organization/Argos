#!/usr/bin/env bash
# Captures of the demo in both languages, for review: screens.sh <argos-app>. Needs xvfb, openbox, xdotool,
# imagemagick and a Vulkan driver (lavapipe works). Runs on a display of its own.
set -uo pipefail
app=${1:?usage: screens.sh <argos-app>}
failed=0
mkdir -p shots
HOME=$(mktemp -d) XDG_RUNTIME_DIR=$(mktemp -d)
export HOME XDG_RUNTIME_DIR DISPLAY=:9 ARGOS_MOVIMENTO=0 ZED_ALLOW_EMULATED_GPU=1
unset WAYLAND_DISPLAY
trap 'kill $(jobs -p) 2>/dev/null' EXIT
Xvfb :9 -screen 0 1600x1000x24 >/dev/null 2>&1 &
xvfb=$!
sleep 2
kill -0 $xvfb 2>/dev/null || { echo "Xvfb did not start: is display :9 in use?" >&2; exit 1; }
openbox >/dev/null 2>&1 &
sleep 1
shot() { # name lang size screen args...
  local name=$1 lang=$2 size=$3 screen=$4
  shift 4
  ARGOS_CONFIG_DIR=$(mktemp -d) ARGOS_STATE_DIR=$(mktemp -d)
  export ARGOS_CONFIG_DIR ARGOS_STATE_DIR
  local vars=(ARGOS_LANG="$lang" ARGOS_DEMO_TAMANHO="$size")
  [ -n "$screen" ] && vars+=(ARGOS_DEMO_TELAS="$screen")
  env "${vars[@]}" timeout 40 "$app" --theme dark "$@" --size "$size" >"shots/$name-$lang.log" 2>&1 &
  local p=$! file="shots/$name-$lang.png" id colors=0
  # The first frame can take long: wait for a drawn window, and refuse an image without content.
  for _ in $(seq 10); do
    sleep 2
    id=$(xdotool search --name Argos | tail -1)
    [ -n "$id" ] && import -window "$id" "$file" 2>/dev/null || continue
    colors=$(identify -format %k "$file" 2>/dev/null)
    colors=${colors:-0}
    [ "$colors" -gt 64 ] && break
  done
  # One more, with what arrives after the first frame.
  if [ "$colors" -gt 64 ]; then
    sleep 2
    import -window "$id" "$file"
    colors=$(identify -format %k "$file" 2>/dev/null)
    colors=${colors:-0}
  fi
  if [ "$colors" -le 64 ]; then
    echo "$file: no content ($colors colors)" >&2
    rm -f "$file"
    failed=1
  fi
  kill $p 2>/dev/null
  wait $p 2>/dev/null
  [ -s "shots/$name-$lang.log" ] || rm -f "shots/$name-$lang.log"
}
for l in en pt-BR; do
  for d in padrao ninguem-esperando muitos pedido-ao-time primeira-vez supervisor-nao-responde supervisor-morreu canvas-ilegivel sem-work-root adaptador-quebrado teste-de-adaptador; do
    shot "canvas-$d" $l 1440x900 "" --demo $d
  done
  shot settings $l 1440x900 fonte-settings --demo padrao
  for t in recrutar recrutar-primeira foco foco-troca foco-trocando foco-encerrado adaptadores adaptadores-teste adaptadores-erro squads squads-proposta squads-solto squads-convocado historico historico-vazio; do
    shot "$t" $l 1440x900 $t --demo padrao
  done
  for t in foco foco-encerrado adaptadores squads-proposta historico recrutar fonte-settings; do
    shot "narrow-$t" $l 1024x768 $t --demo padrao
  done
  shot narrow-canvas $l 1024x768 "" --demo padrao
done
ls -la shots
exit $failed
