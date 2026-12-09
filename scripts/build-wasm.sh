#!/usr/bin/env bash
# Compiles the simulator (crates/wasm) to WebAssembly and generates its JavaScript bindings into
# web/src/wasm. Needs a Rust toolchain; the wasm-bindgen CLI matching the crate's pinned version is
# downloaded (and checksum-verified) into .cache when it isn't on PATH.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' crates/wasm/Cargo.toml)
[ -n "$version" ] || { echo "crates/wasm/Cargo.toml must pin wasm-bindgen exactly (=x.y.z)" >&2; exit 1; }

if command -v rustup > /dev/null; then
  rustup target add wasm32-unknown-unknown > /dev/null 2>&1 || rustup target add wasm32-unknown-unknown
fi
cargo build --release --target wasm32-unknown-unknown -p ascent-wasm

bindgen=$(command -v wasm-bindgen || true)
if [ -z "$bindgen" ] || [ "$("$bindgen" --version | awk '{print $2}')" != "$version" ]; then
  dir=".cache/wasm-bindgen-$version"
  if [ ! -x "$dir/wasm-bindgen" ]; then
    case "$(uname -s)-$(uname -m)" in
      Linux-x86_64) triple=x86_64-unknown-linux-musl ;;
      Linux-aarch64) triple=aarch64-unknown-linux-musl ;;
      Darwin-arm64) triple=aarch64-apple-darwin ;;
      Darwin-x86_64) triple=x86_64-apple-darwin ;;
      *) echo "No wasm-bindgen $version build for $(uname -sm); install it with cargo install wasm-bindgen-cli --version $version" >&2; exit 1 ;;
    esac
    name="wasm-bindgen-$version-$triple"
    url="https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$name.tar.gz"
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    curl -fsSL "$url" -o "$tmp/$name.tar.gz"
    curl -fsSL "$url.sha256sum" -o "$tmp/$name.tar.gz.sha256sum"
    expected=$(awk '{print $1}' "$tmp/$name.tar.gz.sha256sum")
    actual=$( (sha256sum "$tmp/$name.tar.gz" 2> /dev/null || shasum -a 256 "$tmp/$name.tar.gz") | awk '{print $1}')
    [ "$expected" = "$actual" ] || { echo "wasm-bindgen download failed its checksum" >&2; exit 1; }
    mkdir -p "$dir"
    tar -xzf "$tmp/$name.tar.gz" -C "$dir" --strip-components=1
  fi
  bindgen="$dir/wasm-bindgen"
fi

rm -rf web/src/wasm
"$bindgen" --target web --out-dir web/src/wasm --out-name ascent target/wasm32-unknown-unknown/release/ascent_wasm.wasm
