#!/usr/bin/env bash
# examples/docker/Dockerfile end to end: builds the image from a fresh copy of
# difftest/apps/hello-world with this release's packed tarballs (the main package and
# linux-<cpu>-musl for the Docker host's cpu, from scripts/npm/pack.mjs), runs it, and
# requires real NestJS's answers to GET / and GET /nope (e2e.sh compares every difftest
# case with a running NestJS), a non-root user and no shell in the image.
#
#   scripts/release/docker-e2e.sh [--packages target/npm]
#
# Nothing comes from a registry but NestJS and friends (registry.npmjs.org) and the base
# images. Removes its container and image when done.
set -euo pipefail

repo=$(cd "$(dirname "$0")/../.." && pwd)
packages=$repo/target/npm
while [ $# -gt 0 ]; do
  case $1 in
    --packages) packages=$2; shift 2 ;;
    *) echo "usage: $0 [--packages <dir with manifest.json>]" >&2; exit 2 ;;
  esac
done
packages=$(cd "$packages" && pwd)

fail() { echo "docker-e2e: $*" >&2; exit 1; }

case $(docker info --format '{{.Architecture}}') in
  x86_64 | amd64) cpu=x64 ;;
  aarch64 | arm64) cpu=arm64 ;;
  *) fail "no nest-ultrafast platform for the Docker host's cpu $(docker info --format '{{.Architecture}}')" ;;
esac
platform=linux-$cpu-musl
version=$(node -p "JSON.parse(require('node:fs').readFileSync(process.argv[1], 'utf8')).version" "$packages/manifest.json")
main_tgz=$packages/nest-ultrafast-$version.tgz
platform_tgz=$packages/nest-ultrafast-$platform-$version.tgz
for tgz in "$main_tgz" "$platform_tgz"; do
  [ -f "$tgz" ] || fail "missing $tgz (pack $platform: node scripts/npm/pack.mjs --platforms $platform)"
done

work=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/nest-ultrafast-docker-e2e.XXXXXX")
image=nest-ultrafast-example-e2e:$$
container=nest-ultrafast-example-e2e-$$
cleanup() {
  docker rm -f "$container" > /dev/null 2>&1 || true
  docker image rm "$image" > /dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

echo "== the app: a fresh copy of difftest/apps/hello-world with a lockfile, and the tarballs"
mkdir "$work/app"
(cd "$repo/difftest/apps/hello-world" && tar -cf - --exclude node_modules --exclude dist --exclude .nest-ultrafast --exclude '*.tsbuildinfo' .) | (cd "$work/app" && tar -xf -)
(cd "$work/app" && npm install --package-lock-only --no-audit --no-fund)
mkdir "$work/app/nest-ultrafast-packages"
cp "$main_tgz" "$platform_tgz" "$work/app/nest-ultrafast-packages/"
ls -l "$work/app/nest-ultrafast-packages"

echo "== docker build -f examples/docker/Dockerfile"
docker build --progress plain -f "$repo/examples/docker/Dockerfile" -t "$image" "$work/app"
docker image ls "$image" --format 'image {{.Repository}}:{{.Tag}}: {{.Size}}'
user=$(docker image inspect "$image" --format '{{.Config.User}}')
[ "$user" = nonroot:nonroot ] || fail "the image runs as '$user', not nonroot:nonroot"
if docker run --rm --entrypoint /bin/sh "$image" -c true > /dev/null 2>&1; then fail "the image has a shell"; fi
echo "user $user, no /bin/sh"

echo "== docker run"
port=$(node -e "const s = require('node:net').createServer().listen(0, '127.0.0.1', () => { console.log(s.address().port); s.close(); });")
docker run -d --name "$container" -p "127.0.0.1:$port:3000" "$image" > /dev/null
for _ in $(seq 1 60); do
  if curl -s -o /dev/null "http://127.0.0.1:$port/"; then break; fi
  sleep 0.5
done
curl -sS -i "http://127.0.0.1:$port/" || { docker logs "$container"; fail "the container does not answer on port $port"; }
echo
body=$(curl -sS "http://127.0.0.1:$port/")
[ "$body" = "Hello World!" ] || fail "GET / answered '$body', expected 'Hello World!'"
notfound=$(curl -sS -w ' %{http_code}' "http://127.0.0.1:$port/nope")
expected='{"message":"Cannot GET /nope","error":"Not Found","statusCode":404} 404'
[ "$notfound" = "$expected" ] || fail "GET /nope answered '$notfound', expected '$expected'"
echo "GET / -> Hello World!; GET /nope -> $notfound"
docker logs "$container"

start=$(date +%s)
docker stop "$container" > /dev/null
echo "docker stop took $(( $(date +%s) - start )) s"
echo "docker-e2e: ok (nest-ultrafast $version, $platform, $(docker image ls "$image" --format '{{.Size}}'))"
