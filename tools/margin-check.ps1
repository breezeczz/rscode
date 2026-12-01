# Compare native glyph slots and wrap-indicator pixels at independent render scales.
param([string]$ReportDir=(Join-Path $PSScriptRoot '../target/margin-qa'))
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$dest=[IO.Directory]::CreateDirectory($ReportDir).FullName
$fixture=[IO.Directory]::CreateDirectory((Join-Path $dest 'project')).FullName
$cfg=[IO.Directory]::CreateDirectory((Join-Path $fixture '.vscode')).FullName
$file=Join-Path $fixture 'sample.rs'
[IO.File]::WriteAllText($file,"abcdefghijklmnopqrstuvwxyz1234567890`nsecond`n")
Add-Type -AssemblyName System.Drawing
function Capture($scene,$label,$scale,$options) {
 [IO.File]::WriteAllText((Join-Path $cfg 'settings.json'),$options)
 $out=Join-Path $dest ("$label-$scale.json")
 $argv=@('--layout-check',('"{0}"' -f $fixture),('"{0}"' -f $file),$scene,$scale,('"{0}"' -f $out))
 $proc=Start-Process -FilePath (Join-Path $root 'target/release/rscode.exe') -WindowStyle Hidden -ArgumentList $argv -PassThru
 if(!$proc.WaitForExit(15000)){Stop-Process -Id $proc.Id;throw 'Margin capture timed out'}
 if($proc.ExitCode -ne 0){throw 'Margin capture failed'}
 Get-Content -Raw $out | ConvertFrom-Json
}
Push-Location $root
try{
 cargo build --release --locked --bin rscode
 if($LASTEXITCODE){throw 'Build failed'}
 foreach($dpi in 1.0,1.5){
  $label=$dpi.ToString([Globalization.CultureInfo]::InvariantCulture)
  $frame=Capture 'margins' 'glyphs' $label '{"editor.showFoldingControls":"always"}'
  $want=57+[Math]::Floor(5*$frame.digitWidth+0.5)+26
  if($frame.glyphWidth -ne 57 -or $frame.contentLeft -ne $want){throw "Native three-lane gutter has unexpected dimensions at $label"}
  $bmp=[Drawing.Bitmap]::new((Join-Path $dest "glyphs-$label.png"))
  try{
   foreach($slot in 0,1,2){
    $left=[int][Math]::Floor(($frame.groups[0][0]+19*$slot)*$dpi)
    $top=[int][Math]::Floor(($frame.editorBodyY+19)*$dpi)
    $ink=0
    for($iy=$top+1;$iy -lt $top+18*$dpi;$iy++){for($ix=$left+1;$ix -lt $left+18*$dpi;$ix++){
     $c=$bmp.GetPixel($ix,$iy);if($c.R -ge 140 -and $c.G -ge 140 -and $c.B -ge 140){$ink++}
    }}
    if($ink -lt 6){throw "Empty glyph slot $slot at scale $label"}
   }
  }finally{$bmp.Dispose()}
  $on=Capture 'wrap-indicator' 'wrap-on' $label '{"editor.wordWrap":"wordWrapColumn","editor.wordWrapColumn":14,"editor.wordWrapIndicator":true}'
  $off=Capture 'wrap-indicator' 'wrap-off' $label '{"editor.wordWrap":"wordWrapColumn","editor.wordWrapColumn":14,"editor.wordWrapIndicator":false}'
  if($on.wrapColumns -ne 14 -or $off.wrapColumns -ne 14 -or $on.rows[1][1] -ne 14 -or $off.rows[2][1] -ne 28){throw 'Fixed wrapping column drift'}
  $a=[Drawing.Bitmap]::new((Join-Path $dest "wrap-on-$label.png"))
  $b=[Drawing.Bitmap]::new((Join-Path $dest "wrap-off-$label.png"))
  try{
   $left=[int][Math]::Floor(($on.rows[0][3]+14*$on.halfWidth)*$dpi)
   foreach($row in 0,1,2,3){
    $top=[int][Math]::Ceiling($on.rows[$row][4]*$dpi)
    $diff=0
    for($ix=$left;$ix -lt $left+16*$dpi;$ix++){for($iy=$top;$iy -lt $top+18*$dpi;$iy++){
     if($a.GetPixel($ix,$iy).ToArgb() -ne $b.GetPixel($ix,$iy).ToArgb()){$diff++}
    }}
    if(($row -lt 2 -and $diff -lt 5) -or ($row -ge 2 -and $diff -ne 0)){throw "Incorrect wrap indicator on row $row at scale $label ($diff changed pixels)"}
   }
  }finally{$a.Dispose();$b.Dispose()}
  [IO.File]::WriteAllText($file,('x'*300)+"`n")
  $wide=Capture 'wrap-scroll' 'wrap-scroll' $label '{"editor.wordWrap":"wordWrapColumn","editor.wordWrapColumn":140,"editor.wordWrapIndicator":true}'
  if($wide.leftColumns -le 0 -or $wide.rows[0][2] -ne 140){throw 'The wide fixed wrap column did not scroll into view'}
  $bmp=[Drawing.Bitmap]::new((Join-Path $dest "wrap-scroll-$label.png"))
  try{
   $left=[int][Math]::Ceiling(($wide.rows[0][3]+140*$wide.halfWidth)*$dpi)
   $top=[int][Math]::Ceiling($wide.editorBodyY*$dpi)
   if($left -lt 0 -or $left+7*$dpi -ge $bmp.Width){throw 'Scrolled indicator is off screen'}
   $ink=0
   for($iy=$top+2;$iy -lt $top+18*$dpi;$iy++){for($ix=$left;$ix -lt $left+7*$dpi;$ix++){
    $c=$bmp.GetPixel($ix,$iy)
    if($c.R -gt 42 -and $c.R -lt 100){$ink++}
   }}
   if($ink -lt 3){throw "Missing scrolled indicator at scale $label"}
  }finally{$bmp.Dispose()}
  [IO.File]::WriteAllText($file,"abcdefghijklmnopqrstuvwxyz1234567890`nsecond`n")
  Write-Host "PASS: native glyph lanes, winning widget, fixed and horizontally scrolled wrap indicators at scale $label"
 }
}finally{Pop-Location}

