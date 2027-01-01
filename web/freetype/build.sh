#!/usr/bin/env bash
# freetype.mjs і freetype.wasm для вебзбірки: та сама версія FreeType, що й у freetype-py. Потрібен emscripten.
#
#   web/freetype/build.sh <тека freetype> <куди>
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2"
src=$1/src
sources=(autofit/autofit base/ftbase base/ftbbox base/ftbitmap base/ftdebug base/ftglyph base/ftinit base/ftmm base/ftsystem cff/cff
    psaux/psaux pshinter/pshinter psnames/psmodule raster/raster sfnt/sfnt smooth/smooth truetype/truetype gzip/ftgzip)
cat >"$2/ftmodule.h" <<'H'
FT_USE_MODULE( FT_Module_Class, autofit_module_class )
FT_USE_MODULE( FT_Driver_ClassRec, tt_driver_class )
FT_USE_MODULE( FT_Driver_ClassRec, cff_driver_class )
FT_USE_MODULE( FT_Module_Class, psaux_module_class )
FT_USE_MODULE( FT_Module_Class, psnames_module_class )
FT_USE_MODULE( FT_Module_Class, pshinter_module_class )
FT_USE_MODULE( FT_Module_Class, sfnt_module_class )
FT_USE_MODULE( FT_Renderer_Class, ft_raster1_renderer_class )
FT_USE_MODULE( FT_Renderer_Class, ft_smooth_renderer_class )
H
emcc -Oz -DFT2_BUILD_LIBRARY "-DFT_CONFIG_MODULES_H=\"$(realpath "$2")/ftmodule.h\"" -I"$1/include" \
    $(printf "$src/%s.c " "${sources[@]}") "$here/shim.c" -o "$2/freetype.mjs" \
    -s MODULARIZE=1 -s EXPORT_ES6=1 -s ALLOW_MEMORY_GROWTH=1 -s ENVIRONMENT=web,worker -s FILESYSTEM=0 \
    -s EXPORTED_FUNCTIONS=_malloc,_free
rm "$2/ftmodule.h"
