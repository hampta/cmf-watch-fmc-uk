//! Сповіщення на круглому екрані: вікно нового повідомлення і список (екран 22).
//!
//! Повідомлення зібрані за людьми. Список крутиться барабаном: той, хто посередині, великий, сусіди менші й сіріші.
//! Дотик відкриває все, що людина написала: вгорі ім'я, внизу «Прочитано», між ними гортаються повідомлення. Вікно
//! нового повідомлення виглядає так само. Смуги тягнуться від краю до краю, їх малює wp2_core::dial на полотні під
//! текстом. Самі повідомлення зберігає стокова прошивка, тут лише вигляд.

use core::ffi::c_void;
use core::mem::{size_of, transmute};
use wp2_core::air_alert::{self, Alert};
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::dial::{self, grey, mix, place, Kind, Part, Talk, ALL, MAX_ENTRIES, PARTS, PITCH, SIDE, UNIT, VIEW};
use wp2_core::layout::stub_ram;
use wp2_core::load::sync_psram;
use wp2_stub::accent::system;
use wp2_stub::emoji::wp2_txt_next;
use wp2_stub::font::{TEXT24, TEXT28};
use wp2_stub::shade::*;
use wp2_stub::stock::*;
use wp2_stub::uk::{self, part_on, PART_ALERT, PART_OTP};

use crate::history;

const BOX: u32 = 0x105;

// екран: повідомлення view_manager
const DEFOCUS: u32 = 8;
const KEY: u32 = 13;
const KEY_BACK: u32 = 0x71; // молодші 16 бітів
// вікно: події msgbox
const CREATE: u32 = 0x19;
const GONE: [u32; 2] = [0x1A, 0x1B];
const REFRESH: u32 = 0x1C;
/// lv_obj_t: власна пам'ять вікна, після створення з нулів
const USER_DATA: usize = 0x10;
/// lv_obj_t: x1 і y1
const LEFT: usize = 0x14;
const TOP: usize = 0x18;

const MSGBOX_CLOSE: usize = 0x101B_9EF7;
const CONTACT: usize = 0x101A_E9EB; // (номер, ім'я[32]) -> чи є в контактах
const GESTURES: usize = 0x1018_2239; // які жести екрана дозволені, біти 1..=4: униз, угору, ліворуч, праворуч
const ALL_GESTURES: u32 = 0x1E;
const ONLY_BACK: u32 = 0x10;

// текст разом з емодзі стокова прошивка малює в картинку
const TEXT_CREATE: usize = 0x1005_B579;
const TEXT_SET: usize = 0x1005_B63D;
const TEXT_EMOJI: usize = 0x1005_B59D;
const EMOJI_FONT: usize = 0x1018_5A39; // (шрифт, файл емодзі)
const GLYPH_ID: usize = 0x1018_32F1; // (кеш, таблиця: два слова, код) -> номер символу або 0
const UPDATE_LAYOUT: usize = 0x1012_A849;
const SCROLL_DIR: usize = 0x101C_6475;
const CONTENT: i32 = 0x2000_07D1;

const VERTICAL: u32 = 12;
const SCROLLABLE: u32 = 1 << 4;
const CLICKABLE: u32 = 1 << 1;
const HIDDEN: u32 = 1;
// події LVGL
const PRESS: u32 = 1;
const PRESS_LOST: u32 = 3;
const CLICKED: u32 = 7;
const RELEASE: u32 = 8;
const SCROLL_END: u32 = 10;
const SCROLL: u32 = 11;
const CROWN: u32 = 0x2D;
/// lv_timer_t: дані власника
const TIMER_USER_DATA: usize = 12;

const W: i32 = SIDE as i32;
const MIDDLE: i32 = W / 2;
const WHITE: u32 = 0xFFFF;
const SOFT: u32 = 0xA534; // сусіди на барабані й годинник
const GREY: u32 = 0x738E;
const DISC: u32 = 0x39C7; // кружечок із літерою
const ALERT_DISC: u32 = 0xD0C4;
const CLEAR_DISC: u32 = 0x2528;
const SURFACE_V: i32 = 27; // графітова картка, #1B1B1D
const SURFACE_FAR: i32 = 16;
const RADIUS: i32 = 30;

const fn rgb565(r: u32, g: u32, b: u32) -> u16 {
    ((r >> 3) << 11 | (g >> 2) << 5 | (b >> 3)) as u16
}

/// Тривога в повідомленні `i`. Слова шукаються один раз, а не на кожен кадр.
fn entry_alert(s: &mut State, i: usize) -> Option<Alert> {
    if !part_on(PART_ALERT) {
        return None;
    }
    if s.alerts[i].is_none() {
        let e = &list()[i];
        s.alerts[i] = Some(air_alert::read_filtered(
            dial::title(e),
            dial::body(e),
            uk::alert_channels(),
            uk::alert_city(),
        ));
    }
    s.alerts[i].flatten()
}

fn band_color(alert: Option<Alert>, near: i32) -> u16 {
    match alert {
        Some(Alert::Ballistic | Alert::Raid | Alert::Threat) => {
            if near > UNIT / 2 { rgb565(0x4A, 0x10, 0x14) } else { rgb565(0x2A, 0x09, 0x0C) }
        }
        Some(Alert::Clear) => {
            if near > UNIT / 2 { rgb565(0x10, 0x3A, 0x1E) } else { rgb565(0x09, 0x22, 0x11) }
        }
        None => grey(mix(SURFACE_FAR, SURFACE_V, near)),
    }
}

fn disc_color(alert: Option<Alert>) -> u32 {
    match alert {
        Some(Alert::Ballistic | Alert::Raid | Alert::Threat) => ALERT_DISC,
        Some(Alert::Clear) => CLEAR_DISC,
        None => DISC,
    }
}

macro_rules! call {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}

fn list() -> &'static [dial::Entry] {
    history::list()
}

// --- шрифти -------------------------------------------------------------------

/// lv_font_t; висота рядка в +8
type FontFile = [u32; 8];
const NAME: usize = 0;
const BODY: usize = 1;
const SMALL: usize = 2;
/// має всі письма, зате грубший: для повідомлень із символами, яких немає в перших трьох
const WIDE: usize = 3;
const FILES: [(&core::ffi::CStr, u32); 4] = [
    (c"/NAND:A/font28m.font", LINE as u32),
    (c"/NAND:A/font32m.font", 41),
    (c"/NAND:A/font24m.font", LINE as u32),
    (c"/NAND:C/sans32.font", 40),
];

fn open_font(font: &mut FontFile, (path, line): (&core::ffi::CStr, u32)) -> bool {
    if call!(LVGL_BITMAP_FONT_OPEN, fn(*mut u32, *const u8) -> i32)(font.as_mut_ptr(), path.as_ptr().cast()) != 0 {
        return false;
    }
    call!(EMOJI_FONT, fn(*mut u32, *const u8) -> i32)(font.as_mut_ptr(), c"/NAND:C/emoji28.font".as_ptr().cast());
    font[2] = line;
    true
}

// --- стан ---------------------------------------------------------------------

