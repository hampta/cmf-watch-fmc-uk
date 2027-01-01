#!/usr/bin/env bash
# Складає сайт вебзбірки. Викликає ../build.sh --site, коли код FMC уже зібрано.
#
#   web/build.sh <.build> <cmf-watch-sdk> <куди>
set -euo pipefail
PYODIDE=314.0.8
PYODIDE_SHA512=$(cat "$(dirname "$0")/pyodide.sha512")
FREETYPE_COMMIT=920c5502cc3ddda88f6c7d85ee834ac611bb11cc # VER-2-13-2, як у freetype-py
FONTS_COMMIT=d50d12f162efc7bde4ce60f64b03949c56c9f317    # google/fonts
work=$1 sdk=$2 site=$3
web=$(cd "$(dirname "$0")" && pwd)

rm -rf "$site"
mkdir -p "$site/kit" "$site/emoji" "$site/fonts" "$site/pyodide" "$work/web-fonts"
cp -r "$web"/{index.html,style.css,worker.js,js} "$site/"
cp "$work"/{stub.bin,kit.json,emoji.rom,loader.wp2app} "$site/kit/"
for code in $(grep -m1 '^const EMOJI' "$web/js/watch.js" | grep -oE '[0-9a-f]{4,5}(-[0-9a-f]+)*'); do
    cp "$work/twemoji/assets/72x72/$code.png" "$site/emoji/"
done

if [ ! -f "$work/pyodide-$PYODIDE.tgz" ]; then
    curl -fsSL -o "$work/pyodide-$PYODIDE.tgz" "https://registry.npmjs.org/pyodide/-/pyodide-$PYODIDE.tgz"
fi
echo "$PYODIDE_SHA512  $work/pyodide-$PYODIDE.tgz" | sha512sum --check --quiet
tar -xzf "$work/pyodide-$PYODIDE.tgz" -C "$site/pyodide" --strip-components=1 \
    package/{pyodide.mjs,pyodide.asm.mjs,pyodide.asm.wasm,python_stdlib.zip,pyodide-lock.json}

if [ ! -f "$work/freetype-web/freetype.wasm" ]; then
    if [ ! -d "$work/freetype-src/.git" ]; then
        git init -q "$work/freetype-src"
        git -C "$work/freetype-src" remote add origin https://github.com/freetype/freetype
    fi
    git -C "$work/freetype-src" fetch -q --depth 1 origin $FREETYPE_COMMIT
    git -C "$work/freetype-src" checkout -qf FETCH_HEAD
    "$web/freetype/build.sh" "$work/freetype-src" "$work/freetype-web"
fi
cp -r "$work/freetype-web" "$site/freetype"

python3 "$web/assemble.py" "$web" "$sdk" "$site" "$work/web-fonts" "$FONTS_COMMIT"
du -sh "$site" | cut -f1
