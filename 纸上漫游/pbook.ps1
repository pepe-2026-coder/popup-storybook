$ErrorActionPreference='Stop'
[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)
$OutputEncoding=[Console]::OutputEncoding
$cli='pbook-editor.exe'
$items=@($args)
if($items.Count -and $items[0] -eq 'play'){
    $cli='pbook-player.exe'
    $items=@($items | Select-Object -Skip 1)
}
$app=Join-Path $PSScriptRoot ('bin\'+$cli)
$dev=Join-Path $PSScriptRoot ('rust\target\release\'+$cli)
if(!(Test-Path -LiteralPath $app) -or ((Test-Path -LiteralPath $dev) -and (Get-Item -LiteralPath $dev).LastWriteTimeUtc -gt (Get-Item -LiteralPath $app).LastWriteTimeUtc)){$app=$dev}
if(!(Test-Path -LiteralPath $app)){throw 'Build the Rust app with cargo build --release in rust/ first.'}
if ($MyInvocation.ExpectingInput -and ($items -contains '-')) {
    $input | & $app @items
} else {
    & $app @items
}
exit $LASTEXITCODE