#[repr(C)]
struct ImageDsc {
    header: u32,
    size: u32,
    data: *mut u16,
}
const TRUE_COLOR: u32 = 4;

/// Рядок барабана. Їх п'ять, і кожен показує то одного співрозмовника, то іншого.
#[derive(Clone, Copy)]
struct Row {
    shows: i32,
    near: bool,
    visible: bool,
    badge_vis: bool,
    avatar_sz: i32,
    badge_sz: i32,
    cut_w: i32,
    cut_h: i32,
    /// скільки місця займає текст посередині барабана
    tall: i32,
    avatar: Obj,
    name: Obj,
    cut: Obj,
    words: Obj,
    badge: Obj,
    count: Obj,
}
/// рядок дрібного тексту
const LINE: i32 = 36;
/// емодзі трохи нижчі за рядок
const TAIL: i32 = 6;
const ROWS: usize = 5;
/// далі від середини видно лише край смуги: там ще хтось є
const EDGE: i32 = UNIT * 4 / 3;
const NO_ROW: Row = {
    let o = core::ptr::null_mut();
    Row {
        shows: -1,
        near: false,
        visible: true,
        badge_vis: true,
        avatar_sz: 0,
        badge_sz: 0,
        cut_w: 0,
        cut_h: 0,
        tall: 0,
        avatar: o,
        name: o,
        cut: o,
        words: o,
        badge: o,
        count: o,
    }
};

struct State {
    /// коли екран востаннє сховався, мс; 0, поки його видно
    left: u64,
    /// на кому зупинився барабан
    at: i32,
    turned: i32,
    last_y: i32,
    /// коли востаннє малювали полотно, мс
    last_draw: u64,
    /// чи пропустили кадр через обмеження частоти
    skipped: bool,
    /// 0 невідомо, 1 лише назад, 2 усі жести
    gestures_all: u8,
    /// рядки екрана зі смугами барабана
    bands: (i32, i32),
    root: Obj,
    canvas: Obj,
    page: Obj,
    scroller: Obj,
    clock: Obj,
    /// «Очистити все» над першим рядком барабана; перший дотик лише питає, чи точно
    sweep: Obj,
    asked: bool,
    timer: *mut u8,
    image: ImageDsc,
    fonts: [FontFile; FILES.len()],
    open: [bool; FILES.len()],
    /// що було у стоковому списку, коли малювали
    drawn: u32,
    /// чия розмова відкрита: номер найновішого повідомлення
    talk: Option<u8>,
    talk_title: [u8; 0x3C],
    talk_page: Option<Talk>,
    parts: [Part; PARTS],
    /// Тексти розмови: рамка, яка ховає зайві рядки, а в ній текст. Їх стільки, скільки смуг видно водночас, і вони
    /// переходять від смуги до смуги, тож пам'яті досить на будь-яку розмову.
    texts: [Obj; TEXTS],
    /// номер смуги, чий текст у рамці, від одиниці
    shows: [u8; TEXTS],
    /// дотик до кнопки ще триває
    pressed: bool,
    /// підтвердження на екрані, потім цей таймер його прибере
    done: *mut u8,
    /// `entry_alert` кожного повідомлення, коли його вже шукали
    alerts: [Option<Option<Alert>>; MAX_ENTRIES],
    /// повідомлення відкритої розмови, розбиті на рядки, і їхні шрифти
    wrapped: [Option<(Text, u8)>; MAX_ENTRIES],
    /// чи текст у рамці білий
    white: [bool; TEXTS],
    text_h: [i32; TEXTS],
    people: [(u8, u8); MAX_ENTRIES],
    count: usize,
    rows: [Row; ROWS],
}

/// Де лежить стан екрана 22. Поле крапок Ember: у цій прошивці їх немає.
fn screen() -> &'static mut u32 {
    &mut stub_ram().dots_block
}

fn state() -> Option<&'static mut State> {
    unsafe { (*screen() as *mut State).as_mut() }
}

fn create(parent: Obj) -> Option<&'static mut State> {
    let pixels = SIDE * SIDE * 2;
    let s = alloc(size_of::<State>() as u32) as *mut State;
    let data = alloc(pixels as u32) as *mut u16;
    if s.is_null() || data.is_null() {
        free(s);
        free(data);
        return None;
    }
    unsafe { core::ptr::write_bytes(s as *mut u8, 0, size_of::<State>()) };
    let s = unsafe { &mut *s };
    (s.talk, s.talk_page) = (None, None);
    unsafe {
        (&raw mut s.alerts).write([None; MAX_ENTRIES]);
        // по одному: увесь масив не вміститься у стос
        let wrapped = (&raw mut s.wrapped).cast::<Option<(Text, u8)>>();
        (0..MAX_ENTRIES).for_each(|i| wrapped.add(i).write(None));
    }
    s.image = ImageDsc { header: TRUE_COLOR | (W as u32) << 10 | (W as u32) << 21, size: pixels as u32, data };
    for (i, file) in FILES.iter().enumerate().take(WIDE) {
        s.open[i] = open_font(&mut s.fonts[i], *file);
    }
    s.root = boxed(parent, W, W, 0, 0);
    s.canvas = call!(LV_IMG_CREATE, fn(Obj) -> Obj)(s.root);
    clear(s, ALL);
    call!(LV_IMG_SET_SRC, fn(Obj, *const ImageDsc))(s.canvas, &s.image);
    Some(s)
}

fn destroy(s: &mut State) {
    stop_clock(s);
    if !s.done.is_null() {
        call!(LV_TIMER_DEL, fn(*mut u8))(s.done);
    }
    call!(LV_OBJ_DEL, fn(Obj))(s.root);
    for (font, open) in s.fonts.iter_mut().zip(s.open) {
        if open {
            call!(LVGL_BITMAP_FONT_CLOSE, fn(*mut u32))(font.as_mut_ptr());
        }
    }
    free(s.image.data);
    free(s as *mut State);
}

// --- полотно ------------------------------------------------------------------

fn pixels(s: &mut State) -> &'static mut [u16] {
    unsafe { core::slice::from_raw_parts_mut(s.image.data, SIDE * SIDE) }
}

fn clear(s: &mut State, rows: (i32, i32)) {
    pixels(s)[rows.0 as usize * SIDE..rows.1 as usize * SIDE].fill(0);
}

/// Рядки полотна `rows` готові: показати. Решту екрана годинник не перемальовує.
fn flush(s: &mut State, rows: (i32, i32)) {
    let row = SIDE * 2;
    let from = unsafe { (s.image.data as *mut u8).add(rows.0 as usize * row) };
    sync_psram(from, (rows.1 - rows.0) as u32 * row as u32);
    call!(UPDATE_LAYOUT, fn(Obj))(s.canvas);
    let at = |offset: usize| unsafe { *(s.canvas.add(offset) as *const i32) };
    let area = [at(LEFT), at(TOP) + rows.0, at(LEFT) + W - 1, at(TOP) + rows.1 - 1];
    call!(LV_OBJ_INVALIDATE_AREA, fn(Obj, *const i32))(s.canvas, area.as_ptr());
}

