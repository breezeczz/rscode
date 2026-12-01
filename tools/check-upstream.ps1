param([string]$Cache=(Join-Path ([IO.Path]::GetTempPath()) 'rscode-reference-tools'))
$ErrorActionPreference='Stop'
$workspace=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$commit='661626d0e72f97806550790a98fb87116c9db825'
$src=Join-Path $Cache $commit
$deps=Join-Path $Cache 'test-tools'
[IO.Directory]::CreateDirectory($src)|Out-Null
$required=@('src/vs','LICENSE.txt','extensions/rust/language-configuration.json','extensions/json/language-configuration.json')
$missing=@(foreach($entry in $required){
 $marker=if($entry -eq 'src/vs'){'src/vs/editor/common/core/position.ts'}else{$entry}
 if(!(Test-Path -LiteralPath (Join-Path $src $marker))){$entry}
})
if($missing.Count){
 $archive=Join-Path $Cache 'vscode.tar.gz'
 if(!(Test-Path -LiteralPath $archive)){
  curl.exe --fail --location --silent --show-error "https://codeload.github.com/microsoft/vscode/tar.gz/$commit" --output "$archive.part"
  if($LASTEXITCODE){throw 'Source download failed'}
  Move-Item -LiteralPath "$archive.part" -Destination $archive -Force
 }
 $members=@($missing | ForEach-Object {"vscode-$commit/$_"})
 tar -xf $archive -C $src --strip-components 1 @members
 if($LASTEXITCODE){throw 'Source extraction failed'}
}
$manifest=Get-Content -Raw (Join-Path $workspace 'upstream.lock.json')|ConvertFrom-Json
foreach($entry in $manifest.files){
 $hash=(Get-FileHash -LiteralPath (Join-Path $src $entry.path)).Hash
 if($hash -ne $entry.sha256){throw "Upstream source mismatch in $($entry.path)"}
}
npm.cmd install --prefix $deps --ignore-scripts --no-package-lock --registry=https://registry.npmjs.org vscode-oniguruma@1.7.0 esbuild@0.25.12 mocha@11.7.5 sinon@21.0.0 jsdom@26.1.0 assert@2.1.0 process@0.11.10 @napi-rs/canvas@0.1.80 jsonc-parser@4.0.0-next.1 vscode-json-languageservice@6.0.0-next.4 vscode-languageserver-textdocument@1.0.14
if($LASTEXITCODE){throw 'Oracle dependencies failed'}
$fixtures=Join-Path $Cache 'fixtures'
[IO.Directory]::CreateDirectory($fixtures)|Out-Null
node (Join-Path $PSScriptRoot 'upstream.cjs') $src (Join-Path $deps 'node_modules') (Join-Path $fixtures 'piece_tree.json')
if($LASTEXITCODE){throw 'Upstream tests failed'}
node (Join-Path $PSScriptRoot 'folding-oracle.cjs') $src (Join-Path $deps 'node_modules') (Join-Path $fixtures 'folding.json')
if($LASTEXITCODE){throw 'Upstream folding tests failed'}
node (Join-Path $PSScriptRoot 'projection-oracle.cjs') $src (Join-Path $deps 'node_modules') (Join-Path $fixtures 'wrapping.json')
if($LASTEXITCODE){throw 'Upstream wrapping tests failed'}
foreach($oracle in @(@('delete-oracle.cjs','delete.json'),@('indent-oracle.cjs','indent.json'),@('value-oracle.cjs','value-replace.json'),@('caret-oracle.cjs','caret.json'),@('folding-state-oracle.cjs','folding-state.json'),@('backup-oracle.cjs','backups.json'),@('heights-oracle.cjs','line-heights.json'),@('margin-oracle.cjs','margins.json'),@('preferences-oracle.cjs','preferences.json'),@('tab-oracle.cjs','tab-gestures.json'),@('overview-oracle.cjs','overview.json'),@('bracket-oracle.cjs','brackets.json'),@('column-oracle.cjs','columns.json'),@('anchor-oracle.cjs','anchor.json'),@('comment-oracle.cjs','comments.json'),@('navigation-oracle.cjs','navigation.json'),@('multicursor-oracle.cjs','multicursor.json'),@('word-command-oracle.cjs','word-commands.json'),@('line-command-oracle.cjs','line-commands.json'),@('view-line-oracle.cjs','view-projection.json'),@('decoration-oracle.cjs','decorations.json'),@('layout-state-oracle.cjs','serialized-grid.json'),@('group-oracle.cjs','editor-groups.json'))){
 node (Join-Path $PSScriptRoot $oracle[0]) $src (Join-Path $deps 'node_modules') (Join-Path $fixtures $oracle[1])
 if($LASTEXITCODE){throw "Upstream layout oracle failed: $($oracle[0])"}
}
$jsonService=$manifest.jsonLanguageService
$jsonSrc=Join-Path $Cache $jsonService.commit
if(!(Test-Path -LiteralPath (Join-Path $jsonSrc 'src/test/selectionRanges.test.ts'))){
 $archive=Join-Path $Cache 'vscode-json-languageservice-6-next-4.tar.gz'
 curl.exe --fail --silent --show-error --location ("https://codeload.github.com/microsoft/vscode-json-languageservice/tar.gz/"+$jsonService.commit) -o $archive
 if($LASTEXITCODE){throw 'JSON language service source download failed'}
 [IO.Directory]::CreateDirectory($jsonSrc)|Out-Null
 tar -xf $archive -C $jsonSrc --strip-components 1
 if($LASTEXITCODE){throw 'JSON language service source extraction failed'}
}
foreach($entry in $jsonService.files){
 if((Get-FileHash -LiteralPath (Join-Path $jsonSrc $entry.path)).Hash -ne $entry.sha256){throw "JSON source mismatch in $($entry.path)"}
}
foreach($entry in $jsonService.packageFiles){
 if((Get-FileHash -LiteralPath (Join-Path $deps ('node_modules/'+$entry.path))).Hash -ne $entry.sha256){throw "Npm source mismatch in $($entry.path)"}
}
node (Join-Path $PSScriptRoot 'smart-select-oracle.cjs') $src (Join-Path $deps 'node_modules') (Join-Path $fixtures 'smart-select.json') $jsonSrc
if($LASTEXITCODE){throw 'Smart selection comparisons failed'}
$advancedFixture=Join-Path $Cache 'live-advanced-wrap.json'
node (Join-Path $PSScriptRoot 'advanced-wrap-oracle.cjs') $src (Join-Path $deps 'node_modules') $advancedFixture
if($LASTEXITCODE){throw 'Advanced wrapping browser comparisons failed'}
$tm=$manifest.textMate
$tmSrc=Join-Path $Cache $tm.commit
if(!(Test-Path -LiteralPath (Join-Path $tmSrc 'src/theme.ts'))){
 $archive=Join-Path $Cache 'vscode-textmate-9.3.2.tar.gz'
 curl.exe --fail --silent --show-error --location ("https://codeload.github.com/microsoft/vscode-textmate/tar.gz/"+$tm.commit) -o $archive
 if($LASTEXITCODE){throw 'TextMate source download failed'}
 [IO.Directory]::CreateDirectory($tmSrc)|Out-Null
 tar -xf $archive -C $tmSrc --strip-components 1
 if($LASTEXITCODE){throw 'TextMate source extraction failed'}
}
foreach($entry in $tm.files){
 if((Get-FileHash -LiteralPath (Join-Path $tmSrc $entry.path)).Hash -ne $entry.sha256){throw "TextMate source mismatch in $($entry.path)"}
}
node (Join-Path $PSScriptRoot 'token-font-oracle.cjs') $tmSrc (Join-Path $deps 'node_modules') (Join-Path $fixtures 'token-fonts.json')
if($LASTEXITCODE){throw 'TextMate theme and grammar comparisons failed'}
foreach($f in Get-ChildItem -LiteralPath $fixtures -Filter '*.json'){
 $expected=Join-Path $workspace ('tests/fixtures/'+$f.Name)
 if((Get-FileHash $f.FullName).Hash -ne (Get-FileHash $expected).Hash){throw "Fixture drift in $($f.Name)"}
}
Push-Location $workspace
$previousWrapFixture=$env:RSCODE_ADVANCED_WRAP_FIXTURE
try{$env:RSCODE_ADVANCED_WRAP_FIXTURE=$advancedFixture;cargo test --release --locked;if($LASTEXITCODE){throw 'Rust replay failed'}}finally{$env:RSCODE_ADVANCED_WRAP_FIXTURE=$previousWrapFixture;Pop-Location}
