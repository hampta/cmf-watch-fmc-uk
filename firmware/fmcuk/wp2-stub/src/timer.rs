//! Справжній фоновий таймер (екран 0x61): продовжує рахувати після виходу на циферблат
//! і навіть у глибокому сні (через `period_task` і `CLOCK_MS`).

use core::ffi::c_void;
use core::mem::transmute;
use wp2_core::alarm::{due, next_ms};
use wp2_core::cards::{FOCUS, PRELOAD};
use wp2_core::stock::{
    MESSAGE_BOX, MESSAGE_EVENT, MESSAGE_STORE, MOTOR_OURS, MOTOR_PATTERNS, MOTOR_PLAY, MOTOR_STOP, MSGBOX_POPUP,
    PROP_MOTOR, WAKE_LOCK, WAKE_UNLOCK,
};
use wp2_stub::accent::system;
use wp2_stub::activity::{arc, INDICATOR, LV_STYLE_ARC_ROUNDED};
use wp2_stub::font::{TEXT24, TEXT28, TEXT32};
use wp2_stub::shade::{
    align, boxed, child, digits, label, on_click, set, set_text, style, Obj, CENTER, DELETE, LAYOUT, PAINT, PRESSED,
    SURFACE, SURFACE_HIGH, TOP_MID,
};
use wp2_stub::stock::*;
use wp2_stub::uk;

const REGISTER: usize = 0x101B_9F09;
const TIMER_LIGHT_ID: u32 = 0x145; // вільний id у sys_wake_lock
const DEFOCUS: u32 = 8;
const KEY: u32 = 13;
const CROWN: u32 = 0x2D;
const STEP: i32 = 60;
const TIMER_USER_DATA: usize = 12;
const RED: u32 = 0xD0C4;
const WHITE: u32 = 0xFFFF;
const SOFT: u32 = 0xA534;
const TRACK: u32 = 0x2124;

const PRESETS: [u16; 6] = [1, 3, 5, 10, 15, 30];
const RING_PATTERN: [u16; 6] = [450, 250, 3, 400, 8_000, 0];

const ACT_START: usize = 10;
const ACT_STOP: usize = 11;
const ACT_PLUS1: usize = 12;
const ACT_MINUS: usize = 13;
const ACT_PLUS: usize = 14;

#[repr(C)]
struct Ops {
    process: extern "C" fn(u32, u32, *mut c_void),
    check: extern "C" fn(u32, u32, *mut c_void) -> bool,
    timeout: extern "C" fn(u32, u32, *mut c_void) -> i32,
}

static TIMER_OPS: Ops = Ops { process, check, timeout };

macro_rules! call {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}

fn arm() {
    call!(REGISTER, fn(*const Ops, u32, u32) -> i32)(&TIMER_OPS, 0, 0);
}

fn deadline_u32() -> u32 {
    let end = uk::ram().timer_end_ms;
    if end == 0 {
        0
    } else {
        (end as u32) | 1
    }
}

extern "C" fn check(now: u32, _: u32, _: *mut c_void) -> bool {
    let r = uk::ram();
    due(r.timer_light_ms, now) || due(deadline_u32(), now)
}

extern "C" fn timeout(now: u32, _: u32, _: *mut c_void) -> i32 {
    let r = uk::ram();
    next_ms([deadline_u32(), r.timer_light_ms].into_iter(), now)
}

/// Працює у черзі фонових завдань прошивки (без LVGL і без файлової системи).
extern "C" fn process(now: u32, _: u32, _: *mut c_void) {
    let r = uk::ram();
    if due(r.timer_light_ms, now) {
        r.timer_light_ms = 0;
        call!(WAKE_UNLOCK, fn(u32))(TIMER_LIGHT_ID);
    }
    if r.timer_end_ms != 0 && uk::clock_ms() >= r.timer_end_ms {
        r.timer_end_ms = 0;
        r.timer_ringing = 1;
        if r.timer_light_ms == 0 {
            call!(WAKE_LOCK, fn(u32))(TIMER_LIGHT_ID);
        }
        r.timer_light_ms = now.wrapping_add(8_000) | 1;
        notify_done();
        ring();
    }
}