// --- текст --------------------------------------------------------------------

fn move_to(o: Obj, x: i32, y: i32) {
    call!(LV_OBJ_SET_POS, fn(Obj, i32, i32))(o, x, y)
}

fn resize(o: Obj, w: i32, h: i32) {
    call!(LV_OBJ_SET_SIZE, fn(Obj, i32, i32))(o, w, h)
}

fn show(o: Obj, on: bool) {
    call!(if on { LV_OBJ_CLEAR_FLAG } else { LV_OBJ_ADD_FLAG }, fn(Obj, u32))(o, HIDDEN)
}

/// Текст лише з того, що годинник уміє намалювати.
struct Text {
    bytes: [u8; BUFFER],
    len: usize,
}
/// повідомлення разом із новими рядками
const BUFFER: usize = 0x100;

impl core::ops::Deref for Text {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

impl Text {
    const EMPTY: Text = Text { bytes: [0; BUFFER], len: 0 };

    /// Останній байт завжди нуль: текст читає і стоковий код.
    fn push(&mut self, letter: &[u8]) {
        if let Some(to) = self.bytes[..BUFFER - 1].get_mut(self.len..self.len + letter.len()) {
            to.copy_from_slice(letter);
            self.len += letter.len();
        }
    }

    /// Символи та їхні коди. Картинку з кількох кодів FMC віддає як один.
    fn letters(&self) -> impl Iterator<Item = (&[u8], u32)> {
        let mut at = 0u32;
        core::iter::from_fn(move || {
            let from = at as usize;
            if from >= self.len {
                return None;
            }
            let code = wp2_txt_next(self.bytes.as_ptr(), &mut at);
            let to = (at as usize).clamp(from + 1, self.len);
            at = to as u32;
            Some((&self.bytes[from..to], code))
        })
    }
}

/// Ширина символу у шрифті; `None`, якщо його там немає.
fn advance(font: &FontFile, code: u32) -> Option<i32> {
    // сам шрифт замість відсутньої літери мовчки віддає порожнє місце, тому спершу питаємо таблицю символів
    if code <= LAST_LETTER {
        let [file, cache] = unsafe { *(font[7] as *const [u32; 2]) };
        let table = unsafe { *((file + 0xAC) as *const [u32; 2]) };
        if call!(GLYPH_ID, fn(u32, u32, u32, u32) -> u32)(cache, table[0], table[1], code) == 0 {
            return None;
        }
    }
    let find: extern "C" fn(*const u32, *mut u32, u32, u32) -> bool = unsafe { transmute(font[0] as usize) };
    let mut glyph = [0u32; 8]; // lv_font_glyph_dsc_t: шрифт, ширина u16
    find(font.as_ptr(), glyph.as_mut_ptr(), code, 0).then_some(glyph[1] as i32 & 0xFFFF).filter(|&w| w > 0)
}
/// усе, що далі, стокова прошивка шукає у шрифті емодзі
const LAST_LETTER: u32 = 0x1F2FF;

fn load(s: &mut State, font: usize) -> bool {
    if !s.open[font] {
        s.open[font] = open_font(&mut s.fonts[font], FILES[font]);
    }
    s.open[font]
}

/// Прибирає те, чого не намалювати: керівні символи, зайві пробіли, літери, яких немає в жодному шрифті.
/// Повертає текст, обраний шрифт і чи валідний кеш ширин `widths` (коли не довелося перемикатися на WIDE чи підстановку).
#[inline(never)]
fn clean(s: &mut State, font: usize, text: &[u8], widths: &mut [u8; BUFFER]) -> (Text, usize, bool) {
    let mut raw = Text::EMPTY;
    raw.push(dial::whole(text));
    let (mut out, mut used) = (Text::EMPTY, if load(s, font) { font } else { WIDE });
    let mut wi = 0usize;
    let mut widths_valid = used == font;
    let mut space_w: Option<u8> = None;
    let mut gap: &[u8] = b"";
    for (letter, code) in raw.letters() {
        match dial::kind(code) {
            Kind::Nothing => {}
            Kind::Line => gap = b"\n",
            Kind::Space if gap.is_empty() => gap = b" ",
            Kind::Space => {}
            Kind::Seen => {
                let mut g_w = 0i32;
                if used == WIDE {
                    if !load(s, WIDE) || advance(&s.fonts[WIDE], code).is_none() {
                        continue;
                    }
                    widths_valid = false;
                } else {
                    match advance(&s.fonts[font], code) {
                        Some(w) => g_w = w,
                        None => {
                            if !load(s, WIDE) || advance(&s.fonts[WIDE], code).is_none() {
                                continue;
                            }
                            used = WIDE;
                            widths_valid = false;
                        }
                    }
                }
                if out.len > 0 && !gap.is_empty() {
                    let before = out.len;
                    out.push(gap);
                    if out.len > before && widths_valid && wi < BUFFER {
                        widths[wi] = if gap == b"\n" {
                            0
                        } else {
                            *space_w.get_or_insert_with(|| advance(&s.fonts[font], b' ' as u32).unwrap_or(0).min(255) as u8)
                        };
                        wi += 1;
                    }
                }
                gap = b"";
                let before = out.len;
                out.push(letter);
                if out.len > before && widths_valid && wi < BUFFER {
                    widths[wi] = g_w.clamp(0, 255) as u8;
                    wi += 1;
                }
            }
        }
    }
    if out.is_empty() {
        // буває, що телефон надсилає саму назву
        out.push(if font == NAME { "Без назви" } else { "Без тексту" }.as_bytes());
        widths_valid = false;
    }
    (out, used, widths_valid)
}

/// Розбиває текст на рядки завширшки `w`, не більше ніж `lines`.
#[inline(never)]
fn wrap(s: &State, font: usize, text: &Text, cached: Option<&[u8]>, w: i32, lines: usize) -> Text {
    let file = &s.fonts[font];
    let wide = |code: u32| if s.open[font] { advance(file, code).unwrap_or(0) } else { 24 };
    let mut out = Text::EMPTY;
    let mut ci = 0usize;
    let letters = text.letters().map(|(letter, code)| {
        let step = if code == 0x0A {
            0
        } else if let Some(&cw) = cached.and_then(|ws| ws.get(ci)) {
            i32::from(cw)
        } else {
            wide(code)
        };
        ci += 1;
        (letter, step)
    });
    out.len = dial::wrap(letters, wide('…' as u32), w, lines, &mut out.bytes[..BUFFER - 1]);
    out
}

/// Не більше ніж `lines` рядків завширшки `w`: що не вмістилося, заміняють три крапки. Повертає кількість рядків.
#[inline(never)]
fn say_lines(s: &mut State, o: Obj, font: usize, text: &[u8], w: i32, lines: usize) -> usize {
    let mut widths = [0u8; BUFFER];
    let (text, font, valid) = clean(s, font, text, &mut widths);
    let line = wrap(s, font, &text, valid.then_some(&widths[..]), w, lines);
    resize(o, w, if lines > 1 { CONTENT } else { LINE + TAIL });
    say(s, o, font, &line);
    line.iter().filter(|&&b| b == b'\n').count() + 1
}

/// Порожній напис завширшки `w`, далі його заповнює `say`.
#[inline(never)]
fn words(parent: Obj, w: i32, color: u32, centered: bool) -> Obj {
    let o = call!(TEXT_CREATE, fn(Obj) -> Obj)(parent);
    resize(o, w, CONTENT);
    style(o, LV_STYLE_TEXT_COLOR, color, 0);
    style(o, LV_STYLE_TEXT_ALIGN, if centered { 2 } else { 1 }, 0);
    call!(TEXT_EMOJI, fn(Obj, u32))(o, 1);
    o
}

#[inline(never)]
fn say(s: &mut State, o: Obj, font: usize, text: &[u8]) {
    if s.open[font] {
        style(o, LV_STYLE_TEXT_FONT, s.fonts[font].as_ptr() as u32, 0);
    }
    let mut z = [0u8; BUFFER];
    let n = text.len().min(z.len() - 1);
    z[..n].copy_from_slice(&text[..n]);
    call!(TEXT_SET, fn(Obj, *const u8))(o, z.as_ptr());
}

/// Ім'я з контактів, якщо повідомлення підписане номером, інакше сам підпис.
fn name(i: usize, out: &mut [u8; 0x3C]) -> usize {
    let entry = &list()[i];
    let title = dial::title(entry);
    if entry[1] == 0 {
        let mut found = [0u8; 0x40];
        if call!(CONTACT, fn(*const u8, *mut u8) -> u32)(entry[8..].as_ptr(), found.as_mut_ptr()) != 0 && found[0] != 0 {
            let n = found.iter().position(|&b| b == 0).unwrap_or(0).min(out.len());
            out[..n].copy_from_slice(&found[..n]);
            return n;
        }
    }
    let n = title.len().min(out.len());
    out[..n].copy_from_slice(&title[..n]);
    n
}

/// Кружечок із літерою; літера — його нащадок.
#[inline(never)]
fn avatar(parent: Obj, size: i32) -> Obj {
    let o = boxed(parent, size, size, CIRCLE, DISC);
    let letter = label(o, &TEXT28, b"\0");
    style(letter, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(letter, CENTER, 0, 0);
    o
}

/// Скільки непрочитаного: кружечок кольору акценту.
const CIRCLE: u32 = 0x7FFF; // LV_RADIUS_CIRCLE: коло за будь-якого розміру

#[inline(never)]
fn counter(parent: Obj) -> (Obj, Obj) {
    let badge = boxed(parent, 36, 36, 21, 0);
    let count = label(badge, &TEXT24, b"\0");
    align(count, CENTER, 0, 0);
    (badge, count)
}

fn put_count(badge: Obj, label: Obj, count: u8) {
    let (on, ink) = system();
    style(badge, LV_STYLE_BG_COLOR, on.into(), 0);
    style(label, LV_STYLE_TEXT_COLOR, ink.into(), 0);
    let d = digits(count);
    set_text(label, &[d[0], d[1], 0][usize::from(count < 10)..]);
}

fn initial(s: &State, circle: Obj, who: &[u8]) {
    let letter = child(circle, 0);
    if s.open[NAME] {
        style(letter, LV_STYLE_TEXT_FONT, s.fonts[NAME].as_ptr() as u32, 0);
    }
    set_text(letter, &dial::initial(who));
}

// --- дії ----------------------------------------------------------------------

/// Прибирає зі списку все від того, хто написав `i`.
fn read_all(i: usize) {
    history::read_all(i);
}

fn gestures(allowed: u32) {
    call!(GESTURES, fn(u32))(allowed)
}

/// `f` дістане стан через `of`: кнопка й гортання однакові у вікні та на екрані.
fn on(s: &State, o: Obj, event: u32, f: extern "C" fn(*mut u8)) {
    call!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, *const State) -> *mut u8)(o, f, event, s);
}

