# Assertions use geometry captured by layout-reference.mjs from the pinned build.
param([string]$ReportDir=(Join-Path $PSScriptRoot '..\target\layout-qa'))
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$dest=[IO.Directory]::CreateDirectory($ReportDir).FullName
$fixture=[IO.Directory]::CreateDirectory((Join-Path $dest 'fixture')).FullName
$file=Join-Path $fixture 'hello.rs'
[IO.File]::WriteAllText($file,"fn main() {`n    println!(`"Hello, 世界!`");`n}`n")
$jsonFile=Join-Path $fixture 'settings.json'
[IO.File]::WriteAllText($jsonFile, "{`n    `"language`": `"Rust`"`n}")
Push-Location $root
try{
 cargo build --release --locked --bin rscode
 if($LASTEXITCODE){throw 'Build failed'}
 $cases=@()
 foreach($scale in @(1.0,1.5)){foreach($scene in 'editor','split','search','brackets'){
   $label=$scale.ToString([Globalization.CultureInfo]::InvariantCulture)
   $out=Join-Path $dest "rust-$scene-$label.json"
   $sceneFile=if($scene -eq 'brackets'){$jsonFile}else{$file}
   $argv=@('--layout-check',('"{0}"' -f $fixture),('"{0}"' -f $sceneFile),$scene,$label,('"{0}"' -f $out))
   $proc=Start-Process -FilePath (Join-Path $root 'target/release/rscode.exe') -WindowStyle Hidden -ArgumentList $argv -PassThru
   if(!$proc.WaitForExit(15000)){throw 'Native capture timed out'}
   if($proc.ExitCode -ne 0 -or !(Test-Path ([IO.Path]::ChangeExtension($out,'png')))){throw 'Missing native frame'}
   if($scene -eq 'brackets'){
     Add-Type -AssemblyName System.Drawing
     $frame=Get-Content -Raw $out|ConvertFrom-Json
     $img=[Drawing.Bitmap]::new([IO.Path]::ChangeExtension($out,'png'))
     try{
       foreach($line in 0,2){
         $top=[int][Math]::Floor(($frame.editorBodyY+19*$line)*$scale)
         $left=[int][Math]::Floor(($frame.groups[0][0]+$frame.contentLeft)*$scale)
         $ink=0
         for($iy=$top;$iy -lt $top+19*$scale;$iy++){for($ix=$left;$ix -lt $left+9*$scale;$ix++){
           $c=$img.GetPixel($ix,$iy)
           if($c.R -eq 136 -and $c.G -eq 136 -and $c.B -eq 136){$ink++}
         }}
         if($ink -lt 3){throw "Missing native bracket outline on row $($line+1) at scale $scale"}
         $ruler=0
         for($iy=$top;$iy -lt $top+19*$scale;$iy++){for($ix=$img.Width-[int](13*$scale);$ix -lt $img.Width;$ix++){
           $c=$img.GetPixel($ix,$iy)
           if($c.R -eq 160 -and $c.G -eq 160 -and $c.B -eq 160){$ruler++}
         }}
         if($ruler -lt 3){throw "Missing native bracket overview mark on row $($line+1) at scale $scale"}
       }
     }finally{$img.Dispose()}
     Write-Host "Native bracket outlines and overview marks matched at scale $scale"
     continue
   }
   $a=Get-Content -Raw (Join-Path $root "tests/fixtures/layout/$scene-$label.json")|ConvertFrom-Json -AsHashtable
   $b=Get-Content -Raw $out|ConvertFrom-Json -AsHashtable
   $max=0.0
   foreach($part in $b.parts.Keys){for($i=0;$i -lt 4;$i++){$max=[Math]::Max($max,[Math]::Abs($a.parts[$part][$i]-$b.parts[$part][$i]))}}
   $groups=@($a.parts.Keys|Where-Object {$_ -like 'editor-group-container *'}|Sort-Object {$a.parts[$_][0]})
   if($groups.Count -ne $b.groups.Count){throw "Group count differs in $scene"}
   for($g=0;$g -lt $groups.Count;$g++){for($i=0;$i -lt 4;$i++){$max=[Math]::Max($max,[Math]::Abs($a.parts[$groups[$g]][$i]-$b.groups[$g][$i]))}}
   if($max*$scale -gt 1.01){throw "Geometry differs by $max DIP in $scene at $label"}
   $cases += [ordered]@{scene=$scene;scale=$scale;groups=$groups.Count;max_difference_dip=$max;max_difference_physical_px=$max*$scale}
 }}
 $cases|ConvertTo-Json|Set-Content (Join-Path $dest 'comparison.json') -Encoding utf8NoBOM
 $cases|ForEach-Object {[pscustomobject]$_}|Format-Table
}finally{Pop-Location}
