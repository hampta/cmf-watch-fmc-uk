#![no_std]
#![no_main]
#![allow(non_upper_case_globals)]

mod alert;
mod color;
mod messages;
mod workout;

use wp2_stub::font::{Font, TEXT28, TEXT32};
use wp2_stub::{accent, applist, charge, music, music_widget, shade, StubHeader};

#[unsafe(link_section = ".header")]
#[used]
static HEADER: StubHeader = StubHeader {
    // застосунки у списку програм поруч зі стоковими; довге натискання ховає будь-який рядок
    applist_layout: list,
    applist_grid_layout: grid,
    settings_layout: Some(color::settings_layout),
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

/// Room for texts of the program that outgrow the old ones; src/build.py writes them here.
#[unsafe(no_mangle)]
#[used]
static wp2_texts: [u8; 256] = [0xFF; 256];

/// The upgrade screen's own two fonts have only the letters of the stock's texts; src/program.py makes these their
/// fallbacks.
#[unsafe(no_mangle)]
#[used]
static uk_upgrade_fonts: [&Font; 2] = [&TEXT28, &TEXT32];