fn of(event: *mut u8) -> Option<&'static mut State> {
    unsafe { call!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> *mut State)(event).as_mut() }
}

// --- вікно нового повідомлення ------------------------------------------------

#[unsafe(no_mangle)]
pub extern "C" fn uk_message_box(_id: u32, event: u32, _arg: *mut c_void, o: Obj) -> i32 {
    if o.is_null() {
        return 0;
    }
    let memory = unsafe { *(o.add(USER_DATA) as *const *mut *mut State) };
    if memory.is_null() {
        return 0;
    }
    let old = unsafe { (*memory).as_mut() };
    match event {
        // повтор вікна не відкриває, а відкрите лишає, як є
        CREATE if history::repeated() => return -1,
        REFRESH if history::repeated() => {}
        CREATE | REFRESH => {
            if let Some(s) = old {
                destroy(s);
            }
            let new = create(o);
            unsafe { *memory = new.as_ref().map_or(core::ptr::null_mut(), |s| *s as *const State as *mut State) };
            match new {
                Some(s) => message(s),
                None => return -1,
            }
        }
        _ if GONE.contains(&event) => {
            let _ = uk::stop_motor();
            crate::sound::stop();
            if let Some(s) = old {
                destroy(s);
                unsafe { *memory = core::ptr::null_mut() };
            }
        }
        _ => {}
    }
    0
}

fn message(s: &mut State) {
    history::update();
    if let Some(i) = dial::newest_first(list()).next() {
        new_page(s);
        open(s, &[i as u8]);
        on(s, s.scroller, SCROLL, redraw);
    }
}

const FRAME_MS: u64 = 12;

fn throttled(s: &mut State) -> bool {
    if now().wrapping_sub(s.last_draw) < FRAME_MS {
        s.skipped = true;
        return true;
    }
    false
}

extern "C" fn redraw(event: *mut u8) {
    let _ = uk::stop_motor();
    crate::sound::stop();
    if let Some(s) = of(event) {
        if scroll(s) == s.last_y || throttled(s) {
            return;
        }
        draw_talk(s);
    }
}

// --- екран зі списком ---------------------------------------------------------

/// Повідомлення екрана 22, усі на ui_service.
#[unsafe(no_mangle)]
pub extern "C" fn uk_messages(view: u32, event: u32, data: *mut c_void) -> i32 {
    match event {
        PRELOAD => return call!(VIEW_LAYOUT, fn(u32) -> i32)(view),
        LAYOUT if state().is_none() && !data.is_null() => {
            let parent = call!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
            let Some(s) = create(parent) else { return -1 };
            *screen() = s as *mut State as u32;
            rebuild(s);
        }
        FOCUS => {
            if let Some(s) = state() {
                // після вікна нового повідомлення екран той самий, а коли минув час, знову з початку
                if s.left != 0 && now() - s.left > RETURN {
                    s.talk = None;
                    s.at = 0;
                    s.drawn = !history::update();
                }
                s.left = 0;
                refresh();
                follow_gestures(s);
                if s.timer.is_null() {
                    s.timer = call!(LV_TIMER_CREATE, fn(extern "C" fn(*mut u8), u32, Obj) -> *mut u8)(
                        tick, 5000, core::ptr::null_mut());
                }
            }
        }
        DEFOCUS => {
            if let Some(s) = state() {
                stop_clock(s);
                gestures(ALL_GESTURES);
                s.left = now();
            }
        }
        PAINT => refresh(),
        KEY if !data.is_null() => {
            let (key, done) = unsafe { (*(data as *const u32), (data as *mut u8).add(4)) };
            if let Some(s) = state().filter(|s| s.talk.is_some() && key & 0xFFFF == KEY_BACK) {
                s.talk = None;
                rebuild(s);
                follow_gestures(s);
                unsafe { *done = 1 };
            }
        }
        DELETE => {
            if let Some(s) = state() {
                *screen() = 0;
                destroy(s);
            }
        }
        _ => {}
    }
    0
}