fn notify_done() {
    let title = "Таймер".as_bytes();
    let body = "Час вийшов!".as_bytes();
    let mut msg = [0u8; 64];
    msg[6] = title.len() as u8;
    msg[7..7 + title.len()].copy_from_slice(title);
    let body_at = 7 + title.len();
    msg[body_at..body_at + body.len()].copy_from_slice(body);
    let total = (body_at + body.len()) as u32;
    call!(MESSAGE_STORE, fn(*const u8, u32))(msg.as_ptr(), total);
    call!(MSGBOX_POPUP, fn(u16, usize) -> i32)(MESSAGE_BOX as u16, 0);
    call!(MESSAGE_EVENT, fn(u32, u32, u32))(0x16, 0, 0);
}

fn ring() {
    set(PROP_MOTOR, MOTOR_STOP);
    unsafe { ((MOTOR_PATTERNS + 12 * MOTOR_OURS) as *mut [u16; 6]).write_volatile(RING_PATTERN) };
    call!(MOTOR_PLAY, fn(u32, u32, u32) -> i32)(0, wp2_core::vibration::plain(255), MOTOR_OURS);
    uk::note_buzz(RING_PATTERN[4]);
}

fn start_timer(secs: u32) {
    let r = uk::ram();
    r.timer_total_sec = secs.max(1);
    r.timer_end_ms = uk::clock_ms().saturating_add(u64::from(r.timer_total_sec) * 1000) | 1;
    r.timer_ringing = 0;
    arm();
}

fn stop_timer() {
    let r = uk::ram();
    r.timer_end_ms = 0;
    r.timer_ringing = 0;
    let _ = uk::stop_motor();
    arm();
}

fn format_mmss(secs: u32, buf: &mut [u8; 16]) -> &[u8] {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    let mut at = 0usize;
    if h != 0 {
        buf[at] = b'0' + (h as u8).min(9);
        buf[at + 1] = b':';
        at += 2;
    }
    let md = digits(m as u8);
    let sd = digits(s as u8);
    buf[at..at + 6].copy_from_slice(&[md[0], md[1], b':', sd[0], sd[1], 0]);
    &buf[..at + 6]
}

fn stop_lv_timer() {
    let t = core::mem::replace(&mut uk::ram().timer_lv, 0) as *mut u8;
    if !t.is_null() {
        call!(LV_TIMER_DEL, fn(*mut u8))(t);
    }
}

fn start_lv_timer() {
    stop_lv_timer();
    if uk::ram().timer_end_ms != 0 {
        uk::ram().timer_lv = call!(LV_TIMER_CREATE, fn(extern "C" fn(*mut u8), u32, usize) -> *mut u8)(
            lv_tick, 500, 0,
        ) as u32;
    }
}

extern "C" fn lv_tick(timer: *mut u8) {
    let _ = unsafe { *(timer.add(TIMER_USER_DATA) as *const usize) };
    let r = uk::ram();
    let root = r.timer_root as Obj;
    if root.is_null() {
        stop_lv_timer();
        return;
    }
    if r.timer_end_ms == 0 || uk::timer_left_sec() == 0 {
        stop_lv_timer();
        rebuild(root);
        return;
    }
    update_running(root);
}

#[inline(never)]
fn clear_children(root: Obj) {
    let count = call!(LV_OBJ_GET_CHILD_CNT, fn(Obj) -> u32)(root);
    for _ in 0..count {
        call!(LV_OBJ_DEL, fn(Obj))(child(root, -1));
    }
}

