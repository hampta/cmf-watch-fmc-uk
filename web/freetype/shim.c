// Рівно те з FreeType, що потрібно src/glyphs.py і src/typeface.py. Прапорці й розміри такі самі, як у freetype-py.
#include <emscripten.h>
#include <ft2build.h>
#include FT_FREETYPE_H
#include FT_MULTIPLE_MASTERS_H

static FT_Library library;

EMSCRIPTEN_KEEPALIVE FT_Face open_face(const unsigned char *data, int size) {
    FT_Face face;
    if (!library && FT_Init_FreeType(&library)) return 0;
    return FT_New_Memory_Face(library, data, size, 0, &face) ? 0 : face;
}

EMSCRIPTEN_KEEPALIVE int char_index(FT_Face face, unsigned code) { return FT_Get_Char_Index(face, code); }
EMSCRIPTEN_KEEPALIVE int pixel_sizes(FT_Face face, int w, int h) { return FT_Set_Pixel_Sizes(face, w, h); }
EMSCRIPTEN_KEEPALIVE int char_size(FT_Face face, int size) { return FT_Set_Char_Size(face, size, 0, 72, 72); }

// Вісь wght: {найменше, звичайне, найбільше}. 0, якщо шрифт не змінний.
EMSCRIPTEN_KEEPALIVE int weight_axis(FT_Face face, int *out) {
    FT_MM_Var *var;
    int found = 0;
    if (FT_Get_MM_Var(face, &var)) return 0;
    for (unsigned i = 0; i < var->num_axis; i++) {
        if (var->axis[i].tag == FT_MAKE_TAG('w', 'g', 'h', 't')) {
            out[0] = var->axis[i].minimum >> 16, out[1] = var->axis[i].def >> 16, out[2] = var->axis[i].maximum >> 16;
            found = 1;
        }
    }
    FT_Done_MM_Var(library, var);
    return found;
}

// Решта осей лишається звичайною.
EMSCRIPTEN_KEEPALIVE int set_weight(FT_Face face, int weight) {
    FT_MM_Var *var;
    FT_Fixed coords[16];
    if (FT_Get_MM_Var(face, &var)) return 1;
    unsigned n = var->num_axis < 16 ? var->num_axis : 16;
    for (unsigned i = 0; i < n; i++)
        coords[i] = var->axis[i].tag == FT_MAKE_TAG('w', 'g', 'h', 't') ? (FT_Fixed)weight << 16 : var->axis[i].def;
    FT_Done_MM_Var(library, var);
    return FT_Set_Var_Design_Coordinates(face, n, coords);
}

// out: ширина, висота, крок рядка, зліва, згори, linearHoriAdvance, horiBearingY, адреса пікселів
EMSCRIPTEN_KEEPALIVE int load_char(FT_Face face, unsigned code, int flags, int *out) {
    int error = FT_Load_Char(face, code, flags);
    if (error) return error;
    FT_GlyphSlot slot = face->glyph;
    out[0] = slot->bitmap.width, out[1] = slot->bitmap.rows, out[2] = slot->bitmap.pitch;
    out[3] = slot->bitmap_left, out[4] = slot->bitmap_top, out[5] = slot->linearHoriAdvance;
    out[6] = slot->metrics.horiBearingY, out[7] = (int)slot->bitmap.buffer;
    return 0;
}
