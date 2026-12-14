#!/bin/sh
set -eu
npm run build
cargo build --locked --release -p frc-sim
work/venv/bin/pyinstaller --noconfirm --onefile --specpath work --distpath work/bin --workpath work/build --name field-converter tools/convert.py
cd desktop
../node_modules/.bin/tauri build --bundles app --config ../tools/resources.json
