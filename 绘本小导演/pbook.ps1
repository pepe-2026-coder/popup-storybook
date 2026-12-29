$ErrorActionPreference='Stop'
$py=$env:STORYBOOK_PYTHON
$localPy=Join-Path $PSScriptRoot '.venv/Scripts/python.exe'
if(!$py -and (Test-Path -LiteralPath $localPy)){$py=$localPy}
if(!$py) {
    $sel=Join-Path $HOME '.cache/codex-runtimes/codex-primary-runtime/selected-framework'
    if(Test-Path -LiteralPath $sel){$py=Join-Path ((Get-Content -LiteralPath $sel -Raw).Trim()) 'dependencies/python/python.exe'}
}
if(!$py){$py='python.exe'}
$front=Get-ChildItem -Path (Join-Path $PSScriptRoot '*/cli.py') -File | Select-Object -First 1
if(!$front){throw "PBook CLI missing"}
& $py -I -B -X utf8 $front.FullName @args
exit $LASTEXITCODE
