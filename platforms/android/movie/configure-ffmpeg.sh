#!/usr/bin/env bash
set -euo pipefail

source_tree=$1
ndk=$2
llvm="$ndk/toolchains/llvm/prebuilt/windows-x86_64/bin"
cd "$source_tree"

./configure --target-os=android --arch=aarch64 --enable-cross-compile \
    --cc="$llvm/clang.exe" --host-cc="$llvm/clang.exe --target=aarch64-linux-android24" \
    --ar="$llvm/llvm-ar.exe" --nm="$llvm/llvm-nm.exe" \
    --ranlib="$llvm/llvm-ranlib.exe" --strip="$llvm/llvm-strip.exe" \
    --extra-cflags=--target=aarch64-linux-android24 \
    --extra-ldflags=--target=aarch64-linux-android24 \
    --disable-autodetect --disable-everything --disable-programs --disable-doc --disable-network \
    --disable-avdevice --disable-avfilter --disable-asm \
    --enable-shared --disable-static --enable-demuxer=asf --enable-decoder=wmv3,wmapro --enable-protocol=file

"$ndk/prebuilt/windows-x86_64/bin/make.exe" -j6
