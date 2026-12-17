param(
    [string]$Zig = "$PSScriptRoot\target\tools\ziglang\zig.exe",
    [string]$OutputDir = "$PSScriptRoot\target\compact\release"
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (!(Test-Path -LiteralPath $Zig)) { $Zig = (Get-Command zig.exe).Source }
python -X utf8 scripts/media.py $Zig $OutputDir
if ($LASTEXITCODE) { throw 'Decoder build failed' }
