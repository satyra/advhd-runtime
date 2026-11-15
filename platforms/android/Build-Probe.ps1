param(
    [Parameter(Mandatory)][string]$JdkHome,
    [Parameter(Mandatory)][string]$AndroidSdk,
    [Parameter(Mandatory)][string]$NdkHome,
    [Parameter(Mandatory)][string]$GradleBin,
    [ValidateSet('arm64-v8a', 'x86_64')][string[]]$Abis = @('arm64-v8a'),
    [hashtable]$FfmpegSources = @{},
    [string]$FfmpegSource
)
$ErrorActionPreference = 'Stop'
$workspace = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$llvm = Join-Path $NdkHome 'toolchains/llvm/prebuilt/windows-x86_64/bin'
$targets = @{ 'arm64-v8a' = 'aarch64-linux-android'; 'x86_64' = 'x86_64-linux-android' }
$machines = @{ 'arm64-v8a' = 183; 'x86_64' = 62 }
$libraries = @('avformat', 'avcodec', 'avutil', 'swscale', 'swresample')
if ($Abis.Count -eq 0 -or @($Abis | Select-Object -Unique).Count -ne $Abis.Count) { throw 'ABIs must be nonempty and unique' }
# Preserve the old ARM-only source argument without guessing other ABI sources.
if ($FfmpegSource) {
    if ($FfmpegSources.ContainsKey('arm64-v8a')) { throw 'Specify ARM FFmpeg source only once' }
    $FfmpegSources['arm64-v8a'] = $FfmpegSource
}
foreach ($abi in $FfmpegSources.Keys) {
    if ($abi -notin $Abis) { throw "FFmpeg source supplied for unrequested ABI: $abi" }
}
function Assert-AndroidElf([string]$Path, [string]$Abi) {
    $stream = [IO.File]::OpenRead($Path)
    try {
        $header = New-Object byte[] 20
        if ($stream.Read($header, 0, 20) -ne 20 -or $header[0] -ne 127 -or
            $header[1] -ne 69 -or $header[2] -ne 76 -or $header[3] -ne 70 -or
            $header[4] -ne 2 -or $header[5] -ne 1 -or
            [BitConverter]::ToUInt16($header, 18) -ne $machines[$Abi]) {
            throw "Not an ELF64 $Abi library: $Path"
        }
    } finally { $stream.Dispose() }
}
foreach ($required in @((Join-Path $JdkHome 'bin/java.exe'), $AndroidSdk, $GradleBin)) {
    if (-not (Test-Path -LiteralPath $required)) { throw "Missing build input: $required" }
}
$env:JAVA_HOME = $JdkHome
$env:ANDROID_HOME = $AndroidSdk
$movieGenerated = Join-Path $PSScriptRoot 'app/build/generated/advhdMovie'
$movieAssets = Join-Path $movieGenerated 'assets'
Push-Location $workspace
try {
    # Validate every requested movie ABI before any compilation or APK packaging.
    foreach ($abi in $Abis) {
        $linker = Join-Path $llvm "$($targets[$abi])26-clang.cmd"
        if (-not (Test-Path -LiteralPath $linker)) { throw "Missing NDK linker: $linker" }
        if (-not $FfmpegSources.ContainsKey($abi)) { throw "Missing FFmpeg source mapping for $abi; supply -FfmpegSources (or -FfmpegSource for ARM64)" }
        $source = (Resolve-Path -LiteralPath $FfmpegSources[$abi]).Path
        $FfmpegSources[$abi] = $source
        foreach ($name in $libraries) { Assert-AndroidElf (Join-Path $source "lib$name/lib$name.so") $abi }
        foreach ($name in @('COPYING.LGPLv2.1', 'RELEASE')) {
            if (-not (Test-Path -LiteralPath (Join-Path $source $name))) { throw "Missing FFmpeg input: $source/$name" }
        }
    }
    foreach ($abi in $Abis) {
        $target = $targets[$abi]
        $linker = Join-Path $llvm "${target}26-clang.cmd"
        Set-Item "Env:CARGO_TARGET_$($target.Replace('-', '_').ToUpperInvariant())_LINKER" $linker
        Set-Item "Env:CC_$($target.Replace('-', '_'))" $linker
        Set-Item "Env:AR_$($target.Replace('-', '_'))" (Join-Path $llvm 'llvm-ar.exe')
        cargo build --locked -p advhd-android-probe --target $target --release
        if ($LASTEXITCODE -ne 0) { throw "Rust $abi build failed" }
        $rustLibrary = Join-Path $workspace "target/$target/release/libadvhd_android_probe.so"
        Assert-AndroidElf $rustLibrary $abi
        $jniDirectory = Join-Path $PSScriptRoot "app/src/main/jniLibs/$abi"
        New-Item -ItemType Directory -Force -Path $jniDirectory | Out-Null
        Copy-Item -LiteralPath $rustLibrary -Destination $jniDirectory
        $source = $FfmpegSources[$abi]
        $movieJni = Join-Path $movieGenerated "jniLibs/$abi"
        New-Item -ItemType Directory -Force -Path $movieJni, $movieAssets | Out-Null
        Copy-Item -LiteralPath (Join-Path $source 'COPYING.LGPLv2.1') -Destination (Join-Path $movieAssets "FFmpeg-$abi-LGPLv2.1.txt")
        Copy-Item -LiteralPath (Join-Path $source 'COPYING.LGPLv2.1') -Destination (Join-Path $movieAssets 'FFmpeg-LGPLv2.1.txt')
        $version = (Get-Content -LiteralPath (Join-Path $source 'RELEASE') -Raw).Trim()
        "FFmpeg $version (LGPL 2.1 or later), ABI $abi. Source: https://ffmpeg.org/releases/ffmpeg-$version.tar.xz" |
            Set-Content -LiteralPath (Join-Path $movieAssets "FFmpeg-$abi-NOTICE.txt") -Encoding utf8
        Copy-Item -LiteralPath (Join-Path $movieAssets "FFmpeg-$abi-NOTICE.txt") -Destination (Join-Path $movieAssets 'FFmpeg-NOTICE.txt')
        $searchPaths = @()
        foreach ($name in $libraries) {
            $dir = Join-Path $source "lib$name"
            Copy-Item -LiteralPath (Join-Path $dir "lib$name.so") -Destination $movieJni
            $searchPaths += "-L$dir"
        }
        $linked = $libraries | ForEach-Object { "-l$_" }
        & (Join-Path $llvm 'clang.exe') "--target=${target}26" -shared -O2 -Wall -Wextra -Werror "-I$source" (Join-Path $PSScriptRoot 'movie/decoder.c') @searchPaths @linked -o (Join-Path $movieJni 'libadvhd_movie.so')
        if ($LASTEXITCODE -ne 0) { throw "Android $abi movie decoder build failed" }
        Assert-AndroidElf (Join-Path $movieJni 'libadvhd_movie.so') $abi
    }
    python (Join-Path $PSScriptRoot 'collect_notices.py')
    if ($LASTEXITCODE -ne 0) { throw 'Dependency notice collection failed' }
    & $GradleBin -p $PSScriptRoot assembleDebug --console=plain --max-workers=2 '-PadvhdMovie=true' "-PadvhdAbis=$($Abis -join ',')"
    if ($LASTEXITCODE -ne 0) { throw 'Android APK build failed' }
    Write-Output (Join-Path $PSScriptRoot 'app/build/outputs/apk/debug/app-debug.apk')
} finally { Pop-Location }
