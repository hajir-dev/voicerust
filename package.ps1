# Tests and builds VoiceRust, then writes dist\VoiceRust-Setup-<version>.exe
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
. ./build.ps1
$version = [regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "([^"]+)"').Groups[1].Value
$env:VOICERUST_APP = "$PSScriptRoot\target\release\voicerust.exe"
$env:VOICERUST_UNINSTALL = "$PSScriptRoot\target\installer\release\uninstall.exe"
if ((Get-Item $env:VOICERUST_APP).VersionInfo.ProductVersion -ne $version) { throw 'The program has no icon and version. Is windres available?' }
if (-not (Get-ChildItem installer/vbcable/*.zip -ErrorAction SilentlyContinue)) { Write-Warning 'installer/vbcable has no VB-CABLE package, so setup will not offer the virtual microphone.' }
foreach ($bin in 'uninstall', 'setup') {
    cargo build --release --locked --manifest-path installer/Cargo.toml --target-dir target/installer --bin $bin
    if ($LASTEXITCODE) { throw "Building $bin failed" }
}
New-Item -ItemType Directory -Force dist | Out-Null
$out = "dist\VoiceRust-Setup-$version.exe"
Copy-Item target\installer\release\setup.exe $out -Force
Get-Item $out | Select-Object Name, Length
