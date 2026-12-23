#!/bin/sh
set -e
cd "$(dirname "$0")"
SDK=$(xcrun --show-sdk-path)
H="$SDK/System/Library/Frameworks/Kernel.framework/Headers"
if [ -e build/GenozAegis.kext ]; then
    rm -rf build/GenozAegis.kext 2>/dev/null || mv build/GenozAegis.kext build/GenozAegis.kext.old.$$
fi
mkdir -p build/GenozAegis.kext/Contents/MacOS
CFLAGS="-arch arm64e -mkernel -fapple-kext -nostdinc -fno-builtin -DKERNEL -isystem $H -I src"
clang $CFLAGS -isystem "$H/IOKit" -c src/GenozAegis.cpp -o build/GenozAegis.o || clang $CFLAGS -c src/GenozAegis.cpp -o build/GenozAegis.o
ld -arch arm64e -kext -o build/GenozAegis.kext/Contents/MacOS/GenozAegis build/GenozAegis.o
cp GenozAegis.kext/Contents/Info.plist build/GenozAegis.kext/Contents/Info.plist
