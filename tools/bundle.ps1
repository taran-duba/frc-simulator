$ErrorActionPreference = 'Stop'
# Call npm.cmd, not npm: npm.ps1 rebuilds its arguments from the caller's command line,
# which breaks when it is invoked through a helper.
function Run([string]$exe, [string[]]$rest) {
    & $exe @rest
    if ($LASTEXITCODE -ne 0) { throw "failed ($LASTEXITCODE): $exe $rest" }
}
Set-Location (Split-Path -Parent $PSScriptRoot)
Run npm.cmd @('run', 'build')
Run cargo @('build', '--locked', '--release', '-p', 'frc-sim')
Run work\venv\Scripts\pyinstaller.exe @('--noconfirm', '--onefile', '--specpath', 'work', '--distpath', 'work\bin', '--workpath', 'work\build', '--name', 'field-converter', 'tools\cad.py')
Set-Location desktop
$cfg = @('build', '--bundles', 'nsis', '--config', '..\tools\resources.windows.json')
# Signed updater artifacts need the private key, which only release CI has.
if ($env:TAURI_SIGNING_PRIVATE_KEY) { $cfg += @('--config', '..\tools\updater.json') }
# The SolidWorks exporter rides along, so From CAD can read the open assembly in one step.
# It needs the .NET SDK to build; without one the app says where to download it instead.
$exporter = $false
if (Get-Command dotnet -ErrorAction SilentlyContinue) {
    & dotnet build ..\tools\solidworks\App -c Release | Out-Null
    $exporter = $LASTEXITCODE -eq 0
}
if ($exporter) { $cfg += @('--config', '..\tools\exporter.json') }
else { Write-Warning 'NOT BUNDLED: the SolidWorks exporter (dotnet build tools/solidworks/App failed or dotnet is missing)' }
Run ..\node_modules\.bin\tauri.cmd $cfg
