param([switch]$Compact)
$ErrorActionPreference='Stop'
$py=$env:STORYBOOK_PYTHON
$localPy=Join-Path (Split-Path $PSScriptRoot) '.venv/Scripts/python.exe'
if(!$py -and (Test-Path -LiteralPath $localPy)){$py=$localPy}
if(!$py) {
    $sel=Join-Path $HOME '.cache/codex-runtimes/codex-primary-runtime/selected-framework'
    if(Test-Path -LiteralPath $sel) { $py=Join-Path ((Get-Content -LiteralPath $sel -Raw).Trim()) 'dependencies/python/python.exe' }
}
if(!$py){$py='python.exe'}
$extra=@()
if($Compact){$extra=@('--compact')}
& $py -I -B -X utf8 (Join-Path $PSScriptRoot 'mcp.py') @extra
exit $LASTEXITCODE
