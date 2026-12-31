# PowerShell 7. Supply the build_dir produced by the Linux ugcli pack command.
param([Parameter(Mandatory)][string]$BuildDir)
$ErrorActionPreference='Stop'
$build=(Resolve-Path -LiteralPath $BuildDir).Path
$cache=(Resolve-Path -LiteralPath "$PSScriptRoot/../rust/target/ugos").Path
$out=Join-Path $PSScriptRoot '../绿联NAS-Intel'
$app='cn.paperwalk.docker.reader'
$tar=Join-Path $build 'rootfs/images/paperwalk.tar'
$source=Join-Path $cache "$app/rootfs_amd64/images/paperwalk.tar"
$digest=(Get-FileHash -LiteralPath $source).Hash
if((Get-FileHash -LiteralPath $tar).Hash -ne $digest){throw 'UPK staging image differs from local build'}
$pkgs=@(Get-ChildItem -LiteralPath "$build/pkgs/upk" -Filter "amd64_nasync_${app}_*.upk")
if($pkgs.Count -ne 1){throw 'Expected one amd64 NAS build'}
$pkg=$pkgs[0]
$info=Get-Content -LiteralPath (Join-Path $pkg.DirectoryName ($pkg.BaseName+'.product.json')) -Raw | ConvertFrom-Json
if($info.appId -ne $app -or $info.arch -ne 'amd64' -or $info.hash -ne (Get-FileHash -LiteralPath $pkg.FullName -Algorithm MD5).Hash){
 throw 'UPK does not match its ugcli manifest'
}
$stage=Join-Path $cache ('release-'+[Guid]::NewGuid().ToString('N'))
[void][IO.Directory]::CreateDirectory($stage)
$config=Get-Content -LiteralPath "$PSScriptRoot/package/rootfs_common/docker-compose.yaml" -Raw
$config=$config.Replace('${PBOOK_PIN}','CHANGE_ME').Replace('${BOOK_FOLDER}','/volume1/绘本')
$config=$config -replace '(?m)^(    image: [^\r\n]+)', ('$1'+"`n    pull_policy: never")
$config | Set-Content -LiteralPath "$stage/docker-compose.yaml" -Encoding utf8
Copy-Item -LiteralPath $tar,"$PSScriptRoot/安装说明.md" -Destination $stage
$zip="$stage.zip"
[IO.Compression.ZipFile]::CreateFromDirectory($stage,$zip)
$archive=[IO.Compression.ZipFile]::OpenRead($zip)
try{
 foreach($name in @('paperwalk.tar','docker-compose.yaml','安装说明.md')){
  $stream=$archive.GetEntry($name).Open()
  try{if((Get-FileHash -InputStream $stream).Hash -ne (Get-FileHash -LiteralPath "$stage/$name").Hash){throw $name}}
  finally{$stream.Dispose()}
 }
}finally{$archive.Dispose()}
[void][IO.Directory]::CreateDirectory($out)
Copy-Item -LiteralPath $pkg.FullName,"$stage/安装说明.md" -Destination $out
Copy-Item -LiteralPath $zip -Destination "$out/纸上漫游-Docker-离线包.zip"
Get-FileHash -LiteralPath (Join-Path $out $pkg.Name),"$out/纸上漫游-Docker-离线包.zip" | ForEach-Object {
 "$($_.Hash.ToLowerInvariant())  $([IO.Path]::GetFileName($_.Path))"
} | Set-Content -LiteralPath "$out/SHA256SUMS.txt" -Encoding utf8
Write-Output "Verified $($info.version.version) / Docker image SHA256 $digest"
