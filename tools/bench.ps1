param([string]$ReportDir = (Join-Path $PSScriptRoot '..\target\bench-results'))
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Push-Location $root
try {
 cargo build --release --locked --bin rscode --example workload
 if($LASTEXITCODE){throw 'Build failed'}
 $fixtureDir=Join-Path ([IO.Path]::GetTempPath()) 'rscode-bench-661626d'
 [IO.Directory]::CreateDirectory($fixtureDir)|Out-Null
 $dest=[IO.Directory]::CreateDirectory($ReportDir).FullName
 $line=('const value = "sample text for editing and benchmark";'.PadRight(99)+"`n")
 $block=[Text.Encoding]::ASCII.GetBytes($line*10000)
 $marker=[Text.Encoding]::ASCII.GetBytes('rscode-marker')
 $size=100MB
 foreach($case in 'empty','million','long'){
    $file=Join-Path $fixtureDir "$case.txt"
    $f=[IO.File]::Create($file)
    try {
      if($case -ne 'empty'){
        if($case -eq 'long'){
          $a=[Text.Encoding]::ASCII.GetBytes('a'*1MB);for($i=0;$i -lt 10;$i++){$f.Write($a)};$f.WriteByte(10)
        }
        while($f.Position -lt $size){$f.Write($block,0,[int][Math]::Min($block.Length,$size-$f.Position))}
        foreach($offset in @(200L,20MB,60MB,90MB)){$f.Position=$offset;$f.Write($marker)}
      }
    }finally{$f.Dispose()}
    $gui=Join-Path $dest "$case-gui.json"
    $proc=Start-Process -FilePath (Join-Path $root 'target\release\rscode.exe') -WindowStyle Hidden -ArgumentList @('--benchmark',('"{0}"' -f $file),('"{0}"' -f $gui)) -PassThru
    if(!$proc.WaitForExit(55000)){Stop-Process -Id $proc.Id;throw "Timing run exceeded 55 s ($case)"}
    if($proc.ExitCode -ne 0 -or !(Test-Path -LiteralPath $gui)){throw "Missing GUI benchmark for $case"}
    if($case -ne 'empty'){
      & (Join-Path $root 'target\release\examples\workload.exe') $file (Join-Path $dest "$case-operations.json")
      if($LASTEXITCODE){throw "Operation benchmark failed ($case)"}
    }
    Get-Content -Raw $gui
 }
}finally{Pop-Location}