#[inline(never)]
fn build_idle(root: Obj) {
    let (on, ink) = system();
    let preset = uk::ram().timer_preset_min.clamp(1, 180);
    uk::ram().timer_preset_min = preset;

    let title = label(root, &TEXT24, "Таймер\0".as_bytes());
    style(title, LV_STYLE_TEXT_COLOR, SOFT, 0);
    align(title, TOP_MID, 0, 26);

    let mut buf = [0u8; 16];
    let readout = label(root, &TEXT32, format_mmss(u32::from(preset) * 60, &mut buf));
    style(readout, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(readout, TOP_MID, 0, 74);

    let minus = boxed(root, 56, 56, 28, SURFACE);
    align(minus, TOP_MID, -112, 66);
    style(minus, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let ml = label(minus, &TEXT32, "-\0".as_bytes());
    style(ml, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(ml, CENTER, 0, 0);
    on_click(minus, tapped, ACT_MINUS);

    let plus = boxed(root, 56, 56, 28, SURFACE);
    align(plus, TOP_MID, 112, 66);
    style(plus, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let pl = label(plus, &TEXT32, "+\0".as_bytes());
    style(pl, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(pl, CENTER, 0, 0);
    on_click(plus, tapped, ACT_PLUS);

    for (i, &mins) in PRESETS.iter().enumerate() {
        let col = (i % 3) as i32;
        let row = (i / 3) as i32;
        let active = preset == mins;
        let pill = boxed(root, 102, 54, 27, if active { on.into() } else { SURFACE });
        align(pill, CENTER, (col - 1) * 114, -4 + row * 68);
        style(pill, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
        let mut pbuf = [0u8; 16];
        let mut at = 0usize;
        if mins >= 10 {
            pbuf[at] = b'0' + (mins / 10) as u8;
            at += 1;
        }
        pbuf[at] = b'0' + (mins % 10) as u8;
        at += 1;
        let suf = " хв\0".as_bytes();
        pbuf[at..at + suf.len()].copy_from_slice(suf);
        let lbl = label(pill, &TEXT24, &pbuf[..at + suf.len()]);
        style(lbl, LV_STYLE_TEXT_COLOR, if active { ink.into() } else { WHITE }, 0);
        align(lbl, CENTER, 0, 0);
        on_click(pill, tapped, i);
    }

    let start = boxed(root, 210, 58, 29, on.into());
    align(start, TOP_MID, 0, 366);
    let sl = label(start, &TEXT28, "Старт\0".as_bytes());
    style(sl, LV_STYLE_TEXT_COLOR, ink.into(), 0);
    align(sl, CENTER, 0, 0);
    on_click(start, tapped, ACT_START);
}

#[inline(never)]
fn build_running(root: Obj) {
    let (on, _) = system();
    let ring = arc(root, 466, 12, 270, 360, 0);
    for part in [0, INDICATOR] {
        style(ring, LV_STYLE_ARC_ROUNDED, 1, part);
    }
    style(ring, LV_STYLE_ARC_COLOR, TRACK, 0);
    style(ring, LV_STYLE_ARC_COLOR, on.into(), INDICATOR);
    align(ring, CENTER, 0, 0);

    let title = label(root, &TEXT24, "Таймер у фоні\0".as_bytes());
    style(title, LV_STYLE_TEXT_COLOR, SOFT, 0);
    align(title, TOP_MID, 0, 68);

    let time = label(root, &TEXT32, b"00:00\0");
    style(time, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(time, CENTER, 0, -22);

    let hint = label(root, &TEXT24, "Можна вийти на екран\0".as_bytes());
    style(hint, LV_STYLE_TEXT_COLOR, SOFT, 0);
    align(hint, CENTER, 0, 42);

    let plus1 = boxed(root, 128, 56, 28, SURFACE);
    align(plus1, TOP_MID, -74, 336);
    style(plus1, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let p1l = label(plus1, &TEXT24, "+1 хв\0".as_bytes());
    style(p1l, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(p1l, CENTER, 0, 0);
    on_click(plus1, tapped, ACT_PLUS1);

    let stop = boxed(root, 128, 56, 28, RED);
    align(stop, TOP_MID, 74, 336);
    let stl = label(stop, &TEXT24, "Стоп\0".as_bytes());
    style(stl, LV_STYLE_TEXT_COLOR, WHITE, 0);
    align(stl, CENTER, 0, 0);
    on_click(stop, tapped, ACT_STOP);

    update_running(root);
}

#[inline(never)]
fn update_running(root: Obj) {
    let left = uk::timer_left_sec();
    let total = uk::ram().timer_total_sec.max(1);
    let pct = ((u64::from(left) * 100) / u64::from(total)).min(100) as i32;
    call!(LV_ARC_SET_VALUE, fn(Obj, i32))(child(root, 0), pct);
    let mut buf = [0u8; 16];
    set_text(child(root, 2), format_mmss(left, &mut buf));
}

#[inline(never)]
fn rebuild(root: Obj) {
    stop_lv_timer();
    clear_children(root);
    if uk::ram().timer_end_ms != 0 {
        build_running(root);
        start_lv_timer();
    } else {
        build_idle(root);
    }
}

fn step_preset(delta: i32) {
    let r = uk::ram();
    if r.timer_end_ms != 0 {
        return;
    }
    let next = (i32::from(r.timer_preset_min) + delta).clamp(1, 180) as u16;
    if next != r.timer_preset_min {
        r.timer_preset_min = next;
        let root = r.timer_root as Obj;
        if !root.is_null() {
            rebuild(root);
        }
    }
}

extern "C" fn crown(event: *mut u8) {
    let moved = call!(LV_EVENT_GET_PARAM, fn(*mut u8) -> *const i32)(event);
    let Some(&delta) = (unsafe { moved.as_ref() }) else { return };
    if delta.abs() >= STEP {
        step_preset(delta.signum());
    }
}

extern "C" fn tapped(event: *mut u8) {
    let id = call!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(event);
    let r = uk::ram();
    match id {
        0..6 => {
            r.timer_preset_min = PRESETS[id];
        }
        ACT_MINUS => {
            step_preset(-1);
            return;
        }
        ACT_PLUS => {
            step_preset(1);
            return;
        }
        ACT_START => {
            start_timer(u32::from(r.timer_preset_min.clamp(1, 180)) * 60);
        }
        ACT_PLUS1 => {
            if r.timer_end_ms != 0 {
                r.timer_end_ms = r.timer_end_ms.saturating_add(60_000) | 1;
                r.timer_total_sec = r.timer_total_sec.saturating_add(60);
                arm();
                let root = r.timer_root as Obj;
                if !root.is_null() {
                    update_running(root);
                }
            }
            return;
        }
        ACT_STOP => {
            stop_timer();
        }
        _ => return,
    }
    let root = r.timer_root as Obj;
    if !root.is_null() {
        rebuild(root);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn uk_timer(view: u32, event: u32, data: *mut c_void) -> i32 {
    match event {
        PRELOAD => return call!(VIEW_LAYOUT, fn(u32) -> i32)(view),
        LAYOUT if !data.is_null() => {
            let parent = call!(LV_DISP_GET_SCR_ACT, fn(Obj) -> Obj)(unsafe { *(data as *const Obj) });
            let root = boxed(parent, 466, 466, 0, 0);
            align(root, CENTER, 0, 0);
            call!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(
                root, crown, CROWN, 0,
            );
            call!(LV_DISP_ADD_KNOB_OBJ, fn(Obj))(root);
            uk::ram().timer_root = root as u32;
            rebuild(root);
        }
        FOCUS => {
            let _ = uk::stop_motor();
            let root = uk::ram().timer_root as Obj;
            if !root.is_null() {
                rebuild(root);
            }
        }
        PAINT => {
            let root = uk::ram().timer_root as Obj;
            if !root.is_null() && uk::ram().timer_end_ms != 0 {
                update_running(root);
            }
        }
        DEFOCUS => stop_lv_timer(),
        KEY if !data.is_null() => {
            let key = unsafe { *(data as *const u32) };
            let done = unsafe { (data as *mut u8).add(4) };
            if key == KEY_CROWN_CW {
                step_preset(1);
                unsafe { *done = 1 };
            } else if key == KEY_CROWN_CCW {
                step_preset(-1);
                unsafe { *done = 1 };
            }
        }
        DELETE => {
            stop_lv_timer();
            let root = core::mem::replace(&mut uk::ram().timer_root, 0) as Obj;
            if !root.is_null() {
                call!(LV_OBJ_DEL, fn(Obj))(root);
            }
        }
        _ => {}
    }
    0
}

#[used]
static KEEP_TIMER: extern "C" fn(u32, u32, *mut c_void) -> i32 = uk_timer;

