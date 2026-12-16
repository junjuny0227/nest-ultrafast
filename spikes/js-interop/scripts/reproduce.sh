#!/usr/bin/env bash
# Reproduces the JS-interop spike end to end (macOS arm64: the official Node download and
# codesign are for that platform). About 20 minutes on an Apple M5, most of it measure.mjs.
#
#   spikes/js-interop/scripts/reproduce.sh [--quick]
#
# Not part of the nest-ultrafast workspace, its gates or CI. Writes only under
# spikes/js-interop (target/, js/dist, js/node_modules, nest-app/{dist,sea,node_modules},
# results/). Needs cargo, node >= 26 on PATH (or NODE=...), npm, oha 1.17.0
# (cargo install oha --version 1.17.0 --locked); scan.mjs needs the real-app cache that
# node corpus/real/run.mjs fills (outside the repository, see CACHE below) and is skipped
# without it.
set -euo pipefail
cd "$(dirname "$0")/.."
NODE=${NODE:-node}
NODE_VERSION=v26.13.0
NODE_DIR=target/node/node-$NODE_VERSION-darwin-arm64

echo "== npm packages and the bundle the engines load"
(cd js && npm ci --no-audit --no-fund)
"$NODE" js/build.mjs

echo "== the host, once per engine (and the engine-less control)"
mkdir -p target/bin
for engine in none quickjs boa v8; do
  cargo build --release --locked --features "$engine"
  cp target/release/js-interop-spike "target/bin/spike-$engine"
done

echo "== the Node baselines: the same app on Node, and as a single executable application"
if [ ! -x "$NODE_DIR/bin/node" ]; then
  # Homebrew's node is built without SEA support: the official binary is needed.
  mkdir -p target/node
  (cd target/node &&
    curl -sSfLO "https://nodejs.org/dist/$NODE_VERSION/node-$NODE_VERSION-darwin-arm64.tar.xz" &&
    curl -sSfL "https://nodejs.org/dist/$NODE_VERSION/SHASUMS256.txt" | grep " node-$NODE_VERSION-darwin-arm64.tar.xz\$" | shasum -a 256 -c - &&
    tar xf "node-$NODE_VERSION-darwin-arm64.tar.xz")
fi
(cd nest-app &&
  npm ci --no-audit --no-fund &&
  npx tsc -p tsconfig.json &&
  npm run bundle &&
  "../$NODE_DIR/bin/node" --build-sea sea-config.json &&
  codesign --force --sign - sea/app)

echo "== measure (sizes, differential check, per-call, start, memory, load)"
"$NODE" scripts/measure.mjs "$@"

echo "== static scan of the top 40 corpus packages"
# corpus/real/run.mjs defaultCacheDir()
CACHE=${NEST_ULTRAFAST_REAL_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/nest-ultrafast/corpus-real}
if [ -d "$CACHE" ]; then
  "$NODE" scripts/scan.mjs
else
  echo "skipped: $CACHE is missing (node corpus/real/run.mjs fills it)"
fi

"$NODE" scripts/tables.mjs "$@"
