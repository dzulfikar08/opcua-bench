#!/usr/bin/env bash
# Builds the Voltrus Tools client (clients/tools: vt-engine's OPC UA client session) against one or two
# voltrus-explorers checkouts, into <tools>/bin/vt-bench-client-after and, if given, vt-bench-client-before.
#   clients/setup-tools.sh <explorers checkout> [<explorers checkout, before>] [tools dir]
# Each build uses the checkout's apps/voltrus-tools/Cargo.lock (the versions the app ships with). Writes the
# commits built to <tools>/vt-versions.txt (study.sh copies it into env.txt).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
after=$(cd "$1" && pwd)
before=${2:+$(cd "$2" && pwd)}
tools=${3:-${TOOLS:-$here/../tools}}
mkdir -p "$tools/bin"
tools=$(cd "$tools" && pwd)
export CARGO_TARGET_DIR=$tools/vt-target
: > "$tools/vt-versions.txt"
build() {  # build <checkout> <before|after>
  sed "s#@EXPLORERS@#$1#" "$here/tools/Cargo.toml.in" > "$here/tools/Cargo.toml"
  cp "$1/apps/voltrus-tools/Cargo.lock" "$here/tools/Cargo.lock"
  (cd "$here/tools" && cargo build --release --features alloc-count)
  cp "$CARGO_TARGET_DIR/release/vt-bench-client" "$tools/bin/vt-bench-client-$2"
  local dirty=''
  git -C "$1" diff --quiet HEAD -- crates/mt-opcua apps/voltrus-tools/crates/vt-engine || dirty=' + uncommitted changes'
  local ua
  ua=$(sed -n '/^name = "async-opcua"$/{n;s/^version = "\(.*\)"/\1/p;q}' "$here/tools/Cargo.lock")
  echo "voltrus-tools ($2): vt-engine at voltrus-explorers $(git -C "$1" rev-parse --short HEAD)$dirty (async-opcua $ua, release build, counting allocator)" >> "$tools/vt-versions.txt"
}
build "$after" after
if [[ -n $before ]]; then build "$before" before; fi
rm -f "$here/tools/Cargo.toml" "$here/tools/Cargo.lock"
cat "$tools/vt-versions.txt"
