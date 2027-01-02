#!/bin/sh
# Run from the repository root. Only archive the staged, verified model files.
set -eu
: "${MODEL_DIR:?Set MODEL_DIR to the directory of uncompressed models}"
root=$(pwd -P)
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
app=$stage/Tachygrophos
mkdir -p "$app/models"
install -m644 "$MODEL_DIR/zh.tzf" "$MODEL_DIR/silero_vad.onnx" "$app/models/"
(cd "$app/models" && sha256sum --check --strict "$root/packaging/models.sha256")
cargo build --release --locked
install -m755 "${CARGO_TARGET_DIR:-target}/release/tinyasr-gui" packaging/add-to-menu.sh "$app/"
install -m644 README.md Cargo.lock packaging/tinyasr.svg packaging/models.sha256 "$app/"
install -m644 vendor/tinyasr/LICENSE "$app/LICENSE-TinyASR.txt"
version=$(awk -F'"' '/^version = /{print $2;exit}' Cargo.toml)
tar -czf "${1:-Tachygrophos-$version-Linux-x86_64.tar.gz}" -C "$stage" Tachygrophos
