#!/bin/sh
# Rebuild Zed/grammars/ezscript.wasm — the prebuilt tree-sitter grammar Zed
# loads for the EzScript extension.
#
# Zed never compiles grammars for *installed* extensions: it loads
# <extension>/grammars/<name>.wasm directly (crates/extension_host in the
# zed repo). The extensions registry prebuilds that wasm for published
# extensions; this script does the same for ours — with the exact command
# Zed itself uses for dev extensions (crates/extension/src/extension_builder.rs,
# compile_grammar): wasi-sdk clang, -fPIC -shared -Os, exporting
# tree_sitter_ezscript, with the module memory capped at 4 GiB.
#
# Requires: curl and tar. Downloads wasi-sdk 34 (the version Zed downloads)
# to /tmp on first use; set WASI_SDK_PATH to reuse an existing install.
set -eu

repo=$(cd "$(dirname "$0")/.." && pwd)
grammar=$repo/tree-sitter-ezscript
out=$repo/Zed/grammars/ezscript.wasm

sdk=${WASI_SDK_PATH:-}
if [ -z "$sdk" ]; then
    if [ ! -d /tmp/wasi-sdk-34/bin ]; then
        tgz=/tmp/wasi-sdk-34.tar.gz
        [ -f "$tgz" ] || curl -L -o "$tgz" \
            https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-34/wasi-sdk-34.0-x86_64-linux.tar.gz
        rm -rf /tmp/wasi-sdk-34 /tmp/wasi-sdk-34-extract
        mkdir -p /tmp/wasi-sdk-34-extract
        tar -xzf "$tgz" -C /tmp/wasi-sdk-34-extract
        mv /tmp/wasi-sdk-34-extract/wasi-sdk-34.0-x86_64-linux /tmp/wasi-sdk-34
    fi
    sdk=/tmp/wasi-sdk-34
fi
clang=$sdk/bin/clang

mkdir -p "$repo/Zed/grammars"
"$clang" -fPIC -shared -Os \
    -Wl,--export=tree_sitter_ezscript \
    -Wl,--max-memory=4294967296 \
    -o "$out" \
    -I "$grammar/src" \
    "$grammar/src/parser.c" \
    "$grammar/src/scanner.c"

echo "built $out"
