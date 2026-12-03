#!/usr/bin/env bash
set -euo pipefail
mode="${1:-wide}"
locale=en
extra=()
case "$mode" in
  wide) flag=--smoke; output=studio-inferno-runtime.png; expected=wide; min_w=900; min_h=600 ;;
  portrait) flag=--smoke-portrait; output=studio-inferno-portrait.png; expected=compact; min_w=320; min_h=700 ;;
  landscape) flag=--smoke-landscape; output=studio-inferno-landscape.png; expected=compact; min_w=700; min_h=320 ;;
  tablet) flag=--smoke-tablet; output=studio-inferno-tablet.png; expected=tablet; min_w=900; min_h=560 ;;
  tablet-ru) flag=--smoke-tablet; output=studio-inferno-tablet-ru.png; expected=tablet; min_w=900; min_h=560; locale=ru; extra=(--ru) ;;
  portrait-ru) flag=--smoke-portrait; output=studio-inferno-portrait-ru.png; expected=compact; min_w=320; min_h=700; locale=ru; extra=(--ru) ;;
  profiler-ru) flag=--smoke-profiler; output=studio-inferno-profiler-ru.png; expected=wide; min_w=1200; min_h=700; locale=ru; extra=(--ru) ;;
  animation-ru) flag=--smoke-animation; output=studio-inferno-animation-ru.png; expected=wide; min_w=1200; min_h=700; locale=ru; extra=(--ru) ;;
  *) exit 2 ;;
esac
adapters/studio/target/release/oe-studio "$flag" "${extra[@]}" > studio-smoke.log 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; cat studio-smoke.log' EXIT
ids=$(timeout 25s xdotool search --sync --onlyvisible --name 'OE Orvetra Studio')
window_id=$(printf '%s\n' "$ids" | head -n1)
sleep 2
import -window "$window_id" "$output"
read -r width height colors < <(identify -format '%w %h %k\n' "$output")
test "$width" -ge "$min_w"
test "$height" -ge "$min_h"
test "$colors" -ge 64
case "$mode" in
  portrait|portrait-ru) test "$height" -gt "$width" ;;
  landscape) test "$width" -gt "$height" ;;
esac
wait "$pid"
grep -q "OE Studio smoke passed:.*layout=$expected locale=$locale" studio-smoke.log
if [[ "$mode" == profiler-ru ]]; then grep -q "OE Studio profiler smoke passed" studio-smoke.log; fi
if [[ "$mode" == animation-ru ]]; then grep -q "OE Studio animation smoke passed" studio-smoke.log; fi
echo "Captured real Studio $mode window: ${width}x${height}, ${colors} colors."
