#!/usr/bin/env bash
# The npm install path end to end, as a NestJS developer meets it, with nothing taken
# from this checkout but the packed tarballs and a copy of a difftest app:
#
#   1. a local registry (scripts/npm/registry.mjs, verdaccio) gets the packages of
#      scripts/npm/pack.mjs's manifest; nothing goes to registry.npmjs.org;
#   2. a fresh copy of the app outside the repository installs its dependencies and
#      `npm i -D nest-ultrafast` from that registry;
#   3. `npx nest-ultrafast build` runs with no cargo, rustc or rustup on PATH and no
#      NEST_ULTRAFAST_* variable, so the installed CLI, engine and frontend are used;
#   4. dist/app and the same app on real NestJS (tsc + node) answer every request of
#      difftest/cases/<app>.json; status, content type and body must be the same.
#
#   scripts/release/e2e.sh [--manifest target/npm/manifest.json] [--app hello-world] [--registry-port 4875]
#
# The manifest must contain the package of this machine's platform. Needs node, npm,
# curl and network access to registry.npmjs.org (verdaccio proxies NestJS and friends).
set -euo pipefail

repo=$(cd "$(dirname "$0")/../.." && pwd)
manifest=$repo/target/npm/manifest.json
app=hello-world
registry_port=4875
while [ $# -gt 0 ]; do
  case $1 in
    --manifest) manifest=$2; shift 2 ;;
    --app) app=$2; shift 2 ;;
    --registry-port) registry_port=$2; shift 2 ;;
    *) echo "usage: $0 [--manifest <file>] [--app <difftest app>] [--registry-port <port>]" >&2; exit 2 ;;
  esac
done
manifest=$(cd "$(dirname "$manifest")" && pwd)/$(basename "$manifest")
cases=$repo/difftest/cases/$app.json

work=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/nest-ultrafast-e2e.XXXXXX")
pids=()
cleanup() {
  # ${pids[@]+...}: bash 3.2 (macOS) calls an empty array unbound under set -u.
  for pid in ${pids[@]+"${pids[@]}"}; do
    kill "$pid" 2> /dev/null || true
    wait "$pid" 2> /dev/null || true
  done
  node "$repo/scripts/npm/registry.mjs" stop --dir "$work/registry" || true
  rm -rf "$work"
}
trap cleanup EXIT

step() { echo; echo "== $*"; }
fail() { echo "e2e: $*" >&2; exit 1; }
free_port() {
  node -e "const s = require('node:net').createServer().listen(0, '127.0.0.1', () => { console.log(s.address().port); s.close(); });"
}
wait_for() {
  for _ in $(seq 1 60); do
    if curl -s -o /dev/null "http://127.0.0.1:$1/"; then return 0; fi
    sleep 0.5
  done
  return 1
}

platform=$(node --input-type=module -e "import { detectPlatform } from '$repo/npm/nest-ultrafast/lib/platform.mjs'; console.log(detectPlatform());")
version=$(node -p "JSON.parse(require('node:fs').readFileSync(process.argv[1], 'utf8')).version" "$manifest")
echo "e2e: nest-ultrafast $version on $platform, app $app, work dir $work"

step "local registry"
node "$repo/scripts/npm/registry.mjs" start --dir "$work/registry" --port "$registry_port"
node "$repo/scripts/npm/registry.mjs" publish --dir "$work/registry" --manifest "$manifest"

step "a fresh copy of difftest/apps/$app installs nest-ultrafast"
mkdir "$work/app"
(cd "$repo/difftest/apps/$app" && tar -cf - --exclude node_modules --exclude dist --exclude .nest-ultrafast --exclude '*.tsbuildinfo' .) | (cd "$work/app" && tar -xf -)
echo "registry=http://127.0.0.1:$registry_port/" > "$work/app/.npmrc"
cd "$work/app"
npm install --no-audit --no-fund
npm install --save-dev --no-audit --no-fund nest-ultrafast
installed=$(ls node_modules/@nest-ultrafast 2> /dev/null || true)
[ "$installed" = "$platform" ] || fail "npm installed @nest-ultrafast/{$(echo "$installed" | paste -sd, -)}, expected only @nest-ultrafast/$platform"
node -e "const p = require('./package.json'); if (!p.devDependencies['nest-ultrafast']) process.exit(1);" || fail "nest-ultrafast is not a devDependency"

step "npx nest-ultrafast build with no Rust toolchain"
clean_path=
IFS=: read -ra dirs <<< "$PATH"
for dir in "${dirs[@]}"; do
  if [ -z "$dir" ]; then continue; fi
  if [ -e "$dir/cargo" ] || [ -e "$dir/rustc" ] || [ -e "$dir/rustup" ]; then
    echo "e2e: leaving $dir off PATH (it has a Rust toolchain)"
    continue
  fi
  clean_path=${clean_path:+$clean_path:}$dir
done
(
  export PATH=$clean_path
  for name in $(env | sed -n 's/^\(NEST_ULTRAFAST_[A-Z_]*\)=.*/\1/p'); do unset "$name"; done
  for tool in cargo rustc rustup; do
    if command -v "$tool" > /dev/null; then fail "$tool is still on PATH: $(command -v "$tool")"; fi
  done
  command -v node > /dev/null || fail "node is not on PATH without the Rust toolchain directories"
  [ "$(npx nest-ultrafast --version)" = "nest-ultrafast $version" ] || fail "npx nest-ultrafast --version is not $version"
  npx nest-ultrafast build 2>&1 | tee "$work/build.log"
)
grep -q "@nest-ultrafast/$platform" "$work/build.log" || fail "the build did not name the installed @nest-ultrafast/$platform engine"
[ -x dist/app ] || fail "no dist/app"
file dist/app
ls -l dist/app
if [ "$(uname -s)" = Darwin ]; then codesign -v dist/app && echo "codesign -v dist/app: ok"; fi

step "dist/app against real NestJS"
npx tsc -p tsconfig.build.json
app_port=$(free_port)
nest_port=$(free_port)
PORT=$app_port ./dist/app > "$work/app.log" 2>&1 &
pids+=($!)
PORT=$nest_port node dist/main.js > "$work/nest.log" 2>&1 &
pids+=($!)
wait_for "$app_port" || { cat "$work/app.log"; fail "dist/app does not answer on port $app_port"; }
wait_for "$nest_port" || { cat "$work/nest.log"; fail "real NestJS does not answer on port $nest_port"; }
curl -sS -i "http://127.0.0.1:$app_port/"
echo
node "$repo/scripts/release/compare.mjs" --cases "$cases" --app "http://127.0.0.1:$app_port" --nest "http://127.0.0.1:$nest_port"
echo "e2e: ok (nest-ultrafast $version, $platform, $app)"