extern "C" fn tick(_timer: *mut u8) {
    refresh();
}

fn now() -> u64 {
    call!(SYS_CLOCK_TICK_GET, fn() -> u64)()
}
const RETURN: u64 = 30_000; // мс

fn stop_clock(s: &mut State) {
    let timer = core::mem::replace(&mut s.timer, core::ptr::null_mut());
    if !timer.is_null() {
        call!(LV_TIMER_DEL, fn(*mut u8))(timer);
    }
}

/// Малює екран наново, якщо у списку щось змінилося.
pub fn refresh() {
    let Some(s) = state().filter(|s| s.done.is_null()) else { return };
    if s.drawn != history::update() {
        // розмова лишається відкритою, поки від людини ще щось є
        if s.talk.is_some() {
            let same = |i: &usize| list()[*i][8..0x44] == s.talk_title;
            s.talk = dial::newest_first(list()).find(same).map(|i| i as u8);
        }
        rebuild(s);
    } else {
        time(s);
    }
}

fn time(s: &State) {
    if s.clock.is_null() {
        return;
    }
    let mut t = [0u8; 16];
    call!(LOCAL_TIME, fn(*mut u8))(t.as_mut_ptr());
    let hour = if prop(PROP_12H) == 1 { (t[2] + 11) % 12 + 1 } else { t[2] };
    let (h, m) = (digits(hour), digits(t[1]));
    set_text(s.clock, &[h[0], h[1], b':', m[0], m[1], 0]);
}

/// Чиста сторінка на чорному тлі.
fn new_page(s: &mut State) {
    if !s.page.is_null() {
        call!(LV_OBJ_DEL, fn(Obj))(s.page);
    }
    s.scroller = core::ptr::null_mut();
    s.talk_page = None;
    s.pressed = false;
    s.last_y = i32::MIN;
    s.last_draw = 0;
    s.skipped = false;
    s.gestures_all = 0;
    s.page = boxed(s.root, W, W, 0, 0);
    style(s.page, LV_STYLE_BG_OPA, 0, 0);
    // номери повідомлень тут могли помінятися
    s.alerts.fill(None);
    s.wrapped.iter_mut().for_each(|text| *text = None);
    s.bands = ALL;
    clear(s, ALL);
}

fn rebuild(s: &mut State) {
    s.drawn = history::update();
    new_page(s);
    s.clock = core::ptr::null_mut();
    s.turned = 0;
    s.count = dial::people(list(), &mut s.people);
    match s.talk {
        _ if s.count == 0 => {
            s.talk = None;
            let none = label(s.page, &TEXT28, "Немає сповіщень\0".as_bytes());
            style(none, LV_STYLE_TEXT_COLOR, SOFT, 0);
            align(none, CENTER, 0, 0);
            flush(s, ALL);
        }
        Some(i) => talk(s, i.into()),
        None => drum(s),
    }
}

/// Прозорий шар, який ловить дотики й гортання: рядки екрана `seen`, сторінка заввишки `tall`.
#[inline(never)]
fn scroller(s: &mut State, seen: (i32, i32), tall: i32) -> Obj {
    let o = boxed(s.page, W, seen.1 - seen.0, 0, 0);
    move_to(o, 0, seen.0);
    style(o, LV_STYLE_BG_OPA, 0, 0);
    call!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(o, SCROLLABLE | CLICKABLE);
    call!(SCROLL_DIR, fn(Obj, u32))(o, VERTICAL);
    let end = boxed(o, 1, 1, 0, 0);
    move_to(end, 0, tall - 1);
    on(s, o, SCROLL_END, settle);
    on(s, o, CROWN, crown);
    s.scroller = o;
    o
}

fn scroll(s: &State) -> i32 {
    if s.scroller.is_null() { 0 } else { call!(LV_OBJ_GET_SCROLL_Y, fn(Obj) -> i32)(s.scroller) }
}

fn scroll_to(s: &State, y: i32, smooth: bool) {
    call!(LV_OBJ_SCROLL_TO_Y, fn(Obj, i32, u32))(s.scroller, y, smooth.into())
}

/// Як у стоковому списку: з верху сторінки жест униз закриває екран, далі він її гортає.
fn follow_gestures(s: &mut State) {
    let want = if scroll(s) <= 0 { 2 } else { 1 };
    if s.gestures_all != want {
        s.gestures_all = want;
        gestures(if want == 2 { ALL_GESTURES } else { ONLY_BACK });
    }
}

extern "C" fn scrolled(event: *mut u8) {
    let _ = uk::stop_motor();
    crate::sound::stop();
    if let Some(s) = of(event) {
        if scroll(s) == s.last_y {
            return;
        }
        follow_gestures(s);
        if throttled(s) {
            return;
        }
        if s.talk_page.is_some() { draw_talk(s) } else { draw_drum(s) }
    }
}

/// Де зупиняється сторінка поруч із `y` і через `skip` зупинок від цього місця.
fn stop(s: &State, y: i32, skip: i32) -> i32 {
    match &s.talk_page {
        Some(talk) => talk.stops[(talk.nearest(y) as i32 + skip).clamp(0, talk.stop_count as i32 - 1) as usize],
        None => ((y + PITCH / 2).div_euclid(PITCH) + skip).clamp(0, (s.count as i32 - 1).max(0)) * PITCH,
    }
}

/// Сторінка не зупиняється посеред рядка.
extern "C" fn settle(event: *mut u8) {
    let Some(s) = of(event) else { return };
    let y = scroll(s);
    if s.skipped || y != s.last_y {
        if s.talk_page.is_some() { draw_talk(s) } else { draw_drum(s) }
    }
    let to = stop(s, y, 0);
    if y != to {
        scroll_to(s, to, true);
    }
}

/// Коліщатко: три його кроки, приблизно як у стокових списках.
extern "C" fn crown(event: *mut u8) {
    let Some(s) = of(event) else { return };
    let moved = call!(LV_EVENT_GET_PARAM, fn(*mut u8) -> *const i32)(event);
    let Some(&moved) = (unsafe { moved.as_ref() }) else { return s.turned = 0 };
    s.turned += moved;
    if s.turned.abs() >= STEP {
        let to = stop(s, scroll(s), s.turned.signum());
        s.turned = 0;
        scroll_to(s, to, true);
    }
}
const STEP: i32 = 90;

