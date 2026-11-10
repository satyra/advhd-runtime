param(
    [Parameter(Mandatory)][string]$JdkHome,
    [Parameter(Mandatory)][string]$AndroidSdk,
    [Parameter(Mandatory)][string]$NdkHome,
    [Parameter(Mandatory)][string]$GradleBin
)
$ErrorActionPreference = 'Stop'
$workspace = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$linker = Join-Path $NdkHome 'toolchains/llvm/prebuilt/windows-x86_64/bin/aarch64-linux-android26-clang.cmd'
foreach ($required in @((Join-Path $JdkHome 'bin/java.exe'), $AndroidSdk, $linker, $GradleBin)) {
    if (-not (Test-Path -LiteralPath $required)) { throw "Missing build input: $required" }
}
$env:JAVA_HOME = $JdkHome
$env:ANDROID_HOME = $AndroidSdk
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = $linker
Push-Location $workspace
try {
    cargo build --locked -p advhd-android-probe --target aarch64-linux-android --release
    if ($LASTEXITCODE -ne 0) { throw 'Rust ARM64 build failed' }
    python (Join-Path $PSScriptRoot 'collect_notices.py')
    if ($LASTEXITCODE -ne 0) { throw 'Dependency notice collection failed' }
    $jniDirectory = Join-Path $PSScriptRoot 'app/src/main/jniLibs/arm64-v8a'
    New-Item -ItemType Directory -Force -Path $jniDirectory | Out-Null
    Copy-Item -LiteralPath (Join-Path $workspace 'target/aarch64-linux-android/release/libadvhd_android_probe.so') -Destination $jniDirectory
    & $GradleBin -p $PSScriptRoot assembleDebug --console=plain --max-workers=2
    if ($LASTEXITCODE -ne 0) { throw 'Android APK build failed' }
    Write-Output (Join-Path $PSScriptRoot 'app/build/outputs/apk/debug/app-debug.apk')
} finally { Pop-Location }
