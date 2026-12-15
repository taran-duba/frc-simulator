$ErrorActionPreference = 'Stop'
function Run { & $args[0] $args[1..($args.Length - 1)]; if ($LASTEXITCODE -ne 0) { throw "failed: $args" } }
Run npm run build
Run cargo build --locked --release -p frc-sim
Run work\venv\Scripts\pyinstaller.exe --noconfirm --onefile --specpath work --distpath work\bin --workpath work\build --name field-converter tools\convert.py
Set-Location desktop
Run ..\node_modules\.bin\tauri.cmd build --bundles nsis --config ..\tools\resources.windows.json
