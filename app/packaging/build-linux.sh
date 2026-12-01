#!/bin/sh
# Builds the Linux version on a Linux computer:   sh packaging/build-linux.sh
set -e
cd "$(dirname "$0")/.."
cargo build --release
OUT=dist/Amatla-linux-x86_64
mkdir -p "$OUT"
cp target/release/amatla "$OUT/amatla"
"$OUT/amatla" --icon-png "$OUT/amatla.png"
cp packaging/amatla.desktop packaging/README.txt packaging/portable.txt "$OUT/"
cp packaging/install-linux.sh "$OUT/install.sh"
chmod +x "$OUT/install.sh" "$OUT/amatla"
tar -C dist -czf dist/Amatla-linux-x86_64.tar.gz Amatla-linux-x86_64
echo "Done: dist/Amatla-linux-x86_64.tar.gz"