fn touch_y() -> i32 {
    let indev = call!(LV_INDEV_GET_NEXT, fn(*mut u8) -> *mut u8)(core::ptr::null_mut());
    let mut point = [0i32; 2];
    call!(LV_INDEV_GET_POINT, fn(*mut u8, *mut i32))(indev, point.as_mut_ptr());
    point[1]
}

extern "C" fn tapped(_event: *mut u8) {
    let _ = uk::stop_motor();
    crate::sound::stop();
    let Some(s) = state().filter(|s| s.talk.is_none()) else { return };
    let (y, at) = (touch_y(), scroll(s) * UNIT / PITCH);
    if s.done.is_null() && sweep_y(at).is_some_and(|middle| (y - middle).abs() <= SWEEP_H / 2 + 6) {
        if s.asked {
            history::clear();
            confirm(s, "Очищено\0".as_bytes());
        } else {
            ask(s, true);
        }
        return;
    }
    let hit = (0..s.count).find(|&i| {
        let p = place(i as i32 * UNIT - at);
        (p.y - p.half..p.y + p.half).contains(&y)
    });
    if let Some(i) = hit {
        s.at = i as i32;
        s.talk = Some(s.people[i].0);
        rebuild(s);
        follow_gestures(s);
    }
}

// --- барабан ------------------------------------------------------------------

fn drum(s: &mut State) {
    for row in &mut s.rows {
        *row = new_row(s.page);
    }
    let top = label(s.page, &TEXT24, b"\0");
    style(top, LV_STYLE_TEXT_COLOR, GREY, 0);
    align(top, TOP_MID, 0, 10);
    s.clock = top;
    s.sweep = boxed(s.page, 236, SWEEP_H, CIRCLE, 0);
    let text = label(s.sweep, &TEXT24, b"\0");
    align(text, CENTER, 0, 0);
    ask(s, false);
    time(s);
    let o = scroller(s, ALL, W + PITCH * (s.count as i32 - 1));
    on(s, o, SCROLL, scrolled);
    on(s, o, CLICKED, tapped);
    call!(UPDATE_LAYOUT, fn(Obj))(o);
    s.at = s.at.clamp(0, s.count as i32 - 1);
    scroll_to(s, s.at * PITCH, false);
    draw_drum(s);
}

#[inline(never)]
fn new_row(page: Obj) -> Row {
    let avatar = avatar(page, 76);
    let name = words(page, 240, WHITE, false);
    let cut = boxed(page, WIDTH, LINE, 0, 0);
    style(cut, LV_STYLE_BG_OPA, 0, 0);
    let text = words(cut, WIDTH, WHITE, false);
    let (badge, count) = counter(page);
    Row { shows: -1, avatar, name, cut, words: text, badge, count, ..NO_ROW }
}

const SWEEP_H: i32 = 52;

/// Де середина кнопки «Очистити все», поки список стоїть на початку.
fn sweep_y(at: i32) -> Option<i32> {
    (at < UNIT / 2).then(|| place(-UNIT - at).y)
}

#[inline(never)]
fn ask(s: &mut State, asked: bool) {
    s.asked = asked;
    let (on, ink) = system();
    let (fill, color) = if asked { (on.into(), ink.into()) } else { (grey(SURFACE_V).into(), SOFT) };
    style(s.sweep, LV_STYLE_BG_COLOR, fill, 0);
    let text = child(s.sweep, 0);
    style(text, LV_STYLE_TEXT_COLOR, color, 0);
    set_text(text, if asked { "Точно очистити?\0".as_bytes() } else { "Очистити все\0".as_bytes() });
}

fn draw_drum(s: &mut State) {
    let y = scroll(s);
    s.last_y = y;
    s.last_draw = now();
    s.skipped = false;
    let at = y * UNIT / PITCH;
    match sweep_y(at) {
        Some(y) => move_to(s.sweep, MIDDLE - 118, y - SWEEP_H / 2),
        None => move_to(s.sweep, 0, W),
    }
    if s.asked && at.abs() > UNIT / 8 {
        ask(s, false);
    }
    let middle = (at + UNIT / 2).div_euclid(UNIT);
    // смуги, які видно зараз, а разом із ними ті, що були на попередньому кадрі
    let edge = |i: i32, side: i32| {
        let p = place(i.clamp(0, s.count as i32 - 1) * UNIT - at);
        (p.y + side * p.half + side).clamp(0, W)
    };
    let now_rows = (edge(middle - 2, -1), edge(middle + 2, 1));
    let old = core::mem::replace(&mut s.bands, now_rows);
    let rows = (now_rows.0.min(old.0), now_rows.1.max(old.1));
    let mut cleared_to = rows.0;
    for i in middle - 2..=middle + 2 {
        let slot = i.rem_euclid(ROWS as i32) as usize;
        let there = (0..s.count as i32).contains(&i);
        let full = there && (i * UNIT - at).abs() <= EDGE;
        show_row(&mut s.rows[slot], full, s.people.get(i.max(0) as usize).map_or(0, |p| p.1));
        if there {
            let p = place(i * UNIT - at);
            let (ys, ye) = ((p.y - p.half).max(0), (p.y + p.half).min(W));
            if ye > ys && ys > cleared_to {
                dial::clear_circle_rows(pixels(s), cleared_to, ys);
            }
            put_row(s, slot, i as usize, i * UNIT - at);
            if ye > ys && (p.y + p.half) - (p.y - p.half) >= 2 {
                cleared_to = cleared_to.max(ye);
            }
        }
    }
    if rows.1 > cleared_to {
        dial::clear_circle_rows(pixels(s), cleared_to, rows.1);
    }
    flush(s, rows);
}

fn show_row(row: &mut Row, there: bool, count: u8) {
    if row.visible != there {
        row.visible = there;
        for o in [row.avatar, row.name, row.cut] {
            show(o, there);
        }
    }
    let bv = there && count > 1;
    if row.badge_vis != bv {
        row.badge_vis = bv;
        show(row.badge, bv);
    }
}

