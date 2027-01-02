//! Налаштування -> Колір: 8 готових кольорів, колір циферблата і плавний вибір будь-якого відтінку коліщатком.

use wp2_core::accent::{self, Saved, COLORS, CUSTOM, FOLLOW_FACE, SETTING_PATH};
use wp2_core::layout::stub_ram;
use wp2_stub::font::{TEXT24, TEXT28};
use wp2_stub::settings::{self, rec, TextRec};
use wp2_stub::shade::{align, boxed, child, label, on_click, style, Obj, CENTER, ON_SURFACE, PRESSED, SURFACE, SURFACE_HIGH, TOP_MID};
use wp2_stub::stock::{write_file, LV_DISP_ADD_KNOB_OBJ, LV_OBJ_ADD_EVENT_CB, LV_OBJ_ADD_FLAG, LV_OBJ_DEL, LV_STYLE_BG_COLOR, LV_STYLE_TEXT_COLOR};
use wp2_stub::uk;

static TITLE: TextRec = rec("Колір\0".as_bytes());
static CUSTOM_NAME: TextRec = rec("Свій колір\0".as_bytes());
/// 0 = колір циферблата, далі COLORS
static NAMES: [TextRec; 1 + COLORS.len()] = [
    rec("Як у циферблата\0".as_bytes()),
    rec("Помаранчевий\0".as_bytes()),
    rec("Червоний\0".as_bytes()),
    rec("Бурштиновий\0".as_bytes()),
    rec("Зелений\0".as_bytes()),
    rec("Бірюзовий\0".as_bytes()),
    rec("Синій\0".as_bytes()),
    rec("Фіолетовий\0".as_bytes()),
    rec("Рожевий\0".as_bytes()),
];

const HIDDEN: u32 = 1;
const DELETED: u32 = 33;
const CROWN: u32 = 0x2D;
const APP_VIEW_ICON: usize = 1;
const DOT: i32 = 40;
const SUBTITLE: i32 = 2;
const PARENT: usize = 4;
const USER_DATA: usize = 0x10;

const SWATCH: i32 = 72;
const PITCH: i32 = 88;
const HUE_STEP: i32 = 12;

macro_rules! call {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { core::mem::transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}

fn word(o: Obj, at: usize) -> Obj {
    unsafe { *(o.add(at) as *const Obj) }
}

/// Цілочисельне перетворення відтінку `0..360` у RGB565 (S=82%, V=100% — читабельний на чорному OLED).
fn hue_to_rgb565(hue: u16) -> u16 {
    let h = hue % 360;
    let sector = h / 60;
    let f = u32::from(h % 60) * 255 / 60;
    let p = 46u32; // ~18% мінімальний канал
    let q = 255 - ((255 - p) * f) / 255;
    let t = p + ((255 - p) * f) / 255;
    let (r, g, b) = match sector {
        0 => (255, t, p),
        1 => (q, 255, p),
        2 => (p, 255, t),
        3 => (p, q, 255),
        4 => (t, p, 255),
        _ => (255, p, q),
    };
    ((r >> 3) << 11 | (g >> 2) << 5 | (b >> 3)) as u16
}

fn current_name() -> &'static TextRec {
    let c = stub_ram().accent_choice;
    if c == CUSTOM {
        &CUSTOM_NAME
    } else {
        &NAMES[usize::from(c).min(COLORS.len())]
    }
}

/// Рядки «Приховане», «Колір» і «Звук тривоги» у налаштуваннях.
pub extern "C" fn settings_layout(view: *mut u8) -> i32 {
    let hidden = uk::part_on(uk::PART_APPS);
    let extra = uk::part_on(uk::PART_COLOR) || uk::part_on(uk::PART_ALERT_SOUND);
    settings::layout::<false>(view, hidden, extra.then_some(add_extra_rows))
}

fn add_extra_rows(data: *mut u8, mut last: *mut u8) {
    if uk::part_on(uk::PART_COLOR) {
        let row = add_row(data, last);
        if !row.is_null() {
            last = row;
        }
    }
    if uk::part_on(uk::PART_ALERT_SOUND) {
        let _ = crate::sound::add_row(data, last);
    }
}

