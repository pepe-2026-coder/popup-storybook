# Invoke with Windows PowerShell 5.1 or PowerShell 7. All normal arguments pass through to render.py.
$ErrorActionPreference = 'Stop'
$python = $env:STORYBOOK_PYTHON
$runtime = Join-Path $HOME '.cache/codex-runtimes/codex-primary-runtime'
$selected = Join-Path $runtime 'selected-framework'
if (!$python -and (Test-Path -LiteralPath $selected)) {
    $candidate = Join-Path ((Get-Content -LiteralPath $selected -Raw).Trim()) 'dependencies/python/python.exe'
    if (Test-Path -LiteralPath $candidate) {$python=$candidate}
}
if (!$python) {
    $found = Get-Command python.exe -ErrorAction SilentlyContinue | Where-Object {$_.Source -notlike '*\Microsoft\WindowsApps\*'} | Select-Object -First 1
    if (!$found) {throw "Set STORYBOOK_PYTHON to python.exe (3.10 or newer)."}
    $python=$found.Source
}
$env:PYTHONUTF8 = '1'
$local = Join-Path $PWD '.runtime'
$bundled = Join-Path (Split-Path $PSScriptRoot) '.runtime'
$env:PYTHONPATH = (@($local,$bundled,$env:PYTHONPATH) | Where-Object { $_ }) -join ';'
if ($args[0] -eq '--narrate') {
    $voiceArgs = @($args | Select-Object -Skip 1)
    & $python -B (Join-Path $PSScriptRoot 'narrate.py') @voiceArgs
    exit $LASTEXITCODE
}
if ($args[0] -eq '--prepare') {
    & $python -m pip install --target $local -r (Join-Path $PSScriptRoot 'requirements.txt')
    exit $LASTEXITCODE
}
& $python -B (Join-Path $PSScriptRoot 'render.py') @args
exit $LASTEXITCODE
