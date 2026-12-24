#!/bin/bash
set -euo pipefail

root=$(dirname "$(dirname "$(realpath "$0")")")
source=$root/build/pvz-x64
build=$root/build/pvz-native
revision=dd39b2cdf997c94d8e578cd59c2de88eb4689f87
data=${GTC_PVZ_DATA:-"$HOME/Descargas/PlantsVsZombies-decompilation-master (1)/PlantsVsZombies-decompilation-master/SexyAppFramework/DebugVS2005"}
dest=${1:?usage: bash tools/build-pvz.sh DEST}

if [ ! -r "$data/main.pak" ] || [ ! -r "$data/properties/resources.xml" ]; then
    printf 'PvZ: faltan main.pak o properties/resources.xml en %s (GTC_PVZ_DATA)\n' "$data" >&2
    exit 1
fi

if [ ! -e "$source/.git" ]; then
    git init -q "$source"
    git -C "$source" fetch --depth 1 https://github.com/NecipFG/PvZ-x64.git "$revision"
    git -C "$source" switch --detach "$revision"
fi
if [ "$(git -C "$source" rev-parse HEAD)" != "$revision" ]; then
    printf 'PvZ: revisión inesperada en %s\n' "$source" >&2
    exit 1
fi

patch_file=$root/tools/pvz-linux.patch
if git -C "$source" apply --check "$patch_file" 2>/dev/null; then
    git -C "$source" apply "$patch_file"
else
    git -C "$source" apply --reverse --check "$patch_file"
fi
if ! cmp -s "$root/tools/pvz-controller.h" "$source/gtc-controller.h"; then
    install -m 0644 "$root/tools/pvz-controller.h" "$source/gtc-controller.h"
fi
cmake -S "$source" -B "$build" -G Ninja -DCMAKE_BUILD_TYPE=Release -DPVZ_ENABLE_WARNINGS=OFF
cmake --build "$build" --parallel "${GTC_PVZ_JOBS:-4}"

bass=$root/build/pvz-bass/bass24-linux.zip
if [ ! -s "$bass" ]; then
    mkdir -p "$(dirname "$bass")"
    curl --fail --location --silent --show-error --retry 2 \
        https://www.un4seen.com/files/bass24-linux.zip -o "$bass.part"
    mv -- "$bass.part" "$bass"
fi
install -Dm755 "$build/PvZ-Linux" "$dest/PvZ-Linux"
unzip -p "$bass" libs/x86_64/libbass.so > "$dest/libbass.so"
unzip -p "$bass" bass.txt > "$dest/BASS.txt"
cp -a "$data/main.pak" "$dest/"
for folder in compiled data images ogg particles properties reanim sounds; do
    if [ -d "$data/$folder" ]; then
        cp -a "$data/$folder" "$dest/"
    fi
done