fn choice() -> usize {
    let c = stub_ram().accent_choice;
    if c == CUSTOM { usize::from(CUSTOM) } else { usize::from(c).min(COLORS.len()) }
}

fn add_row(data: *mut u8, last: *mut u8) -> Obj {
    let row = settings::add_row(data, last, APP_VIEW_ICON, &TITLE, current_name(), opened, 0);
    if row.is_null() {
        return row;
    }
    call!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(child(row, 0), HIDDEN);
    let dot = boxed(row, DOT, DOT, DOT as u32 / 2, wp2_stub::accent::system().0.into());
    align(dot, 1, 24, 40);
    row
}

extern "C" fn opened(event: *mut u8) {
    let row = word(event, PARENT);
    let list = word(row, PARENT);
    uk::ram().hue_mode = 0;
    palette(word(list, PARENT), row);
}

#[inline(never)]
fn palette(screen: Obj, row: Obj) {
    let all = boxed(screen, 466, 466, 0, 0);
    unsafe { *(all.add(USER_DATA) as *mut Obj) = row };
    *open() = all as u32;
    call!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(all, gone, DELETED, 0);
    on_click(all, closed, 0);
    let title = label(all, &TEXT28, "Колір\0".as_bytes());
    style(title, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(title, TOP_MID, 0, 44);
    for (i, &(_, rgb)) in COLORS.iter().enumerate() {
        swatch(all, i, rgb);
    }
    let face = boxed(all, 250, 52, 26, if choice() == 0 { SURFACE_HIGH } else { SURFACE });
    align(face, CENTER, 0, 88);
    style(face, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let name = label(face, &TEXT24, "Як у циферблата\0".as_bytes());
    style(name, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(name, CENTER, 0, 0);
    on_click(face, picked, usize::from(FOLLOW_FACE));

    let wheel = boxed(all, 250, 52, 26, if choice() == usize::from(CUSTOM) { SURFACE_HIGH } else { SURFACE });
    align(wheel, CENTER, 0, 150);
    style(wheel, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let wname = label(wheel, &TEXT24, "Свій відтінок\0".as_bytes());
    style(wname, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(wname, CENTER, 0, 0);
    on_click(wheel, open_wheel, 0);
}

#[inline(never)]
fn swatch(all: Obj, i: usize, rgb: u16) {
    let (column, line) = (i as i32 % 4, i as i32 / 4);
    let (x, y) = (PITCH * column - PITCH * 3 / 2, PITCH * line - PITCH / 2 - 42);
    let circle = |size: i32, color: u32| {
        let o = boxed(all, size, size, size as u32 / 2, color);
        align(o, CENTER, x, y);
        o
    };
    if choice() == i + 1 {
        circle(SWATCH + 12, ON_SURFACE);
        circle(SWATCH + 6, 0);
    }
    on_click(circle(SWATCH, rgb.into()), picked, i + 1);
}

extern "C" fn open_wheel(event: *mut u8) {
    let old = word(word(event, PARENT), PARENT);
    let row = word(old, USER_DATA);
    let screen = word(old, PARENT);
    close(old);
    hue_picker(screen, row);
}

#[inline(never)]
fn hue_picker(screen: Obj, row: Obj) {
    let all = boxed(screen, 466, 466, 0, 0);
    unsafe { *(all.add(USER_DATA) as *mut Obj) = row };
    *open() = all as u32;
    uk::ram().hue_mode = 1;
    call!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(all, gone, DELETED, 0);
    on_click(all, closed, 0);
    call!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(all, hue_crown, CROWN, 0);
    call!(LV_DISP_ADD_KNOB_OBJ, fn(Obj))(all);

    let title = label(all, &TEXT28, "Свій відтінок\0".as_bytes());
    style(title, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(title, TOP_MID, 0, 48);

    let rgb = hue_to_rgb565(uk::ram().hue);
    let ring = boxed(all, 176, 176, 88, ON_SURFACE);
    align(ring, CENTER, 0, -6);
    let inner = boxed(all, 160, 160, 80, rgb.into());
    align(inner, CENTER, 0, -6);
    let apply_lbl = label(inner, &TEXT24, "Вибрати\0".as_bytes());
    style(apply_lbl, LV_STYLE_TEXT_COLOR, accent::ink(rgb).into(), 0);
    align(apply_lbl, CENTER, 0, 0);
    on_click(inner, save_custom, 0);

    let minus = boxed(all, 64, 64, 32, SURFACE);
    align(minus, CENTER, -142, -6);
    style(minus, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let ml = label(minus, &TEXT28, "-\0".as_bytes());
    style(ml, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(ml, CENTER, 0, 0);
    on_click(minus, hue_step_btn, 0);

    let plus = boxed(all, 64, 64, 32, SURFACE);
    align(plus, CENTER, 142, -6);
    style(plus, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let pl = label(plus, &TEXT28, "+\0".as_bytes());
    style(pl, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(pl, CENTER, 0, 0);
    on_click(plus, hue_step_btn, 1);

    let hint = label(all, &TEXT24, "Крутіть коліщатко\0".as_bytes());
    style(hint, LV_STYLE_TEXT_COLOR, 0xA534, 0);
    align(hint, TOP_MID, 0, 356);
}

#[inline(never)]
fn update_hue_preview(all: Obj) {
    let rgb = hue_to_rgb565(uk::ram().hue);
    let inner = child(all, 2); // title=0, ring=1, inner=2
    style(inner, LV_STYLE_BG_COLOR, rgb.into(), 0);
    style(child(inner, 0), LV_STYLE_TEXT_COLOR, accent::ink(rgb).into(), 0);
}

extern "C" fn hue_step_btn(event: *mut u8) {
    let all = word(word(event, PARENT), PARENT);
    let up = call!(wp2_stub::stock::LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(event) != 0;
    let h = i32::from(uk::ram().hue);
    uk::ram().hue = (h + if up { HUE_STEP } else { -HUE_STEP }).rem_euclid(360) as u16;
    update_hue_preview(all);
}

extern "C" fn hue_crown(event: *mut u8) {
    let all = word(event, PARENT);
    let moved = call!(wp2_stub::stock::LV_EVENT_GET_PARAM, fn(*mut u8) -> *const i32)(event);
    let Some(&delta) = (unsafe { moved.as_ref() }) else { return };
    if delta.abs() >= 30 {
        let h = i32::from(uk::ram().hue);
        uk::ram().hue = (h + delta.signum() * HUE_STEP).rem_euclid(360) as u16;
        update_hue_preview(all);
    }
}

extern "C" fn save_custom(event: *mut u8) {
    let all = word(word(event, PARENT), PARENT);
    let rgb = hue_to_rgb565(uk::ram().hue);
    let ram = stub_ram();
    ram.accent_choice = CUSTOM;
    ram.accent_custom = rgb;
    write_file(SETTING_PATH, &accent::encode_setting(Saved { choice: CUSTOM, custom: Some(rgb) }));
    let row = word(all, USER_DATA);
    settings::set_rec(child(row, SUBTITLE), &CUSTOM_NAME);
    let dot = child(row, -1);
    style(dot, LV_STYLE_BG_COLOR, wp2_stub::accent::system().0.into(), 0);
    close(all);
}

fn open() -> &'static mut u32 {
    &mut stub_ram().dots_timer
}

extern "C" fn gone(_event: *mut u8) {
    *open() = 0;
    uk::ram().hue_mode = 0;
}

pub fn back() -> bool {
    let all = *open() as Obj;
    if !all.is_null() {
        close(all);
    }
    !all.is_null()
}

fn close(all: Obj) {
    call!(LV_OBJ_DEL, fn(Obj))(all);
}

extern "C" fn closed(event: *mut u8) {
    close(word(event, PARENT));
}

extern "C" fn picked(event: *mut u8) {
    let all = word(word(event, PARENT), PARENT);
    let choice = call!(wp2_stub::stock::LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(event);
    let ram = stub_ram();
    ram.accent_choice = choice as u8;
    let saved = Saved { choice: choice as u8, custom: (ram.accent_custom != 0).then_some(ram.accent_custom) };
    write_file(SETTING_PATH, &accent::encode_setting(saved));
    let row = word(all, USER_DATA);
    settings::set_rec(child(row, SUBTITLE), &NAMES[choice]);
    let dot = child(row, -1);
    style(dot, LV_STYLE_BG_COLOR, wp2_stub::accent::system().0.into(), 0);
    close(all);
}
