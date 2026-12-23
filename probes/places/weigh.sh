#!/usr/bin/env bash
# The instructions of each operation on the set of a message's fields, as bits and as one `bool` for
# each field. It prints them, and nothing depends on it. Run it from the root of the workspace.
set -euo pipefail
here=$(dirname "$0")
CARGO_TARGET_DIR=$(mktemp -d)
trap 'rm -rf "$CARGO_TARGET_DIR"' EXIT
export CARGO_TARGET_DIR RUSTFLAGS="-C debuginfo=0 -C codegen-units=1"
cargo rustc --quiet -p places-probe --release --lib -- --emit asm
python3 "$here/count.py" "$CARGO_TARGET_DIR"/release/deps/places-*.s
