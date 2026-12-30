$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if (Test-Path .tools/cargo/bin/cargo.exe) {
    $env:RUSTUP_HOME = "$PSScriptRoot\.tools\rustup"
    $env:CARGO_HOME = "$PSScriptRoot\.tools\cargo"
    $env:Path = "$env:CARGO_HOME\bin;$PSScriptRoot\.tools\mingw64\bin;$env:Path"
    $env:Path = "$(rustc --print sysroot)\bin;$env:Path"
}
cargo test --release --locked
if ($LASTEXITCODE) { throw 'Tests failed' }
cargo build --release --locked
if ($LASTEXITCODE) { throw 'Build failed' }