/// Рядок `slot` показує людину `i` на відстані `at` від середини.
#[inline(never)]
fn put_row(s: &mut State, slot: usize, i: usize, at: i32) {
    let p = place(at);
    let near = p.near > UNIT / 2;
    if s.rows[slot].shows != i as i32 {
        fill_row(s, slot, i, near);
    }
    let (top, bottom) = (p.y - p.half, p.y + p.half);
    let alert = entry_alert(s, usize::from(s.people[i].0));
    dial::band(pixels(s), top, bottom, mix(26, 34, p.near), band_color(alert, p.near), ALL);
    if at.abs() > EDGE {
        return;
    }
    let row = s.rows[slot];
    let size = 44 + ((p.near * 4 + UNIT / 2) / UNIT) * 8;
    let room = dial::room(top + 14, bottom - 14);
    let pad = mix(10, 16, p.near);
    // текст не виходить за край і там, де смуга найвужча
    let left = MIDDLE - room + pad;
    if row.avatar_sz != size {
        s.rows[slot].avatar_sz = size;
        resize(row.avatar, size, size);
    }
    move_to(row.avatar, left, p.y - size / 2);
    let x = left + size + 14;
    // посередині ім'я над двома рядками тексту, збоку над одним
    let tall = if row.tall > LINE { LINE + (row.tall - LINE) * ((p.near * 3 + UNIT / 2) / UNIT) / 3 } else { LINE };
    let text = p.y - (36 + tall) / 2;
    move_to(row.name, x, text);
    move_to(row.cut, x, text + 36);
    let raw_cw = (MIDDLE + room - pad - x).clamp(160, WIDTH);
    let cw = if raw_cw >= WIDTH { WIDTH } else { (raw_cw & !15).max(160) };
    let ch = tall + TAIL;
    if row.cut_w != cw || row.cut_h != ch {
        s.rows[slot].cut_w = cw;
        s.rows[slot].cut_h = ch;
        resize(row.cut, cw, ch);
    }
    let bsize = if near { 42 } else { 36 };
    if row.badge_sz != bsize {
        s.rows[slot].badge_sz = bsize;
        resize(row.badge, bsize, bsize);
    }
    move_to(row.badge, MIDDLE + room - bsize - pad, text - mix(2, 3, p.near));
    if near != row.near {
        s.rows[slot].near = near;
        style(row.name, LV_STYLE_TEXT_COLOR, if near { WHITE } else { SOFT }, 0);
        style(row.words, LV_STYLE_TEXT_COLOR, if near { WHITE } else { GREY }, 0);
    }
}
const WIDTH: i32 = 284;

/// Посередині ім'я біле, а текст до двох рядків. Сусіди сіріші, і текст у них в один рядок (через рамку `cut`).
fn fill_row(s: &mut State, slot: usize, i: usize, near: bool) {
    let (newest, count) = s.people[i];
    let row = s.rows[slot];
    let mut who = [0; 0x3C];
    let n = name(newest.into(), &mut who);
    let who = &who[..n];
    let body = dial::body(&list()[usize::from(newest)]);

    initial(s, row.avatar, who);
    let disc = disc_color(entry_alert(s, usize::from(newest)));
    style(row.avatar, LV_STYLE_BG_COLOR, disc, 0);
    style(row.name, LV_STYLE_TEXT_COLOR, if near { WHITE } else { SOFT }, 0);
    // поруч із числом ім'я коротше
    say_lines(s, row.name, NAME, who, if count > 1 { 210 } else { 232 }, 1);
    style(row.words, LV_STYLE_TEXT_COLOR, if near { WHITE } else { GREY }, 0);
    let nlines = say_lines(s, row.words, SMALL, body, WIDTH, 2);
    s.rows[slot].tall = (nlines as i32 * LINE).clamp(LINE, 2 * LINE);

    put_count(row.badge, row.count, count);
    s.rows[slot].shows = i as i32;
    s.rows[slot].near = near;
}

// --- розмова ------------------------------------------------------------------

fn talk(s: &mut State, newest: usize) {
    s.talk_title.copy_from_slice(&list()[newest][8..0x44]);
    let mut from = [0u8; MAX_ENTRIES];
    let mut n = 0;
    for i in dial::same(list(), newest) {
        if n < MAX_ENTRIES {
            from[n] = i as u8;
            n += 1;
        }
    }
    // найстаріше вгорі, як у месенджерах
    from[..n].reverse();
    open(s, &from[..n]);
    on(s, s.scroller, SCROLL, scrolled);
}

#[inline(never)]
fn otp_badge(page: Obj, entry_idx: usize) -> bool {
    if !part_on(PART_OTP) {
        return false;
    }
    let e = &list()[entry_idx];
    let Some((digits, n)) = dial::otp(dial::title(e), dial::body(e)) else {
        return false;
    };
    let (on, ink) = system();
    let pill = boxed(page, 210, 42, 21, on.into());
    align(pill, TOP_MID, 0, 54);
    let prefix = "Код: ".as_bytes();
    let mut buf = [0u8; 24];
    buf[..prefix.len()].copy_from_slice(prefix);
    buf[prefix.len()..prefix.len() + n].copy_from_slice(&digits[..n]);
    let lbl = label(pill, &TEXT24, &buf[..prefix.len() + n + 1]);
    style(lbl, LV_STYLE_TEXT_COLOR, ink.into(), 0);
    align(lbl, CENTER, 0, 0);
    true
}

/// Повідомлення `from` однієї людини: ім'я, самі повідомлення, «Прочитано». Видно одразу останнє.
fn open(s: &mut State, from: &[u8]) {
    let newest = usize::from(from[from.len() - 1]);
    let mut who = [0; 0x3C];
    let n = name(newest, &mut who);
    let who = &who[..n];
    let has_otp = otp_badge(s.page, newest);
    if has_otp {
        let title = words(s.page, 290, WHITE, true);
        say_lines(s, title, SMALL, who, 290, 1);
        align(title, TOP_MID, 0, 14);
    } else {
        let circle = avatar(s.page, 48);
        align(circle, TOP_MID, 0, 14);
        initial(s, circle, who);
        let disc = disc_color(entry_alert(s, newest));
        style(circle, LV_STYLE_BG_COLOR, disc, 0);
        if from.len() > 1 {
            let (badge, count) = counter(s.page);
            move_to(badge, MIDDLE + 32, 20);
            put_count(badge, count, from.len() as u8);
        }
        let title = words(s.page, 290, WHITE, true);
        say_lines(s, title, NAME, who, 290, 1);
        align(title, TOP_MID, 0, 63);
    }

    let o = scroller(s, VIEW, 1);
    for frame in &mut s.texts {
        *frame = boxed(o, TEXT_W, 1, 0, 0);
        style(*frame, LV_STYLE_BG_OPA, 0, 0);
        words(*frame, TEXT_W, WHITE, false);
    }
    (s.shows, s.white, s.text_h) = ([0; TEXTS], [true; TEXTS], [0; TEXTS]);
    let mut tall = [(Part::default(), 0); PARTS];
    let mut n = 0;
    for &i in from {
        let (text, font) = message_lines(s, i);
        let line = FILES[font].1 as i32;
        let lines = text.iter().filter(|&&b| b == b'\n').count() + 1;
        for part in dial::parts(i, lines) {
            if n < PARTS {
                s.parts[n] = part;
                tall[n] = (part, i32::from(part.lines) * line + 2 * INSET);
                n += 1;
            }
        }
    }
    let page = Talk::new(&tall[..n]);
    move_to(child(o, 0), 0, page.tall() - 1);
    call!(UPDATE_LAYOUT, fn(Obj))(o);
    // спершу сторінка, бо за нею settle знає, де зупинятися
    s.talk_page = Some(page);
    scroll_to(s, page.stops[page.open], false);

    let (_, ink) = system();
    let touch = boxed(s.page, 300, BUTTON.1 - BUTTON.0 + 12, 0, 0);
    style(touch, LV_STYLE_BG_OPA, 0, 0);
    align(touch, TOP_MID, 0, BUTTON.0 - 6);
    let text = label(touch, &TEXT28, "Прочитано\0".as_bytes());
    style(text, LV_STYLE_TEXT_COLOR, ink.into(), 0);
    align(text, CENTER, 0, 2);
    call!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(touch, CLICKABLE);
    on(s, touch, PRESS, press);
    on(s, touch, RELEASE, press);
    on(s, touch, PRESS_LOST, press);
    on(s, touch, CLICKED, read);
    paint_talk(s);
    paint_button(s);
    flush(s, ALL);
}

