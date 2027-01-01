//! Налаштування -> Колір: чим замінити помаранчевий у всій системі. Вибір зберігає файл, який читає accent.rs.

use wp2_core::accent::{self, Saved, COLORS, FOLLOW_FACE, SETTING_PATH};
use wp2_core::layout::stub_ram;
use wp2_stub::font::{TEXT24, TEXT28};
use wp2_stub::settings::{self, rec, TextRec};
use wp2_stub::shade::{align, boxed, child, label, on_click, style, Obj, CENTER, ON_SURFACE, PRESSED, SURFACE, SURFACE_HIGH, TOP_MID};
use wp2_stub::stock::{write_file, LV_OBJ_ADD_EVENT_CB, LV_OBJ_ADD_FLAG, LV_OBJ_DEL, LV_STYLE_BG_COLOR, LV_STYLE_TEXT_COLOR};

static TITLE: TextRec = rec("Колір\0".as_bytes());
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
const APP_VIEW_ICON: usize = 1;
/// значок рядка: 40 пікселів у (24, 40); текст — другий і третій нащадки рядка
const DOT: i32 = 40;
const SUBTITLE: i32 = 2;
/// lv_obj_t: батько; `user_data` палітри — рядок, з якого її відкрито
const PARENT: usize = 4;
const USER_DATA: usize = 0x10;

const SWATCH: i32 = 76;
const PITCH: i32 = 94;

macro_rules! call {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { core::mem::transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}

fn word(o: Obj, at: usize) -> Obj {
    unsafe { *(o.add(at) as *const Obj) }
}

/// Рядки «Приховане» і «Колір» у налаштуваннях. Кожну частину можна вимкнути під час збірки (src/program.py), тож тут
/// усі три поєднання.
pub extern "C" fn settings_layout(view: *mut u8) -> i32 {
    settings::layout::<false>(view, true, Some(add_row))
}

extern "C" fn only_hidden(view: *mut u8) -> i32 {
    settings::layout::<false>(view, true, None)
}

extern "C" fn only_color(view: *mut u8) -> i32 {
    settings::layout::<false>(view, false, Some(add_row))
}

#[unsafe(no_mangle)]
#[used]
static uk_settings: [extern "C" fn(*mut u8) -> i32; 2] = [only_hidden, only_color];

fn choice() -> usize {
    usize::from(stub_ram().accent_choice).min(COLORS.len())
}

fn add_row(data: *mut u8, last: *mut u8) {
    let row = settings::add_row(data, last, APP_VIEW_ICON, &TITLE, &NAMES[choice()], opened, 0);
    if row.is_null() {
        return;
    }
    call!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(child(row, 0), HIDDEN);
    let dot = boxed(row, DOT, DOT, DOT as u32 / 2, wp2_stub::accent::system().0.into());
    align(dot, 1, 24, 40);
}

extern "C" fn opened(event: *mut u8) {
    let row = word(event, PARENT); // lv_event_t: target, current_target
    let list = word(row, PARENT);
    palette(word(list, PARENT), row);
}

fn palette(screen: Obj, row: Obj) {
    let all = boxed(screen, 466, 466, 0, 0);
    unsafe { *(all.add(USER_DATA) as *mut Obj) = row };
    *open() = all as u32;
    call!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(all, gone, DELETED, 0);
    on_click(all, closed, 0);
    let title = label(all, &TEXT28, "Колір\0".as_bytes());
    style(title, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(title, TOP_MID, 0, 62);
    for (i, &(_, rgb)) in COLORS.iter().enumerate() {
        swatch(all, i, rgb);
    }
    let face = boxed(all, 250, 64, 32, if choice() == 0 { SURFACE_HIGH } else { SURFACE });
    align(face, CENTER, 0, 120);
    style(face, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let name = label(face, &TEXT24, "Як у циферблата\0".as_bytes());
    style(name, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(name, CENTER, 0, 0);
    on_click(face, picked, usize::from(FOLLOW_FACE));
}

/// Кружечок кольору `i`; навколо вибраного кільце.
fn swatch(all: Obj, i: usize, rgb: u16) {
    let (column, line) = (i as i32 % 4, i as i32 / 4);
    let (x, y) = (PITCH * column - PITCH * 3 / 2, PITCH * line - PITCH / 2 - 20);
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

/// Палітра на екрані або 0. Поле крапок Ember: у цій прошивці їх немає.
fn open() -> &'static mut u32 {
    &mut stub_ram().dots_timer
}

extern "C" fn gone(_event: *mut u8) {
    *open() = 0;
}

/// Кнопка й жест назад закривають спершу палітру. Повертає, чи було що закривати.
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
