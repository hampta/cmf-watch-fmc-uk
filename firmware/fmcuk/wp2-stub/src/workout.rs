//! Сповіщення під час тренування. Стокова прошивка на екранах тренування не слухає жестів угору й униз, тож до списку
//! сповіщень звідти не дістатися, а перейти до іншого екрана означає закінчити тренування: його починає й зупиняє
//! сам екран.
//!
//! Тому список (екран 22) відкривається поверх тренування, як вікно повідомлення чи дзвінка: змах угору чи вниз показує
//! його, кнопка, жест назад і згаслий екран прибирають. У стос екранів він не потрапляє, і тренування триває.

use core::mem::transmute;
use wp2_core::stock::KEY_CROWN_PRESS;
use wp2_stub::key;
use wp2_stub::swipe::Gesture;

use crate::color;

const MESSAGES: u16 = 22;
const KEY_BACK: u32 = 0xFFFF_0071; // жест праворуч

// view_manager.h: створити екран поверх інших, прибрати його, який зараз угорі
const VIEW_CREATE: usize = 0x101D_72F5;
const VIEW_DELETE: usize = 0x101D_7313;
const VIEW_FOCUSED: usize = 0x1018_C045;
const SHOWN: u32 = 2;

/// дотик до кінця жесту вже нічого не натисне
const WAIT_RELEASE: usize = 0x101D_7359;
const STOCK_GESTURE: *const Gesture = 0x101F_D85C as *const _;
const STOCK_TIMEOUT: usize = 0x1005_D969;

/// input_dev_t: напрямок руху пальця
const DIRECTION: usize = 0x21;
const DOWN: u8 = 1;
const UP: u8 = 2;

/// стос екранів: записи по 16 байтів, за ними їхня кількість
const STACK: *const Screen = 0x3804_38E4 as *const _;
const DEPTH: *const u8 = (0x3804_38E4 + 0xA0) as *const _;

#[repr(C)]
struct Screen {
    /// циферблат із сусідніми екранами, серед яких є і список сповіщень
    group: u32,
    _unused: [u32; 2],
    id: u16,
}

/// Верхній екран стосу; `None`, якщо це циферблат.
fn stack_top() -> Option<u16> {
    let top = usize::from(unsafe { DEPTH.read_volatile() }).checked_sub(1)?;
    let screen = unsafe { &*STACK.add(top) };
    (screen.group == 0).then_some(screen.id)
}

fn focused() -> u16 {
    let focused: extern "C" fn() -> u32 = unsafe { transmute(VIEW_FOCUSED) };
    focused() as u16
}

fn is_workout(screen: u16) -> bool {
    (100..=105).contains(&screen)
}

/// Чи відкрито список поверх тренування (або того, що його змінило), а не біля циферблата.
fn list_on_top() -> bool {
    focused() == MESSAGES && stack_top().is_some_and(|screen| screen != MESSAGES)
}

fn open_list() {
    let create: extern "C" fn(u32, *const u8, u32) -> i32 = unsafe { transmute(VIEW_CREATE) };
    create(MESSAGES.into(), core::ptr::null(), SHOWN);
}

fn close_list() {
    let delete: extern "C" fn(u32) -> i32 = unsafe { transmute(VIEW_DELETE) };
    delete(MESSAGES.into());
}

fn wait_release() {
    let wait: extern "C" fn() = unsafe { transmute(WAIT_RELEASE) };
    wait();
}

pub static GESTURE: Gesture = Gesture { begin, scroll, end };

/// Палець почав рухатися.
extern "C" fn begin(touch: *mut u8) -> i32 {
    let up_or_down = matches!(unsafe { *touch.add(DIRECTION) }, DOWN | UP);
    if up_or_down && is_workout(focused()) && stack_top().is_some_and(is_workout) {
        wait_release();
        open_list();
        return -1;
    }
    unsafe { ((*STOCK_GESTURE).begin)(touch) }
}

extern "C" fn scroll(touch: *mut u8) {
    unsafe { ((*STOCK_GESTURE).scroll)(touch) }
}

extern "C" fn end(touch: *mut u8) {
    unsafe { ((*STOCK_GESTURE).end)(touch) }
}

/// Кнопка й жести, яких не взяв сам екран.
pub extern "C" fn key(view: u32, key: u32) -> u32 {
    if matches!(key, KEY_CROWN_PRESS | KEY_BACK) && view == MESSAGES.into() && list_on_top() {
        wait_release();
        close_list();
        return 0;
    }
    if matches!(key, KEY_CROWN_PRESS | KEY_BACK) && color::back() {
        wait_release();
        return 0;
    }
    key::wp2_key(view, key)
}

/// Екран згас: стокова прошивка повертається на циферблат або лишає тренування. На цю функцію вказує src/program.py.
#[unsafe(no_mangle)]
pub extern "C" fn uk_timeout(a: u32, b: u32, c: u32, d: u32) -> u32 {
    if list_on_top() {
        close_list();
    }
    let stock: extern "C" fn(u32, u32, u32, u32) -> u32 = unsafe { transmute(STOCK_TIMEOUT) };
    stock(a, b, c, d)
}

/// у коді FMC на `uk_timeout` ніхто не посилається, і без цього рядка компонувальник її викине
#[used]
static TIMEOUT: extern "C" fn(u32, u32, u32, u32) -> u32 = uk_timeout;
