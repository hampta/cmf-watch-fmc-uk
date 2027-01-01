#!/usr/bin/env bash
# Збирає dist/fmc-ukr.bin зі стокового образу:
#
#   ./build.sh JX402_V1.0.0.73.bin          текст шрифтом Inter, як у стоковій
#   ./build.sh JX402_V1.0.0.73.bin mono     моноширинні Iosevka та JetBrains Mono
#   ./build.sh --site                       dist/site: вебзбірка (web/), стоковий образ не потрібен
#
# Потрібні git, rustup, uv, llvm (llvm-objcopy, llvm-nm), fontconfig і шрифт Inter 4.0 (у Debian та Ubuntu fonts-inter).
set -euo pipefail

STOCK_SHA256=30903fc8ce6db4f8860bb554366635db3d2bcbb2d43827b3b50fbbac22b59353
SDK_COMMIT=993f4cd8e26f2e9d7567f2757618b8261425c74c     # cmf-watch-sdk, тег stub-v54
LOADER_VERSION=10 # версія App Loader у stub-v54: годинник ставить його, коли свого немає або він старіший
FONTS_COMMIT=d50d12f162efc7bde4ce60f64b03949c56c9f317   # google/fonts
TWEMOJI_COMMIT=b6b55fef1e8636b540a6d016a4729ca8cdf2e60b # twemoji, тег v17.0.3

if [ $# -lt 1 ] || [ $# -gt 2 ] || [ "${2:-mono}" != mono ]; then
    echo "Використання: ./build.sh JX402_V1.0.0.73.bin [mono] або ./build.sh --site" >&2
    exit 2
fi
root=$(cd "$(dirname "$0")" && pwd)
work=$root/.build
sdk=$work/sdk

if [ "$1" != --site ]; then
    stock=$(realpath "$1")
    if ! echo "$STOCK_SHA256  $stock" | sha256sum --check --status; then
        echo "$1: це не стоковий образ JX402 1.0.0.73" >&2
        exit 1
    fi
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
    git -C "$folder" clean -qfd
}

# font <файл> <шлях у google/fonts> <sha256>
font() {
    mkdir -p "$work/fonts"
    if ! echo "$3  $work/fonts/$1" | sha256sum --check --status 2>/dev/null; then
        curl -fsSL -o "$work/fonts/$1" "https://raw.githubusercontent.com/google/fonts/$FONTS_COMMIT/ofl/$2"
        echo "$3  $work/fonts/$1" | sha256sum --check --quiet
    fi
}

# python у середовищі cmf-watch-sdk
python() {
    (cd "$sdk" && uv run --locked --with pillow --with freetype-py --with numpy python "$@")
}

# compile <пакунок>: коли LLVM бракує регістрів, rustc 1.97 мовчить і видає зіпсований код, тож перевіряємо самі
compile() {
    local log=$work/$1.log
    if ! (cd "$sdk/fw" && cargo rustc --release -p "$1" --bin "$1" -- -C llvm-args=-print-after=virtregrewriter) 2>"$log"; then
        grep -A12 '^error' "$log" >&2
        exit 1
    fi
    if grep -B9999 FailedRegAlloc "$log" | grep '^# Machine code for function' | tail -n 1; then
        echo "$1: цій функції бракує регістрів, розбийте її на менші" >&2
        rm "$sdk/fw/target/thumbv7em-none-eabi/release/$1" # щоб наступного разу перевірка повторилася
        exit 1
    fi
}

mkdir -p "$work" "$root/dist"
export GIT_LFS_SKIP_SMUDGE=1 TWEMOJI=$work/twemoji PYTHONPATH=$root/src
fetch sdk https://github.com/cmf-tech-community/cmf-watch-sdk $SDK_COMMIT
fetch twemoji https://github.com/jdecked/twemoji $TWEMOJI_COMMIT

# FMC з нашими змінами
git -C "$sdk" apply "$root/patches/cmf-watch-sdk-stub-v54.patch"
mkdir -p "$sdk/firmwares/fmcuk"
cp -r "$root/firmware/fmcuk/." "$sdk/firmwares/fmcuk/"
python "$root/src/panel_fonts.py" "$sdk/fw/wp2-stub/src" "$sdk/firmwares/fmcuk/wp2-stub/src"
compile fmcuk-wp2-stub
compile wp2-loader

# App Loader пакується так само, як у scripts/build-fw
loader=$sdk/fw/target/thumbv7em-none-eabi/release/wp2-loader
llvm-objcopy -O binary --set-section-flags .data=alloc,load,contents "$loader" "$work/loader.bin"
rm -f "$work/loader.wp2app"
(cd "$sdk" && uv run --locked wp2apps pack "$work/loader.bin" --elf "$loader" --kind loader --name loader \
    --version $LOADER_VERSION --output "$work/loader.wp2app")

if [ ! -f "$work/emoji.rom" ] || [ -n "$(find "$root"/src/emoji_*.py -newer "$work/emoji.rom")" ]; then
    python "$root/src/emoji_rom.py" "$work/emoji.rom" # близько хвилини
fi
python "$root/src/kit.py" "$sdk/fw/target/thumbv7em-none-eabi/release/fmcuk-wp2-stub" "$work"

if [ "$1" = --site ]; then
    "$root/web/build.sh" "$work" "$sdk" "$root/dist/site"
    exit
fi

fonts=()
if [ "${2:-}" = mono ]; then
    font IosevkaCharonMono-Light.ttf iosevkacharonmono/IosevkaCharonMono-Light.ttf \
        f9cc555e90c24e971b0d2e21847c676dabe674caedff3b49d30551a8345867ba
    font IosevkaCharonMono-Regular.ttf iosevkacharonmono/IosevkaCharonMono-Regular.ttf \
        ae87c9bc7baae0a18e78cbe498d967865c251cae20fffa0c34e5937ce118f845
    font IosevkaCharonMono-Medium.ttf iosevkacharonmono/IosevkaCharonMono-Medium.ttf \
        ec463b2041e58656fc26911a4d0cd42eca766cf4dd35023e33e643b80e0f8bbc
    font JetBrainsMono.ttf jetbrainsmono/JetBrainsMono%5Bwght%5D.ttf \
        48715a42ec242c21e9f02692891e147d022299a52e48d5e413e1a942193ffeda
    fonts=(--fonts "$work/fonts")
fi
name=fmc-ukr${2:+-$2}.bin
python "$root/src/build.py" "$work" "$stock" "$root/dist/$name" "${fonts[@]}"
(cd "$root/dist" && sha256sum "$name")
