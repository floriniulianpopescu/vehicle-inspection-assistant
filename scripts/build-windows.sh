#!/usr/bin/env bash
# Builds the Windows exe on Linux. Needs: bun, clang, llvm, and once:
#   rustup target add x86_64-pc-windows-msvc
#   cargo install cargo-xwin --locked
# The first run downloads Microsoft's C runtime and Windows SDK (cargo-xwin).
set -euo pipefail
cd "$(dirname "$0")/.."

command -v cargo-xwin >/dev/null || { echo "Missing cargo-xwin: cargo install cargo-xwin --locked" >&2; exit 1; }

llvm_rc=$(command -v llvm-rc || ls /usr/lib/llvm*/bin/llvm-rc 2>/dev/null | sort -V | tail -1)
[ -n "$llvm_rc" ] || { echo "Missing llvm-rc: install the llvm package" >&2; exit 1; }

# Rust ships the linker; it only needs to be called lld-link.
host=$(rustc -vV | sed -n 's/^host: //p')
links=src-tauri/target/linker
mkdir -p "$links"
ln -sf "$(rustc --print sysroot)/lib/rustlib/$host/bin/rust-lld" "$links/lld-link"
export PATH="$PWD/$links:$(dirname "$llvm_rc"):$PATH"

target=x86_64-pc-windows-msvc
bun install --frozen-lockfile
cargo test --manifest-path src-tauri/Cargo.toml
bun run tauri build --runner cargo-xwin --target "$target" --no-bundle
ls -l "src-tauri/target/$target/release/vehicle-inspection-assistant.exe"
