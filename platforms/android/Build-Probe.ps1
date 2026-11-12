param(
    [Parameter(Mandatory)][string]$JdkHome,
    [Parameter(Mandatory)][string]$AndroidSdk,
    [Parameter(Mandatory)][string]$NdkHome,
    [Parameter(Mandatory)][string]$GradleBin,
    [string]$FfmpegSource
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
$env:CC_aarch64_linux_android = $linker
$env:AR_aarch64_linux_android = Join-Path (Split-Path $linker) 'llvm-ar.exe'
Push-Location $workspace
try {
    cargo build --locked -p advhd-android-probe --target aarch64-linux-android --release
    if ($LASTEXITCODE -ne 0) { throw 'Rust ARM64 build failed' }
    python (Join-Path $PSScriptRoot 'collect_notices.py')
    if ($LASTEXITCODE -ne 0) { throw 'Dependency notice collection failed' }
    $jniDirectory = Join-Path $PSScriptRoot 'app/src/main/jniLibs/arm64-v8a'
    New-Item -ItemType Directory -Force -Path $jniDirectory | Out-Null
    Copy-Item -LiteralPath (Join-Path $workspace 'target/aarch64-linux-android/release/libadvhd_android_probe.so') -Destination $jniDirectory
    $movieArgs = @()
    if ($FfmpegSource) {
        $FfmpegSource = (Resolve-Path -LiteralPath $FfmpegSource).Path
        $movieGenerated = Join-Path $PSScriptRoot 'app/build/generated/advhdMovie'
        $movieJni = Join-Path $movieGenerated 'jniLibs/arm64-v8a'
        $movieAssets = Join-Path $movieGenerated 'assets'
        New-Item -ItemType Directory -Force -Path $movieJni, $movieAssets | Out-Null
        Copy-Item -LiteralPath (Join-Path $FfmpegSource 'COPYING.LGPLv2.1') -Destination (Join-Path $movieAssets 'FFmpeg-LGPLv2.1.txt')
        $version = (Get-Content -LiteralPath (Join-Path $FfmpegSource 'RELEASE') -Raw).Trim()
        "FFmpeg $version (LGPL 2.1 or later). Source: https://ffmpeg.org/releases/ffmpeg-$version.tar.xz" |
            Set-Content -LiteralPath (Join-Path $movieAssets 'FFmpeg-NOTICE.txt') -Encoding utf8
        $movieArgs = @('-PadvhdMovie=true')
        $clang = Join-Path (Split-Path $linker) 'clang.exe'
        $libraries = @('avformat', 'avcodec', 'avutil', 'swscale', 'swresample')
        $searchPaths = @()
        foreach ($name in $libraries) {
            $dir = Join-Path $FfmpegSource "lib$name"
            $source = Join-Path $dir "lib$name.so"
            Copy-Item -LiteralPath $source -Destination $movieJni
            $searchPaths += "-L$dir"
        }
        $linked = $libraries | ForEach-Object { "-l$_" }
        & $clang --target=aarch64-linux-android26 -shared -O2 -Wall -Wextra -Werror "-I$FfmpegSource" (Join-Path $PSScriptRoot 'movie/decoder.c') @searchPaths @linked -o (Join-Path $movieJni 'libadvhd_movie.so')
        if ($LASTEXITCODE -ne 0) { throw 'Android movie decoder build failed' }
    }
    & $GradleBin -p $PSScriptRoot assembleDebug --console=plain --max-workers=2 @movieArgs
    if ($LASTEXITCODE -ne 0) { throw 'Android APK build failed' }
    Write-Output (Join-Path $PSScriptRoot 'app/build/outputs/apk/debug/app-debug.apk')
} finally { Pop-Location }
