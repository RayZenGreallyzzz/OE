#!/usr/bin/env bash
set -euo pipefail
adapters/studio/target/release/oe-studio --smoke > studio-smoke.log 2>&1 &
pid=$!
trap 'kill "$pid" 2>/dev/null || true; cat studio-smoke.log' EXIT
ids=$(timeout 25s xdotool search --sync --onlyvisible --name 'OE Orvetra Studio')
window_id=$(printf '%s\n' "$ids" | head -n1)
sleep 2
import -window "$window_id" studio-inferno-runtime.png
read -r width height colors < <(identify -format '%w %h %k\n' studio-inferno-runtime.png)
test "$width" -ge 900
test "$height" -ge 600
test "$colors" -ge 64
wait "$pid"
grep -q 'OE Studio smoke passed:' studio-smoke.log
echo "Captured real Studio window: ${width}x${height}, ${colors} colors."
