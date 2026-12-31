# PowerShell 7, JDK 17, SDK 35, Android NDK, Rust android targets.
param([switch]$Debug,[switch]$PackageOnly)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$base=Split-Path -Parent $PSScriptRoot
$rust=Join-Path $base 'rust'
$cache=Join-Path $rust 'target/android-cache'
$work=Join-Path $rust 'target/android-tv'
$dep=Join-Path $cache 'smb'
$tools=Join-Path $env:ANDROID_HOME 'build-tools/35.0.0'
$api=Join-Path $env:ANDROID_HOME 'platforms/android-35/android.jar'
if(!$env:ANDROID_NDK){$env:ANDROID_NDK='C:\AndroidSdk\ndk\23.1.7779620'}
$llvm=Join-Path $env:ANDROID_NDK 'toolchains/llvm/prebuilt/windows-x86_64/bin'
$native=@{'arm64-v8a'='aarch64-linux-android';'x86_64'='x86_64-linux-android'}
foreach($path in $work,$dep,"$work/assets","$work/classes","$work/dex","$work/res-gen","$cache/smb-dex"){
 [void][IO.Directory]::CreateDirectory($path)
}
$jars=foreach($entry in (Get-Content -LiteralPath "$PSScriptRoot/smb.lock")){
 $hash,$name=$entry.Split(' ')
 $jar=Join-Path $dep ([IO.Path]::GetFileName($name)+'.jar')
 if(!(Test-Path -LiteralPath $jar)){Invoke-WebRequest "https://repo.maven.apache.org/maven2/$name.jar" -OutFile $jar}
 if((Get-FileHash -LiteralPath $jar).Hash -ne $hash){throw "依赖校验失败 $name"}
 $jar
}
if(!$PackageOnly){
  Push-Location $rust
  try{
    $env:SKIA_BINARIES_URL="file://$cache/skia-binaries-{key}.tar.gz"
    foreach($triple in $native.Values){
      $artifact="skia-binaries-da4579b39b75fa2187c5-$triple-pdf.tar.gz"
      if(!(Test-Path -LiteralPath "$cache/$artifact")){Invoke-WebRequest "https://github.com/rust-skia/skia-binaries/releases/download/0.90.0/$artifact" -OutFile "$cache/$artifact"}
      $prefix='CARGO_TARGET_'+$triple.Replace('-','_').ToUpperInvariant()
      Set-Item "env:$($prefix)_LINKER" "$llvm/clang.exe"
      Set-Item "env:$($prefix)_RUSTFLAGS" "-C link-arg=--target=$($triple)26 -C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-soname,libpbook_core.so"
    }
    cargo build --locked --release --lib --target aarch64-linux-android --target x86_64-linux-android
  }finally{Pop-Location;Remove-Item Env:SKIA_BINARIES_URL -ErrorAction SilentlyContinue}
}
foreach($abi in $native.Keys){
  $triple=$native[$abi]
  $lib="$work/lib/$abi"
  [void][IO.Directory]::CreateDirectory($lib)
  Copy-Item -LiteralPath "$rust/target/$triple/release/libpbook_core.so" -Destination "$lib/libpbook_core.so"
  & "$llvm/clang.exe" "--target=$($triple)26" -O2 -shared -fPIC '-Wl,-z,max-page-size=16384' '-Wl,--no-undefined' '-Wl,-soname,libpbook_tv.so' "-I$rust/include" "$PSScriptRoot/bridge.c" "-L$lib" -lpbook_core -ljnigraphics -o "$lib/libpbook_tv.so"
}
Copy-Item -LiteralPath "$base/书架/米米和妈妈大扫除.pbook" -Destination "$work/assets/sample.pbook"
Push-Location $work
try{
 Copy-Item -LiteralPath $api -Destination 'android.jar'
 & "$tools/aapt2.exe" compile --dir '../../../android-tv/res' -o res.zip
 & "$tools/aapt2.exe" link -I android.jar --manifest '../../../android-tv/AndroidManifest.xml' --java res-gen -A assets -o base.apk res.zip
}finally{Pop-Location}
$java=@(Get-ChildItem -Path "$PSScriptRoot/src","$work/res-gen" -Recurse -Filter '*.java'|Select-Object -ExpandProperty FullName)
javac -encoding UTF-8 -source 8 -target 8 -bootclasspath "$tools/core-lambda-stubs.jar;$api" -classpath ($jars -join ';') -d "$work/classes" @java
jar cf "$work/app.jar" -C "$work/classes" .
& "$tools/d8.bat" --release --min-api 26 --lib $api --output "$work/dex" "$work/app.jar"
$lock=(Get-FileHash "$PSScriptRoot/smb.lock").Hash
if(!(Test-Path -LiteralPath "$cache/smb-dex/classes.dex") -or !(Test-Path "$cache/$lock.ready")){
 & "$tools/d8.bat" --release --min-api 26 --lib $api --output "$cache/smb-dex" @jars
 [IO.File]::WriteAllText("$cache/$lock.ready",$lock)
}
$zip=[IO.Compression.ZipFile]::Open("$work/base.apk",'Update')
try{
 function Add-ApkEntry($src,$dst){[void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$src,$dst,[IO.Compression.CompressionLevel]::Optimal)}
 Add-ApkEntry "$work/dex/classes.dex" 'classes.dex'
 Add-ApkEntry "$cache/smb-dex/classes.dex" 'classes2.dex'
 foreach($abi in $native.Keys){foreach($so in 'libpbook_core.so','libpbook_tv.so'){Add-ApkEntry "$work/lib/$abi/$so" "lib/$abi/$so"}}
}finally{$zip.Dispose()}
Push-Location $work
try{& "$tools/zipalign.exe" -f -P 16 4 base.apk aligned.apk}finally{Pop-Location}
if($Debug){
 $out="$work/tv-debug.apk";$key="$env:USERPROFILE/.android/debug.keystore";$alias='androiddebugkey';$pass='pass:android'
}else{
 $keydir="$env:USERPROFILE/.android/paperwalk-tv"
 [void][IO.Directory]::CreateDirectory($keydir)
 $key="$keydir/tv.p12"; $alias='paperwalktv'; $pass='env:PBOOK_TV_KEY'
 $out="$base/纸上漫游-AndroidTV-2.1.2.apk"
 if(!(Test-Path $key)){
  $env:PBOOK_TV_KEY=[Convert]::ToBase64String([Security.Cryptography.RandomNumberGenerator]::GetBytes(36))
  $env:PBOOK_TV_KEY|ConvertTo-SecureString -AsPlainText -Force|ConvertFrom-SecureString|Set-Content "$keydir/tv.dpapi"
  keytool -genkeypair -storetype pkcs12 -keystore $key -alias $alias -storepass:env PBOOK_TV_KEY -keyalg RSA -keysize 3072 -validity 10950 -dname 'CN=Paperwalk TV'
 }else{
  $secret=Get-Content "$keydir/tv.dpapi"|ConvertTo-SecureString
  $env:PBOOK_TV_KEY=[Net.NetworkCredential]::new('',$secret).Password
 }
}
try{& "$tools/apksigner.bat" sign --ks $key --ks-key-alias $alias --ks-pass $pass --v4-signing-enabled false --out $out "$work/aligned.apk"}
finally{Remove-Item Env:PBOOK_TV_KEY -ErrorAction SilentlyContinue}
& "$tools/apksigner.bat" verify --verbose $out
Get-Item $out|Select-Object FullName,Length
