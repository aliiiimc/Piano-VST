# Construit dist\Tine73-Windows et son archive zip sur ce PC (Windows 10 ou 11, 64 bits).
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
cargo build --release --locked --bin Tine73
if ($LASTEXITCODE -ne 0) { throw 'La compilation a échoué.' }
$d = 'dist\Tine73-Windows'
if (Test-Path $d) { Remove-Item $d -Recurse -Force }
New-Item -ItemType Directory -Force $d | Out-Null
Copy-Item "target\release\Tine73.exe" $d
Copy-Item assets "$d\sons" -Recurse
Copy-Item CREDITS.md, LICENCES.txt, LISEZMOI.txt $d
$zip = "$d.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive $d $zip -CompressionLevel Fastest
Get-Item "$d\Tine73.exe", $zip | Select-Object Name, @{ n = 'Mo'; e = { [math]::Round($_.Length / 1MB, 1) } }
