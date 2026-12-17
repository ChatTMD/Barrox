param(
    [string]$Zig = "$PSScriptRoot\target\tools\ziglang\zig.exe",
    [string]$MsvcRoot = $env:BARROX_MSVC_ROOT
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
# The build cache is separate from both F5's live files and the release.
$build = Join-Path $PSScriptRoot 'target\package'
$bin = Join-Path $build 'release'
& .\build.ps1 -MsvcRoot $MsvcRoot -TargetDir $build
& .\media.ps1 -Zig $Zig -OutputDir $bin
& .\build.ps1 test -MsvcRoot $MsvcRoot -TargetDir $build

$out = Join-Path $PSScriptRoot 'dist\barrox'
New-Item -ItemType Directory -Force -Path $out | Out-Null
$runtime = 'barrox.exe','barrox_shell.dll','barrox_media.dll','avcodec-63.dll','avformat-63.dll',
           'avutil-61.dll','swresample-7.dll','swscale-10.dll','dav1d.dll'
foreach ($name in $runtime) {
    $src = Join-Path $bin $name
    $dest = Join-Path $out $name
    if (!(Test-Path -LiteralPath $dest) -or (Get-FileHash -LiteralPath $dest).Hash -ne (Get-FileHash -LiteralPath $src).Hash) {
        Copy-Item -LiteralPath $src -Destination $dest
    }
}
Write-Host "Barrox: $out\barrox.exe"
