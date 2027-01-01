#!/bin/sh
set -eu
npm run build
cargo build --locked --release -p frc-sim
work/venv/bin/pyinstaller --noconfirm --onefile --specpath work --distpath work/bin --workpath work/build --name field-converter tools/cad.py
cd desktop
set -- --config ../tools/resources.json
# Signed updater archives need the private key, which only release CI has.
if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then set -- "$@" --config ../tools/updater.json; fi
# The SolidWorks exporter rides along, so the app can hand it over for the PC that has SolidWorks.
# It needs the .NET SDK to build; without one the app says where to download it instead.
if command -v dotnet >/dev/null 2>&1 && dotnet build ../tools/solidworks/App -c Release >/dev/null; then
  set -- "$@" --config ../tools/exporter.json
else
  echo "NOT BUNDLED: the SolidWorks exporter (dotnet build tools/solidworks/App failed or dotnet is missing)" >&2
fi
../node_modules/.bin/tauri build --bundles app "$@"