/// Повідомлення, розбите на рядки, і його шрифт.
#[inline(never)]
fn message_lines(s: &mut State, i: u8) -> (&'static Text, usize) {
    let i = usize::from(i);
    if s.wrapped[i].is_none() {
        let mut widths = [0u8; BUFFER];
        let (text, font, valid) = clean(s, BODY, dial::body(&list()[i]), &mut widths);
        s.wrapped[i] = Some((wrap(s, font, &text, valid.then_some(&widths[..]), TEXT_W, dial::MOST_LINES), font as u8));
    }
    match &s.wrapped[i] {
        // стан живе довше за сторінку, а міняється `wrapped` лише разом із нею
        Some((text, font)) => (unsafe { &*(text as *const Text) }, usize::from(*font)),
        None => (&Text::EMPTY, BODY),
    }
}

/// Рамка `slot` показує смугу `k`.
#[inline(never)]
fn fill_text(s: &mut State, slot: usize, k: usize, top: i32) {
    let part = s.parts[k];
    let (text, font) = message_lines(s, part.message);
    let o = child(s.texts[slot], 0);
    resize(o, TEXT_W, CONTENT);
    say(s, o, font, dial::lines_of(text, part));
    move_to(s.texts[slot], TEXT_X, top + INSET);
    s.shows[slot] = k as u8 + 1;
    s.text_h[slot] = 0;
    show(s.texts[slot], true);
}
const TEXTS: usize = 6;
/// від краю смуги до тексту
const INSET: i32 = 16;
const TEXT_X: i32 = 64;
const TEXT_W: i32 = W - 2 * TEXT_X;
const BUTTON: (i32, i32) = (384, 442);
const DARKER: u32 = 42; // із 64, поки кнопку тримають

fn paint_talk(s: &mut State) {
    let Some(page) = s.talk_page else { return };
    let y = scroll(s);
    s.last_y = y;
    s.last_draw = now();
    s.skipped = false;
    let mut cleared_to = VIEW.0;
    let mut used = [false; TEXTS];
    for (k, &(top, bottom)) in page.bubbles[..page.count].iter().enumerate() {
        let (seen, whole) = page.seen(k, y);
        if !seen {
            continue;
        }
        let slot = k % TEXTS;
        if usize::from(s.shows[slot]) != k + 1 {
            fill_text(s, slot, k, top);
        }
        used[slot] = true;
        // те, що видно не цілком, відступає на другий план, як сусіди на барабані
        let frame = s.texts[slot];
        if s.white[slot] != whole {
            s.white[slot] = whole;
            style(child(frame, 0), LV_STYLE_TEXT_COLOR, if whole { WHITE } else { GREY }, 0);
        }
        // над кнопкою лише цілі рядки, а не їхні верхівки
        let line = (bottom - top - 2 * INSET) / i32::from(s.parts[k].lines).max(1);
        let room = (VIEW.1 - VIEW.0 - (top + INSET - y)).max(0);
        let h = if bottom - y > VIEW.1 - VIEW.0 { room / line * line } else { bottom - top - INSET };
        if s.text_h[slot] != h {
            s.text_h[slot] = h;
            resize(frame, TEXT_W, h);
        }
        let alert = entry_alert(s, usize::from(s.parts[k].message));
        let surface = band_color(alert, if whole { UNIT } else { 0 });
        let (bt, bb) = (top - y + VIEW.0, bottom - y + VIEW.0);
        let (ys, ye) = (bt.max(VIEW.0), bb.min(VIEW.1));
        if ye > ys && ys > cleared_to {
            dial::clear_circle_rows(pixels(s), cleared_to, ys);
        }
        dial::band(pixels(s), bt, bb, RADIUS, surface, VIEW);
        if ye > ys && bb - bt >= 2 {
            cleared_to = cleared_to.max(ye);
        }
    }
    if VIEW.1 > cleared_to {
        dial::clear_circle_rows(pixels(s), cleared_to, VIEW.1);
    }
    for slot in 0..TEXTS {
        if !used[slot] && s.shows[slot] != 0 {
            s.shows[slot] = 0;
            show(s.texts[slot], false);
        }
    }
}

fn draw_talk(s: &mut State) {
    paint_talk(s);
    flush(s, VIEW);
}

fn paint_button(s: &mut State) {
    let on = system().0;
    dial::band(pixels(s), BUTTON.0, BUTTON.1, RADIUS, if s.pressed { dial::shade(on, DARKER) } else { on }, ALL);
}

fn draw_button(s: &mut State) {
    paint_button(s);
    flush(s, BUTTON);
}

extern "C" fn press(event: *mut u8) {
    let Some(s) = of(event) else { return };
    s.pressed = call!(LV_EVENT_GET_CODE, fn(*mut u8) -> u32)(event) == PRESS;
    draw_button(s);
}

/// «Прочитано»: прибирає те, що на сторінці, і показує підтвердження.
extern "C" fn read(event: *mut u8) {
    let _ = uk::stop_motor();
    crate::sound::stop();
    let Some(s) = of(event).filter(|s| s.done.is_null()) else { return };
    match s.talk.take() {
        Some(i) => read_all(i.into()),
        // вікно показує лише найновіше
        None => {
            if let Some(i) = dial::newest_first(list()).next() {
                history::read_one(i);
            }
        }
    }
    confirm(s, "Прочитано\0".as_bytes());
}

fn confirm(s: &mut State, said: &[u8]) {
    new_page(s);
    let (on, ink) = system();
    dial::tick(pixels(s), MIDDLE, 205, 62, on, ink);
    flush(s, ALL);
    let text = label(s.page, &TEXT28, said);
    style(text, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(text, TOP_MID, 0, 292);
    s.done = call!(LV_TIMER_CREATE, fn(extern "C" fn(*mut u8), u32, *mut State) -> *mut u8)(done, 900, s);
}

extern "C" fn done(timer: *mut u8) {
    let Some(s) = (unsafe { (*(timer.add(TIMER_USER_DATA) as *const *mut State)).as_mut() }) else { return };
    call!(LV_TIMER_DEL, fn(*mut u8))(timer);
    s.done = core::ptr::null_mut();
    if state().is_some_and(|screen| core::ptr::eq(screen, s)) {
        rebuild(s);
        follow_gestures(s);
    } else {
        call!(MSGBOX_CLOSE, fn(u32, u32))(BOX, 0);
        refresh();
    }
}

/// на ці дві функції вказує лише src/program.py
#[used]
static SCREEN: extern "C" fn(u32, u32, *mut c_void) -> i32 = uk_messages;
#[used]
static WINDOW: extern "C" fn(u32, u32, *mut c_void, Obj) -> i32 = uk_message_box;
