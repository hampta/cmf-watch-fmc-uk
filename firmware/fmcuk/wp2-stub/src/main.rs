#![no_std]
#![no_main]
#![allow(non_upper_case_globals)]

mod alert;
mod color;
mod flashlight;
mod history;
mod messages;
mod sound;
mod threats;
mod timer;
mod workout;

use core::mem::offset_of;
use wp2_stub::font::{Font, TEXT28, TEXT32};
use wp2_stub::uk::{part_on, PART_ALERT, PART_ALERT_SOUND, PART_APPS, PART_COLOR};
use wp2_stub::{accent, applist, charge, music, music_widget, settings, shade, StubHeader};

#[unsafe(link_section = ".header")]
#[used]
static HEADER: StubHeader = StubHeader {
    // застосунки у списку програм поруч зі стоковими; довге натискання ховає будь-який рядок
    applist_layout: list,
    applist_grid_layout: grid,
    settings_layout: Some(settings_rows),
    gesture: Some(&workout::GESTURE),
    key: Some(workout::key),
    popup: Some(alert::popup),
    buzz: Some(alert::buzz),
    shade: Some(shade::wp2_shade),
    accent: Some(&accent::HOOKS),
    music: Some(music::wp2_music),
    music_widget: Some(&music_widget::WIDGET),
    charge: Some(charge::wp2_charge),
    ..wp2_stub::HEADER
};

/// усі стокові програми лишаються у списку
const KEEP: [u8; 25] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24];

/// Рядок, на який не вистачило пам'яті, пропускаємо.
fn row_or(row: *mut u8, last: *mut u8) -> *mut u8 {
    if row.is_null() { last } else { row }
}

/// Рядки вибраних частин у налаштуваннях, після стокових.
extern "C" fn settings_rows(view: *mut u8) -> i32 {
    settings::layout::<false>(view, part_on(PART_APPS), Some(|data, last| {
        let last = if part_on(PART_ALERT) { threats::add_row(data, last) } else { last };
        let last = if part_on(PART_ALERT_SOUND) { row_or(sound::add_row(data, last), last) } else { last };
        if part_on(PART_COLOR) {
            color::add_row(data, last);
        }
    }))
}

fn data(view: *mut u8) -> *mut u8 {
    unsafe { *(view.add(0x14) as *const *mut u8) }
}

extern "C" fn list(view: *mut u8) -> i32 {
    let result = applist::stock_layout(view);
    if result == 0 {
        applist::app_rows(data(view), &KEEP);
    }
    result
}

extern "C" fn grid(view: *mut u8) -> i32 {
    let result = applist::grid_stock_layout(view);
    if result == 0 {
        applist::grid_apps(data(view), &KEEP);
    }
    result
}

/// Room for texts of the program that outgrow the old ones; src/program.py writes them here.
#[unsafe(no_mangle)]
#[used]
static wp2_texts: [u8; 384] = [0xFF; 384];

/// The upgrade screen's own two fonts have only the letters of the stock's texts; src/program.py makes these their
/// fallbacks.
#[unsafe(no_mangle)]
#[used]
static uk_upgrade_fonts: [&Font; 2] = [&TEXT28, &TEXT32];

/// FMC without our screens. src/program.py turns a part off by copying its fields from here into HEADER; uk_fields has
/// their offsets, in the order of program.FIELDS.
#[unsafe(no_mangle)]
#[used]
static uk_plain: StubHeader = wp2_stub::HEADER;

#[unsafe(no_mangle)]
#[used]
static uk_fields: [u16; 12] = [
    offset_of!(StubHeader, applist_layout) as u16,
    offset_of!(StubHeader, applist_grid_layout) as u16,
    offset_of!(StubHeader, settings_layout) as u16,
    offset_of!(StubHeader, gesture) as u16,
    offset_of!(StubHeader, key) as u16,
    offset_of!(StubHeader, popup) as u16,
    offset_of!(StubHeader, buzz) as u16,
    offset_of!(StubHeader, shade) as u16,
    offset_of!(StubHeader, accent) as u16,
    offset_of!(StubHeader, music) as u16,
    offset_of!(StubHeader, music_widget) as u16,
    offset_of!(StubHeader, charge) as u16,
];
