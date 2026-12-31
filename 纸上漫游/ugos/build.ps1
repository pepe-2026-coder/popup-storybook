# PowerShell 7, Rust (x86_64-unknown-linux-gnu), Windows bsdtar, Node.js.
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$cache=Join-Path $PSScriptRoot '../rust/target/ugos'
[void][IO.Directory]::CreateDirectory("$cache/deb")
$cache=(Resolve-Path $cache).Path
Push-Location $cache
try{
 $pkgs=Get-Content "$PSScriptRoot/debian.lock.json" -Raw | ConvertFrom-Json -AsHashtable
 foreach($k in $pkgs.Keys){
  $item=$pkgs[$k]
  $file="deb/$k.deb"
  if(!(Test-Path -LiteralPath $file)){Invoke-WebRequest "https://deb.debian.org/debian/$($item.Filename)" -OutFile $file}
  if((Get-FileHash -LiteralPath $file).Hash -ne $item.SHA256){throw "Debian dependency checksum mismatch $k"}
 }
 $name='skia-binaries-da4579b39b75fa2187c5-x86_64-unknown-linux-gnu-pdf.tar.gz'
 if(!(Test-Path -LiteralPath $name)){Invoke-WebRequest "https://github.com/rust-skia/skia-binaries/releases/download/0.90.0/$name" -OutFile $name}
 if((Get-FileHash -LiteralPath $name).Hash -ne 'EC7F0DC188541F8964B9F725AE488C752D9B52C2B89EEFA4C59C566FB0AB138A'){throw "Skia checksum mismatch"}
 node "$PSScriptRoot/sysroot.cjs"
 tar.exe -xOf $name skia-binaries/LICENSE_SKIA > notices/skia.txt
 if(!(Test-Path 'node_modules/tar-stream/package.json')){npm install --prefix . --no-audit --no-fund --ignore-scripts tar-stream@3.3.0}
 Set-Location $PSScriptRoot
 $lib="$cache/sys"
$env:SKIA_BINARIES_URL="file://$cache/skia-binaries-{key}.tar.gz"
$env:CARGO_TARGET_DIR="$cache/cargo"
$env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=Join-Path (rustc --print sysroot) 'lib/rustlib/x86_64-pc-windows-msvc/bin/rust-lld.exe'
$env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C linker-flavor=ld.lld -L native=$lib -C link-arg=$lib/Scrt1.o -C link-arg=$lib/crti.o -C link-arg=$lib/crtbeginS.o -C link-arg=-lc_nonshared -C link-arg=-lgcc -C link-arg=$lib/crtendS.o -C link-arg=$lib/crtn.o -C link-arg=--dynamic-linker=/lib64/ld-linux-x86-64.so.2 -C link-arg=--no-as-needed -C link-arg=-l:ld-linux-x86-64.so.2"

 cargo build --locked --target x86_64-unknown-linux-gnu --release
 node image.cjs
 Write-Output "$cache/cn.paperwalk.docker.reader"
}finally{Pop-Location;Remove-Item Env:SKIA_BINARIES_URL,Env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS,Env:CARGO_TARGET_DIR,Env:CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER -ErrorAction SilentlyContinue}
