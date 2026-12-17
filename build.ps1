param(
    [ValidateSet('build','test','check','clippy')][string]$Action = 'build',
    [string]$MsvcRoot = $env:BARROX_MSVC_ROOT,
    [string]$TargetDir = "target\compact",
    [switch]$Preview
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:PATH = "$HOME\.cargo\bin;$env:PATH"
if ($MsvcRoot) {
    $vc = (Get-ChildItem "$MsvcRoot\VC\Tools\MSVC" -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
    $sdk = (Get-ChildItem "$MsvcRoot\Windows Kits\10\Lib" -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
    $env:PATH = "$vc\bin\Hostx64\x64;$env:PATH"
    $env:LIB = "$vc\lib\x64;$sdk\um\x64;$sdk\ucrt\x64;$env:LIB"
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "link.exe"
}
$targets = if ($Preview) { '--lib', '--bin', 'barrox' } else { '--all-targets' }
cargo $Action --target-dir $TargetDir --release --locked @targets
if ($LASTEXITCODE) { throw "cargo $Action failed" }
