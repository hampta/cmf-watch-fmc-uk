//! Оверлеї поверх тренування (100..=105) і запущеного таймера (0x63), плюс блокування дотику.
//!
//! Стокова прошивка не дозволяє перейти зі сторінки тренування чи таймера, не зупинивши їх.
//! Тому список сповіщень (22, змах угору) і шторка (1, змах униз) відкриваються поверх через
//! `VIEW_CREATE(..., SHOWN)` без додавання у стос. Кнопка, жест праворуч і згасання екрана
//! прибирають оверлей. Коли активне блокування екрана (`uk::ram().touch_locked`), жести й дотики
//! блокуються до подвійного натискання коліщатка.

use core::mem::transmute;
use wp2_core::stock::KEY_CROWN_PRESS;
use wp2_stub::key;
use wp2_stub::swipe::Gesture;
use wp2_stub::uk::{self, is_pinned, part_on, stack_top, PART_LOCK, PART_WORKOUT};

use crate::{color, sound};

const SHADE: u16 = 1;
const MESSAGES: u16 = 22;
const KEY_BACK: u32 = 0xFFFF_0071; // жест праворуч

const VIEW_CREATE: usize = 0x101D_72F5;
const VIEW_DELETE: usize = 0x101D_7313;
const VIEW_FOCUSED: usize = 0x1018_C045;
const SHOWN: u32 = 2;

const WAIT_RELEASE: usize = 0x101D_7359;
const STOCK_GESTURE: *const Gesture = 0x101F_D85C as *const _;
const STOCK_TIMEOUT: usize = 0x1005_D969;

const DIRECTION: usize = 0x21;
const DOWN: u8 = 1;
const UP: u8 = 2;

fn focused() -> u16 {
    let f: extern "C" fn() -> u32 = unsafe { transmute(VIEW_FOCUSED) };
    f() as u16
}

fn overlay_on_top() -> Option<u16> {
    let top = stack_top()?;
    let focus = focused();
    if is_pinned(top) && (focus == MESSAGES || focus == SHADE) {
        Some(focus)
    } else {
        None
    }
}

pub fn open_overlay(view: u16) {
    let create: extern "C" fn(u32, *const u8, u32) -> i32 = unsafe { transmute(VIEW_CREATE) };
    uk::ram().overlay = view as u8;
    create(view.into(), core::ptr::null(), SHOWN);
}

fn close_overlay(view: u16) {
    let delete: extern "C" fn(u32) -> i32 = unsafe { transmute(VIEW_DELETE) };
    uk::ram().overlay = 0;
    delete(view.into());
}

fn wait_release() {
    let wait: extern "C" fn() = unsafe { transmute(WAIT_RELEASE) };
    wait();
}

pub static GESTURE: Gesture = Gesture { begin, scroll, end };

extern "C" fn begin(touch: *mut u8) -> i32 {
    let _ = uk::stop_motor();
    sound::stop();
    if part_on(PART_LOCK) && uk::ram().touch_locked != 0 {
        wait_release();
        return -1;
    }
    if part_on(PART_WORKOUT) {
        let dir = unsafe { *touch.add(DIRECTION) };
        if is_pinned(focused()) && stack_top().is_some_and(is_pinned) {
            if dir == UP {
                wait_release();
                open_overlay(MESSAGES);
                return -1;
            } else if dir == DOWN {
                wait_release();
                open_overlay(SHADE);
                return -1;
            }
        }
    }
    unsafe { ((*STOCK_GESTURE).begin)(touch) }
}

extern "C" fn scroll(touch: *mut u8) {
    if part_on(PART_LOCK) && uk::ram().touch_locked != 0 {
        return;
    }
    unsafe { ((*STOCK_GESTURE).scroll)(touch) }
}

extern "C" fn end(touch: *mut u8) {
    if part_on(PART_LOCK) && uk::ram().touch_locked != 0 {
        return;
    }
    unsafe { ((*STOCK_GESTURE).end)(touch) }
}

/// Кнопка й жести, яких не взяв сам екран.
pub extern "C" fn key(view: u32, key: u32) -> u32 {
    if matches!(key, KEY_CROWN_PRESS | KEY_BACK) {
        let _ = uk::stop_motor();
        sound::stop();
    }
    if part_on(PART_LOCK) && uk::ram().touch_locked != 0 {
        if key == KEY_CROWN_PRESS {
            // подвійне натискання коліщатка знімає блокування у wp2_key
            return key::wp2_key(view, key);
        }
        if key == KEY_BACK {
            wait_release();
            return 0;
        }
    }
    if matches!(key, KEY_CROWN_PRESS | KEY_BACK) {
        if let Some(ov) = overlay_on_top() {
            if view == u32::from(ov) {
                wait_release();
                close_overlay(ov);
                return 0;
            }
        }
        if color::back() || sound::back() {
            wait_release();
            return 0;
        }
    }
    key::wp2_key(view, key)
}

/// Екран згас: спершу прибираємо оверлей, якщо він був відкритий поверх тренування або таймера.
#[unsafe(no_mangle)]
pub extern "C" fn uk_timeout(a: u32, b: u32, c: u32, d: u32) -> u32 {
    if let Some(ov) = overlay_on_top() {
        close_overlay(ov);
    }
    let stock: extern "C" fn(u32, u32, u32, u32) -> u32 = unsafe { transmute(STOCK_TIMEOUT) };
    stock(a, b, c, d)
}

#[used]
static TIMEOUT: extern "C" fn(u32, u32, u32, u32) -> u32 = uk_timeout;
