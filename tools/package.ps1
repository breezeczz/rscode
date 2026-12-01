param([string]$RipgrepArchive)
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $root
try{
 cargo build --release --locked --bin rscode
 if($LASTEXITCODE){throw 'Release build failed'}
 $target=(Resolve-Path 'target').Path
 if(!$RipgrepArchive){
   $RipgrepArchive=Join-Path $target 'ripgrep-v15.0.1-win64.zip'
   if(!(Test-Path -LiteralPath $RipgrepArchive)){
    curl.exe --fail --silent --show-error --location 'https://github.com/microsoft/ripgrep-prebuilt/releases/download/v15.0.1/ripgrep-v15.0.1-x86_64-pc-windows-msvc.zip' --output $RipgrepArchive
    if($LASTEXITCODE){throw 'ripgrep download failed'}
   }
 }
 if((Get-FileHash -LiteralPath $RipgrepArchive).Hash -ne 'BD28761F4918EA8FCB7A95F636B4422A915D55AF268D9805BE82D8CE0FDFC823'){throw 'Unexpected ripgrep archive checksum'}
 $stage=Join-Path $target ('package-'+[Guid]::NewGuid())
 $licenses=Join-Path $stage 'licenses'
 [IO.Directory]::CreateDirectory($licenses)|Out-Null
 tar -xf $RipgrepArchive -C $stage rg.exe
 if($LASTEXITCODE){throw 'ripgrep extraction failed'}
 Copy-Item -LiteralPath (Join-Path $stage 'rg.exe') -Destination 'target/release/rg.exe'
 Copy-Item -LiteralPath 'target/release/rscode.exe','LICENSE.txt','README.md','upstream.lock.json' -Destination $stage
 Copy-Item -LiteralPath 'docs' -Destination (Join-Path $stage 'docs') -Recurse
 Get-ChildItem 'assets' -File|Where-Object { $_.Name -like '*LICENSE*.txt' -or $_.Name -like '*NOTICE*.txt' }|Copy-Item -Destination $licenses
 $meta=(cargo metadata --locked --format-version 1 --filter-platform x86_64-pc-windows-msvc)|ConvertFrom-Json
 if($LASTEXITCODE){throw 'Dependency metadata failed'}
 $loader=(Get-Content -Raw 'upstream.lock.json'|ConvertFrom-Json).webView2Loader
 $bindings=$meta.packages|Where-Object {($_.name+' '+$_.version) -eq $loader.bindings}|Select-Object -First 1
 if(!$bindings -or (Get-FileHash -LiteralPath (Join-Path (Split-Path $bindings.manifest_path) $loader.file)).Hash -ne $loader.sha256){throw 'WebView2 SDK loader checksum mismatch'}
 $notices=foreach($pkg in $meta.packages){
   if($pkg.name -eq 'rscode'){continue}
   $dir=Split-Path $pkg.manifest_path
   $dest=Join-Path $licenses ($pkg.name+'-'+$pkg.version)
   $files=@(Get-ChildItem -LiteralPath $dir -File|Where-Object Name -match '^(license|licence|copying|unlicense|notice)([-.].*)?$')
   if($files.Count){[IO.Directory]::CreateDirectory($dest)|Out-Null;$files|Copy-Item -Destination $dest}
   "$($pkg.name) $($pkg.version)  $($pkg.license)  $($pkg.repository)"
 }
 $notices|Set-Content -LiteralPath (Join-Path $licenses 'Rust-dependencies.txt') -Encoding utf8NoBOM
 $zip=Join-Path $target 'rsCode-windows-x64.zip'
 Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip -Force
 Get-FileHash $zip
 $full=[IO.Path]::GetFullPath($stage)
 if(([IO.Directory]::GetParent($full).FullName -eq $target) -and ([IO.Path]::GetFileName($full) -match '^package-[0-9a-f-]{36}$')){Remove-Item -LiteralPath $full -Recurse -Force}
}finally{Pop-Location}
