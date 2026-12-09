<#
.SYNOPSIS
Reproducible Android .so build script for kharcha-core (arm64-v8a + x86_64).
Matches .github/workflows/release.yml targets and Cargo.toml release profile.
#>
param(
    [switch]$SkipTests,
    [string]$OutDir = ".\target\jniLibs",
    [string]$SyncToKharchaRn = ""
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

if (-not (Get-Command cargo-ndk -ErrorAction SilentlyContinue)) {
    throw "cargo-ndk not found. Install with: cargo install cargo-ndk --locked"
}
if (-not $env:ANDROID_NDK_HOME -and -not $env:NDK_HOME) {
    throw "Neither ANDROID_NDK_HOME nor NDK_HOME is set."
}

$requiredTargets = @("aarch64-linux-android", "x86_64-linux-android")
$installedTargets = rustup target list --installed
foreach ($t in $requiredTargets) {
    if ($installedTargets -notcontains $t) {
        throw "Missing Rust target '$t'. Install with: rustup target add $t"
    }
}

if (-not $SkipTests) {
    Write-Host "Running cargo test..."
    cargo test
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
}

Write-Host "Building Android .so libraries (arm64-v8a, x86_64)..."
cargo ndk -t arm64-v8a -t x86_64 -o $OutDir build --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$soFiles = @(
    (Join-Path $OutDir "arm64-v8a\libkharcha_core.so"),
    (Join-Path $OutDir "x86_64\libkharcha_core.so")
)
foreach ($f in $soFiles) {
    if (-not (Test-Path $f)) { throw "Expected build artifact missing: $f" }
    $hash = (Get-FileHash $f -Algorithm SHA256).Hash
    $len = (Get-Item $f).Length
    Write-Host "Built $f ($len bytes) SHA256=$hash"
}

if ($SyncToKharchaRn -ne "") {
    $jniLibsDest = Join-Path $SyncToKharchaRn "android\src\main\jniLibs"
    $ktDest = Join-Path $SyncToKharchaRn "android\src\main\java\uniffi\kharcha_core\kharcha_core.kt"
    Copy-Item (Join-Path $OutDir "arm64-v8a\libkharcha_core.so") (Join-Path $jniLibsDest "arm64-v8a\libkharcha_core.so") -Force
    Copy-Item (Join-Path $OutDir "x86_64\libkharcha_core.so") (Join-Path $jniLibsDest "x86_64\libkharcha_core.so") -Force
    Copy-Item ".\bindings\kotlin\uniffi\kharcha_core\kharcha_core.kt" $ktDest -Force
    Write-Host "Synced .so pair and kharcha_core.kt to $SyncToKharchaRn"
}
