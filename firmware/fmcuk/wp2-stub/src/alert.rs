//! Повітряна тривога, швидкі загрози (балістика, КАБ, БПЛА) та відбій.
//! Діє і в режимі «Не турбувати», і з вимкненою вібрацією. Антиспам дублікатів працює разом з `history.rs`.

use core::mem::transmute;
use wp2_core::air_alert::{self, Alert};
use wp2_core::notes::{ENTRIES, ENTRY};
use wp2_core::stock::{MOTOR_OURS, MOTOR_PATTERNS, MOTOR_PLAY, MOTOR_STOP, PROP_MOTOR};
use wp2_core::vibration::plain;
use wp2_stub::uk::{self, part_on, PART_ALERT};
use wp2_stub::{notes, shade};

use crate::{history, messages, threats};

const MESSAGE_BOX: u32 = 0x105;
const LIST: *const [[u8; ENTRY]; ENTRIES] = 0x3800_BFD4 as *const _;
const TITLE: usize = 8;
const BODY: usize = 0x44;

const FULL: u32 = 255;
// поштовх, перерва, кількість, пауза між серіями, усього, мс
const RAID: [u16; 6] = [1000, 250, 4, 500, 10_000, 0];
const BALLISTIC: [u16; 6] = [220, 100, 5, 250, 9_000, 0];
const THREAT: [u16; 6] = [300, 120, 4, 350, 8_000, 0];
const CLEAR: [u16; 6] = [250, 150, 2, 250, 650, 0];

/// Своя вібрація для найновішого повідомлення, якщо вона йому потрібна.
fn newest(mid: u32) -> Option<Alert> {
    if mid != MESSAGE_BOX || !part_on(PART_ALERT) {
        return None;
    }
    let entry = unsafe { &*LIST }.iter().find(|entry| entry[0] == 1)?;
    air_alert::read_filtered(&entry[TITLE..BODY], &entry[BODY..], uk::alert_channels(), uk::alert_city())
        .filter(|alert| *alert != Alert::Threat || threats::buzz())
}

/// Відкриття вікна повідомлення.
pub extern "C" fn popup(mid: u32) -> u32 {
    // повтор лише оновлює час у списку: ні вікна, ні вібрації
    if mid == MESSAGE_BOX && history::repeated() {
        return 0;
    }
    let alert = newest(mid);
    let off_wrist_skip = alert.is_none()
        && part_on(uk::PART_POWER)
        && uk::ram().off_wrist_eco != 0
        && uk::ram().timer_ringing == 0;
    if mid == MESSAGE_BOX && off_wrist_skip {
        messages::refresh();
        return 0;
    }
    let result = notes::wp2_popup(mid);
    messages::refresh();
    if let Some(alert) = alert {
        play(match alert {
            Alert::Ballistic => BALLISTIC,
            Alert::Raid => RAID,
            Alert::Threat => THREAT,
            Alert::Clear => CLEAR,
        });
        crate::sound::trigger(alert);
    }
    result
}

/// Вібрація вікна, його номер у r4: для тривоги вона вже своя.
#[unsafe(naked)]
pub unsafe extern "C" fn buzz() {
    core::arch::naked_asm!(
        "push {{r0, r1, r2, lr}}",
        "mov r0, r4",
        "bl {ours}",
        "cmp r0, #0",
        "pop {{r0, r1, r2, lr}}",
        "it ne",
        "bxne lr",
        "b.w {stock}",
        ours = sym ours,
        stock = sym notes::wp2_buzz,
    )
}

extern "C" fn ours(mid: u32) -> u32 {
    // таймер уже вібрує сам
    let timer = mid == MESSAGE_BOX && uk::ram().timer_ringing != 0 && uk::tick_ms() < uk::ram().buzz_until;
    (timer || newest(mid).is_some()).into()
}

fn play(pattern: [u16; 6]) {
    shade::set(PROP_MOTOR, MOTOR_STOP);
    unsafe { ((MOTOR_PATTERNS + 12 * MOTOR_OURS) as *mut [u16; 6]).write_volatile(pattern) };
    let play: extern "C" fn(u32, u32, u32) -> i32 = unsafe { transmute(MOTOR_PLAY as usize) };
    play(0, plain(FULL), MOTOR_OURS);
    uk::note_buzz(pattern[4]);
}
