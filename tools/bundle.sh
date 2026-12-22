#!/bin/sh
set -eu
npm run build
cargo build --locked --release -p frc-sim
work/venv/bin/pyinstaller --noconfirm --onefile --specpath work --distpath work/bin --workpath work/build --name field-converter tools/convert.py
cd desktop
set -- --config ../tools/resources.json
# Signed updater archives need the private key, which only release CI has.
if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then set -- "$@" --config ../tools/updater.json; fi
../node_modules/.bin/tauri build --bundles app "$@"
