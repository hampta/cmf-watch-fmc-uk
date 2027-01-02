//! Нічний ліхтарик (екран 0x86): білий, теплий бурштиновий і нічний червоний кольори,
//! регулювання яскравості коліщатком і повернення попередньої яскравості при виході.

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_stub::font::TEXT24;
use wp2_stub::shade::{align, boxed, label, on_click, prop, set, set_text, style, Obj, CENTER, DELETE, LAYOUT, PAINT, TOP_MID};
use wp2_stub::stock::*;
use wp2_stub::uk;

const DEFOCUS: u32 = 8;
const KEY: u32 = 13;
const HIDDEN: u32 = 1;
const CROWN: u32 = 0x2D;
const STEP: i32 = 60;
const TIMER_USER_DATA: usize = 12;
const FLASHLIGHT_VIEW: u32 = 0x86;

const PROP_BRIGHTNESS: u32 = 0x1A; // 0..=4, bit 8 = auto
const AUTO: u32 = 0x100;
const LEVELS: u8 = 5;

const fn rgb565(r: u32, g: u32, b: u32) -> u32 {
    (r >> 3) << 11 | (g >> 2) << 5 | (b >> 3)
}

const COLORS: [(u32, &[u8]); 3] = [
    (0xFFFF, "Білий\0".as_bytes()),
    (rgb565(0xFF, 0xB0, 0x40), "Теплий\0".as_bytes()),
    (rgb565(0xFF, 0x18, 0x18), "Червоний\0".as_bytes()),
];

const BADGE_TEXT: [&[u8]; 3] = [
    "Білий · 1/5\0".as_bytes(),
    "Теплий · 1/5\0".as_bytes(),
    "Червоний · 1/5\0".as_bytes(),
];

macro_rules! call {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}

fn wake_lock(on: bool) {
    let f = if on { WAKE_LOCK } else { WAKE_UNLOCK };
    call!(f, fn(u32))(FLASHLIGHT_VIEW);
}

fn show(o: Obj, on: bool) {
    let f = if on { LV_OBJ_CLEAR_FLAG } else { LV_OBJ_ADD_FLAG };
    call!(f, fn(Obj, u32))(o, HIDDEN);
}

fn stop_timer() {
    let r = uk::ram();
    let t = core::mem::replace(&mut r.flash_timer, 0) as *mut u8;
    if !t.is_null() {
        call!(LV_TIMER_DEL, fn(*mut u8))(t);
    }
}

fn save_brightness() {
    let r = uk::ram();
    if r.flash_prev_saved == 0 {
        r.flash_prev = prop(PROP_BRIGHTNESS) as u16;
        r.flash_prev_saved = 1;
    }
    set(PROP_BRIGHTNESS, u32::from(r.flash_level.min(LEVELS - 1)));
}

fn restore_brightness() {
    let r = uk::ram();
    if r.flash_prev_saved != 0 {
        set(PROP_BRIGHTNESS, u32::from(r.flash_prev));
        r.flash_prev_saved = 0;
    }
}

#[inline(never)]
fn apply_look(show_badge: bool, apply_hw: bool) {
    let r = uk::ram();
    let root = r.flash_root as Obj;
    if root.is_null() {
        return;
    }
    let ci = usize::from(r.flash_color) % COLORS.len();
    let lv = r.flash_level.min(LEVELS - 1);
    style(root, LV_STYLE_BG_COLOR, COLORS[ci].0, 0);
    if apply_hw {
        set(PROP_BRIGHTNESS, u32::from(lv));
    }

    let badge = r.flash_hint as Obj;
    if badge.is_null() || !show_badge {
        return;
    }
    let name = COLORS[ci].1;
    let n = name.len() - 1;
    let mut buf = [0u8; 40];
    buf[..n].copy_from_slice(&name[..n]);
    let suffix = [b' ', 0xC2, 0xB7, b' ', b'1' + lv, b'/', b'0' + LEVELS, 0]; // " · N/5\0"
    buf[n..n + suffix.len()].copy_from_slice(&suffix);
    let txt = wp2_stub::shade::child(badge, 0);
    set_text(txt, &buf);
    show(badge, true);
    stop_timer();
    r.flash_timer = call!(LV_TIMER_CREATE, fn(extern "C" fn(*mut u8), u32, usize) -> *mut u8)(
        hide_badge,
        1500,
        0,
    ) as u32;
}

