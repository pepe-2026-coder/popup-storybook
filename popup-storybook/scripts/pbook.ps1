$ErrorActionPreference='Stop'
$here=Split-Path -Parent $PSScriptRoot
$paths=@($env:PBOOK_HOME)
$pointer=Join-Path $here '.pbook-home'
if(Test-Path -LiteralPath $pointer){$paths+=((Get-Content -LiteralPath $pointer -Raw -Encoding UTF8).Trim())}
$paths+=@( (Join-Path (Split-Path $here) '绘本小导演'), (Join-Path $PWD '绘本小导演'), (Join-Path (Split-Path $here) '纸上漫游'), (Join-Path $PWD '纸上漫游'), "$PWD" )
foreach($folder in $paths) {
 if($folder -and (Test-Path -LiteralPath (Join-Path $folder 'pbook.ps1'))) {
   $editor=Join-Path $folder 'pbook.ps1'
   if ($MyInvocation.ExpectingInput -and ($args -contains '-')) {
     $input | & $editor @args
   } else {
     & $editor @args
   }
   exit $LASTEXITCODE
 }
}
throw 'Set PBOOK_HOME to your PBook app directory.'
