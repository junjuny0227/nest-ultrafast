#!/usr/bin/env bash
# Copies one platform's release build into the layout scripts/npm/pack.mjs reads,
# dist-bin/<platform>/{nest-ultrafast,nest-ultrafast-engine}, and checks that both run
# here: the CLI prints the workspace version, and the engine alone (no application
# attached) says so and exits 1. Run it on a machine that can execute the binaries (the
# release builds every platform on a runner of its own cpu).
#
#   scripts/release/stage.sh <platform> <cargo release dir> [<dist-bin dir>]
#   scripts/release/stage.sh linux-x64-musl target/x86_64-unknown-linux-musl/release
set -euo pipefail

if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <platform> <cargo release dir> [<dist-bin dir>]" >&2
  exit 2
fi
platform=$1
from=$2
out=${3:-dist-bin}/$platform
repo=$(cd "$(dirname "$0")/../.." && pwd)
version=$(node "$repo/scripts/release/version.mjs")

mkdir -p "$out"
for binary in nest-ultrafast nest-ultrafast-engine; do
  if [ ! -f "$from/$binary" ]; then
    echo "stage: $from/$binary is missing (build with cargo build --release --locked -p nest-ultrafast-cli -p nest-ultrafast-engine)" >&2
    exit 1
  fi
  cp "$from/$binary" "$out/$binary"
  chmod 0755 "$out/$binary"
  file "$out/$binary"
  ls -l "$out/$binary"
done

printed=$("$out/nest-ultrafast" --version)
if [ "$printed" != "nest-ultrafast $version" ]; then
  echo "stage: $out/nest-ultrafast prints '$printed', expected 'nest-ultrafast $version'" >&2
  exit 1
fi
echo "$printed"

# At most 10 s (macOS has no `timeout`; perl's alarm kills the exec'd engine alike).
status=0
output=$(perl -e 'alarm 10; exec @ARGV or die "exec: $!\n"' "$out/nest-ultrafast-engine" 2>&1) || status=$?
echo "$output"
if [ "$status" -ne 1 ] || ! grep -q 'without an application' <<< "$output"; then
  echo "stage: the engine without an application exited $status; expected exit 1 and the 'without an application' message" >&2
  exit 1
fi

# The oldest glibc a gnu build runs on is the newest symbol version it needs.
case $platform in
  linux-*-gnu)
    newest=$(objdump -T "$out/nest-ultrafast-engine" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n 1)
    echo "needs glibc ${newest#GLIBC_} or newer"
    ;;
esac
echo "stage: $out ok"
