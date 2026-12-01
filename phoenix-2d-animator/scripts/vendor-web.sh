#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
dest="$PWD/app/src/main/assets/vendor"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
npm pack --ignore-scripts --pack-destination "$tmp" three@0.180.0 jszip@3.10.1
mkdir -p "$tmp/three" "$tmp/jszip" "$dest/three"
tar -xzf "$tmp/three-0.180.0.tgz" -C "$tmp/three"
tar -xzf "$tmp/jszip-3.10.1.tgz" -C "$tmp/jszip"
cp -R "$tmp/three/package/build" "$dest/three/"
mkdir -p "$dest/three/examples"
cp -R "$tmp/three/package/examples/jsm" "$dest/three/examples/"
cp "$tmp/three/package/LICENSE" "$dest/three/LICENSE"
cp "$tmp/jszip/package/dist/jszip.min.js" "$dest/jszip.min.js"
cp "$tmp/jszip/package/LICENSE.markdown" "$dest/JSZIP-LICENSE.markdown"
test -f "$dest/three/examples/jsm/libs/draco/gltf/draco_decoder.wasm"
test -f "$dest/three/examples/jsm/libs/basis/basis_transcoder.wasm"
test -f "$dest/three/examples/jsm/libs/meshopt_decoder.module.js"
