#!/bin/bash
# Dağıtılacak exe'yi derler. Derleyici klasör yollarını exe'ye gömer;
# kullanıcı adı görünmesin diye kısaltılır.
set -e
cd "$(dirname "$0")"
ev=$(cygpath -w "${CARGO_HOME:-$HOME/.cargo}")
export RUSTFLAGS="-C target-feature=+crt-static --remap-path-prefix=$ev=cargo --remap-path-prefix=$(cygpath -w "$PWD")=."
cargo build --release --locked --target-dir target/yayin "$@"
exe=target/yayin/release/SestenMetne.exe
if grep -aqiF "$(basename "$HOME")" "$exe"; then echo "HATA: exe içinde kullanıcı adı var" >&2; exit 1; fi
sha256sum "$exe"
