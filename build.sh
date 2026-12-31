#!/usr/bin/env bash
# Збирає dist/fmc-ukr.bin зі стокового образу:
#
#   ./build.sh JX402_V1.0.0.73.bin
#
# Потрібні git, rustup, uv, llvm (llvm-objcopy, llvm-nm), fontconfig і шрифт Inter 4.0 (у Debian та Ubuntu fonts-inter).
set -euo pipefail

STOCK_SHA256=30903fc8ce6db4f8860bb554366635db3d2bcbb2d43827b3b50fbbac22b59353
SDK_COMMIT=993f4cd8e26f2e9d7567f2757618b8261425c74c     # cmf-watch-sdk, тег stub-v54
TWEMOJI_COMMIT=b6b55fef1e8636b540a6d016a4729ca8cdf2e60b # twemoji, тег v17.0.3

if [ $# -ne 1 ]; then
    echo "Використання: ./build.sh JX402_V1.0.0.73.bin" >&2
    exit 2
fi
stock=$(realpath "$1")
root=$(cd "$(dirname "$0")" && pwd)
work=$root/.build
sdk=$work/sdk

if ! echo "$STOCK_SHA256  $stock" | sha256sum --check --status; then
    echo "$1: це не стоковий образ JX402 1.0.0.73" >&2
    exit 1
fi

# fetch <тека> <адреса> <коміт>: рівно цей коміт, без історії
fetch() {
    local folder=$work/$1
    if [ ! -d "$folder/.git" ]; then
        git init -q "$folder"
        git -C "$folder" remote add origin "$2"
    fi
    if ! git -C "$folder" cat-file -e "$3^{commit}" 2>/dev/null; then
        git -C "$folder" fetch -q --depth 1 origin "$3"
    fi
    git -C "$folder" checkout -qf "$3"
}

# python у середовищі cmf-watch-sdk
python() {
    (cd "$sdk" && uv run --locked --with pillow --with freetype-py --with numpy python "$@")
}

mkdir -p "$work" "$root/dist"
export GIT_LFS_SKIP_SMUDGE=1
fetch sdk https://github.com/cmf-tech-community/cmf-watch-sdk $SDK_COMMIT
fetch twemoji https://github.com/jdecked/twemoji $TWEMOJI_COMMIT

# FMC з нашими змінами
git -C "$sdk" apply "$root/patches/cmf-watch-sdk-stub-v54.patch"
mkdir -p "$sdk/firmwares/fmcuk"
cp -r "$root/firmware/fmcuk/." "$sdk/firmwares/fmcuk/"
(cd "$sdk/fw" && cargo build --release -p fmcuk-wp2-stub)

# wp2apps шукає стоковий образ у теці cmf-watch-utils
export CMF_WATCH_UTILS=$work/utils TWEMOJI=$work/twemoji PYTHONPATH=$root/src
mkdir -p "$CMF_WATCH_UTILS/dumps/binaries/firmware"
cp "$stock" "$CMF_WATCH_UTILS/dumps/binaries/firmware/JX402_V1.0.0.73.bin"

if [ ! -f "$work/emoji.rom" ] || [ -n "$(find "$root"/src/emoji_*.py -newer "$work/emoji.rom")" ]; then
    python "$root/src/emoji_rom.py" "$work/emoji.rom" # близько хвилини
fi
python "$root/src/build.py" "$work"
mv "$work/fmc-ukr.bin" "$root/dist/fmc-ukr.bin"
(cd "$root/dist" && sha256sum fmc-ukr.bin)