extern "C" fn hide_badge(timer: *mut u8) {
    let _ = unsafe { *(timer.add(TIMER_USER_DATA) as *const usize) };
    call!(LV_TIMER_DEL, fn(*mut u8))(timer);
    let r = uk::ram();
    r.flash_timer = 0;
    let badge = r.flash_hint as Obj;
    if !badge.is_null() {
        show(badge, false);
    }
}

extern "C" fn tapped(_event: *mut u8) {
    let r = uk::ram();
    r.flash_color = (r.flash_color + 1) % COLORS.len() as u8;
    apply_look(true, true);
}

fn step_level(delta: i32) {
    let r = uk::ram();
    let cur = i32::from(r.flash_level.min(LEVELS - 1));
    let next = (cur + delta).clamp(0, i32::from(LEVELS - 1)) as u8;
    r.flash_level = next;
    apply_look(true, true);
}

extern "C" fn crown(event: *mut u8) {
    let moved = call!(LV_EVENT_GET_PARAM, fn(*mut u8) -> *const i32)(event);
    let Some(&delta) = (unsafe { moved.as_ref() }) else { return };
    if delta.abs() >= STEP {
        step_level(delta.signum());
    }
}

#[inline(never)]
fn build(parent: Obj) {
    let r = uk::ram();
    let root = boxed(parent, 466, 466, 0, COLORS[usize::from(r.flash_color) % COLORS.len()].0);
    align(root, CENTER, 0, 0);
    on_click(root, tapped, 0);
    call!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(
        root, crown, CROWN, 0,
    );
    call!(LV_DISP_ADD_KNOB_OBJ, fn(Obj))(root);

    let badge = boxed(root, 240, 46, 23, 0x1082); // темно-сіра напівпрозора плашка
    style(badge, LV_STYLE_BG_OPA, 170, 0);
    align(badge, TOP_MID, 0, 366);
    let txt = label(badge, &TEXT24, BADGE_TEXT[0]);
    style(txt, LV_STYLE_TEXT_COLOR, 0xFFFF, 0);
    align(txt, CENTER, 0, 0);

    r.flash_root = root as u32;
    r.flash_hint = badge as u32;
    let _ = AUTO;
    apply_look(false, false);
}

#[unsafe(no_mangle)]
pub extern "C" fn uk_flashlight(view: u32, event: u32, data: *mut c_void) -> i32 {
    match event {
        PRELOAD => return call!(VIEW_LAYOUT, fn(u32) -> i32)(view),
        LAYOUT if !data.is_null() => {
            let parent = call!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
            build(parent);
        }
        FOCUS => {
            save_brightness();
            wake_lock(true);
            apply_look(true, true);
        }
        DEFOCUS => {
            stop_timer();
            wake_lock(false);
            restore_brightness();
        }
        PAINT => apply_look(false, false),
        KEY if !data.is_null() => {
            let key = unsafe { *(data as *const u32) };
            let done = unsafe { (data as *mut u8).add(4) };
            if key == KEY_CROWN_CW {
                step_level(1);
                unsafe { *done = 1 };
            } else if key == KEY_CROWN_CCW {
                step_level(-1);
                unsafe { *done = 1 };
            }
        }
        DELETE => {
            stop_timer();
            wake_lock(false);
            restore_brightness();
            let r = uk::ram();
            let root = core::mem::replace(&mut r.flash_root, 0) as Obj;
            r.flash_hint = 0;
            if !root.is_null() {
                call!(LV_OBJ_DEL, fn(Obj))(root);
            }
        }
        _ => {}
    }
    0
}

#[used]
static KEEP_FLASHLIGHT: extern "C" fn(u32, u32, *mut c_void) -> i32 = uk_flashlight;
