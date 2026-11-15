#!/usr/bin/env bash
set -euo pipefail

source_tree=$1
ndk=$2
abi=${3:-arm64-v8a}
jobs=${4:-6}
case "$abi" in
    arm64-v8a) arch=aarch64; target=aarch64-linux-android24 ;;
    x86_64) arch=x86_64; target=x86_64-linux-android26 ;;
    *) printf 'Unsupported Android ABI: %s\n' "$abi" >&2; exit 2 ;;
esac
llvm="$ndk/toolchains/llvm/prebuilt/windows-x86_64/bin"
cd "$source_tree"

./configure --target-os=android --arch="$arch" --enable-cross-compile \
    --ln_s="${FFMPEG_LN_S:-ln -s -f}" \
    --cc="$llvm/clang.exe" --host-cc="$llvm/clang.exe --target=$target" \
    --ar="$llvm/llvm-ar.exe" --nm="$llvm/llvm-nm.exe" \
    --ranlib="$llvm/llvm-ranlib.exe" --strip="$llvm/llvm-strip.exe" \
    --extra-cflags="--target=$target" \
    --extra-ldflags="--target=$target" \
    --disable-autodetect --disable-everything --disable-programs --disable-doc --disable-network \
    --disable-avdevice --disable-avfilter --disable-asm \
    --enable-shared --disable-static --enable-demuxer=asf --enable-decoder=wmv3,wmapro --enable-protocol=file

"$ndk/prebuilt/windows-x86_64/bin/make.exe" -j"$jobs"
