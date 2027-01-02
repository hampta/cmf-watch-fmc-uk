//! Звуковий сигнал на балістику / тривогу через динамік годинника (`AUDIO_TRACK_*` на `ui_service`)
//! з налаштуванням **Налаштування → Звук тривоги** (`/NAND:/wp2apps/asnd.cfg`).

use core::mem::transmute;
use core::ptr::read_volatile;
use wp2_core::air_alert::Alert;
use wp2_core::stock::{
    AUDIO_CFG, AUDIO_STREAM_TYPE, AUDIO_TRACK_CREATE, AUDIO_TRACK_DESTROY, AUDIO_TRACK_GET_STREAM,
    AUDIO_TRACK_SET_VOLUME, AUDIO_TRACK_START, AUDIO_TRACK_STOP, AUDIO_TRACK_WRITE, HR_WEAR, LV_DISP_ADD_KNOB_OBJ,
    LV_EVENT_GET_USER_DATA, LV_OBJ_ADD_EVENT_CB, LV_OBJ_ADD_FLAG, LV_OBJ_DEL, LV_STYLE_BG_COLOR, LV_STYLE_BG_OPA,
    LV_STYLE_TEXT_COLOR, LV_TIMER_CREATE, LV_TIMER_DEL, RTC_GET_TIME, STREAM_GET_SPACE, WAKE_LOCK, WAKE_UNLOCK,
};
use wp2_stub::accent::system;
use wp2_stub::font::{TEXT24, TEXT28};
use wp2_stub::settings::{self, rec, TextRec};
use wp2_stub::shade::{align, boxed, label, on_click, style, Obj, CENTER, ON_SURFACE, PRESSED, SURFACE, SURFACE_HIGH, TOP_MID};
use wp2_stub::stock::{read_file, write_file};
use wp2_stub::uk::{self, part_on, PART_ALERT_SOUND};

const CFG_PATH: &[u8] = b"/NAND:/wp2apps/asnd.cfg\0";
const WAKE_ID: u32 = uk::WAKE_SOUND;
const GET_DND: usize = 0x100E_16A1;
const SCROLL_DIR: usize = 0x101C_6475;
const VERTICAL: u32 = 12;
const SCROLLABLE: u32 = 1 << 4;
const DELETED: u32 = 33;
const PARENT: usize = 4;
const USER_DATA: usize = 0x10;
const SUBTITLE: i32 = 2;
const HAPTIC_ICON: usize = 7;

const SAMPLE_RATE: u32 = 16_000;
const CHUNK_SAMPLES: usize = 256; // 16 мс

const KIND_BALLISTIC: u8 = 1;
const KIND_THREAT: u8 = 2;
const KIND_RAID: u8 = 3;
const KIND_CLEAR: u8 = 4;

const ACT_WHEN: usize = 10;
const ACT_VOL: usize = 11;
const ACT_TEST: usize = 12;

static TITLE: TextRec = rec("Звук тривоги\0".as_bytes());
static WHEN_NAMES: [TextRec; 5] = [
    rec("Вимкнено\0".as_bytes()),
    rec("Завжди\0".as_bytes()),
    rec("Вночі 23–07\0".as_bytes()),
    rec("Крім DND\0".as_bytes()),
    rec("Вночі / знято\0".as_bytes()),
];

const WHEN_PILLS: [&[u8]; 5] = [
    "Коли: Вимкнено\0".as_bytes(),
    "Коли: Завжди\0".as_bytes(),
    "Коли: Вночі 23–07\0".as_bytes(),
    "Коли: Крім DND\0".as_bytes(),
    "Коли: Вночі / знято\0".as_bytes(),
];

const TRIG_LABELS: [&[u8]; 4] = [
    "Балістика\0".as_bytes(),
    "Ракети / БПЛА / КАБ\0".as_bytes(),
    "Повітряна тривога\0".as_bytes(),
    "Відбій тривоги\0".as_bytes(),
];

const VOL_LABELS: [&[u8]; 3] = ["Тихо\0".as_bytes(), "Середня\0".as_bytes(), "Гучно\0".as_bytes()];

macro_rules! call {
    ($addr:expr, fn($($t:ty),*) $(-> $r:ty)?) => {
        unsafe { transmute::<usize, extern "C" fn($($t),*) $(-> $r)?>($addr as usize) }
    };
}

fn word(o: Obj, at: usize) -> Obj {
    unsafe { *(o.add(at) as *const Obj) }
}

fn load_cfg() -> [u8; 3] {
    let r = uk::ram();
    if r.snd_cfg[3] != 0 {
        return [r.snd_cfg[0], r.snd_cfg[1], r.snd_cfg[2]];
    }
    let mut raw = [0u8; 8];
    let n = read_file(CFG_PATH, &mut raw);
    let cfg = if n == 8
        && raw[0..4] == *b"UKAS"
        && raw[4] <= 15
        && raw[5] <= 4
        && (1..=3).contains(&raw[6])
        && raw[7] == !(raw[4] ^ raw[5] ^ raw[6])
    {
        [raw[4], raw[5], raw[6]]
    } else {
        let def = unsafe { read_volatile(&raw const uk::uk_default_sound) };
        [def[0] & 15, def[1].min(4), def[2].clamp(1, 3)]
    };
    r.snd_cfg = [cfg[0], cfg[1], cfg[2], 1];
    cfg
}

fn save_cfg(triggers: u8, when: u8, vol: u8) {
    let t = triggers & 15;
    let w = when.min(4);
    let v = vol.clamp(1, 3);
    uk::ram().snd_cfg = [t, w, v, 1];
    let data = [b'U', b'K', b'A', b'S', t, w, v, !(t ^ w ^ v)];
    write_file(CFG_PATH, &data);
}

fn is_night() -> bool {
    let mut t = [0u8; 16];
    call!(RTC_GET_TIME, fn(*mut u8))(t.as_mut_ptr());
    let hour = t[2];
    let year = u16::from_le_bytes([t[6], t[7]]);
    year >= 2024 && (hour >= 23 || hour < 7)
}

fn dnd_on() -> bool {
    let mut dnd = 0u32;
    call!(GET_DND, fn(*mut u32) -> i32)(&mut dnd);
    dnd != 0
}

fn should_play(kind: u8, triggers: u8, when: u8) -> bool {
    if !part_on(PART_ALERT_SOUND) || kind == 0 || kind > 4 {
        return false;
    }
    if triggers & (1 << (kind - 1)) == 0 {
        return false;
    }
    match when {
        0 => false,
        1 => true,
        2 => is_night(),
        3 => !dnd_on(),
        4 => is_night() || unsafe { read_volatile(HR_WEAR as *const u8) } == 0,
        _ => false,
    }
}

pub fn trigger(alert: Alert) {
    let kind = match alert {
        Alert::Ballistic => KIND_BALLISTIC,
        Alert::Threat => KIND_THREAT,
        Alert::Raid => KIND_RAID,
        Alert::Clear => KIND_CLEAR,
    };
    let [triggers, when, _] = load_cfg();
    if should_play(kind, triggers, when) {
        start(kind, false);
    }
}

pub fn stop() {
    let r = uk::ram();
    let timer = core::mem::replace(&mut r.snd_timer, 0) as *mut u8;
    if !timer.is_null() {
        call!(LV_TIMER_DEL, fn(*mut u8))(timer);
    }
    let h = core::mem::replace(&mut r.snd_handle, 0);
    r.snd_stream = 0;
    r.snd_stop = 0;
    if h != 0 {
        call!(AUDIO_TRACK_STOP, fn(u32) -> i32)(h);
        call!(AUDIO_TRACK_DESTROY, fn(u32) -> i32)(h);
        call!(WAKE_UNLOCK, fn(u32))(WAKE_ID);
    }
}

fn max_level() -> u32 {
    let cfg = unsafe { read_volatile(AUDIO_CFG as *const u32) };
    if cfg == 0 {
        16
    } else {
        u32::from(unsafe { read_volatile((cfg + 2) as *const u8) })
    }
}

#[inline(never)]
fn start(kind: u8, is_test: bool) {
    stop();
    let h = call!(AUDIO_TRACK_CREATE, fn(u32, u32, u32, u32, u32, u32, u32) -> u32)(
        AUDIO_STREAM_TYPE,
        16,
        1,
        1,
        0,
        0,
        0,
    );
    if h == 0 {
        return;
    }
    let stream = call!(AUDIO_TRACK_GET_STREAM, fn(u32) -> u32)(h);
    if stream == 0 {
        call!(AUDIO_TRACK_DESTROY, fn(u32) -> i32)(h);
        return;
    }
    call!(AUDIO_TRACK_SET_VOLUME, fn(u32, u32) -> i32)(h, max_level());
    call!(AUDIO_TRACK_START, fn(u32) -> i32)(h);
    call!(WAKE_LOCK, fn(u32))(WAKE_ID);

    let total = if is_test {
        24_000
    } else {
        match kind {
            KIND_BALLISTIC => 96_000,
            KIND_THREAT | KIND_RAID => 80_000,
            _ => 19_200,
        }
    };
    let r = uk::ram();
    r.snd_handle = h;
    r.snd_stream = stream;
    r.snd_sample = 0;
    r.snd_total = total;
    r.snd_phase = 0;
    r.snd_kind = kind;
    r.snd_stop = 0;
    if !is_test {
        uk::note_buzz((total / 16) as u16);
    }
    r.snd_timer = call!(LV_TIMER_CREATE, fn(extern "C" fn(*mut u8), u32, usize) -> *mut u8)(tick, 20, 0) as u32;
}

fn tone_freq(kind: u8, pos: u32) -> u32 {
    match kind {
        KIND_BALLISTIC => {
            // 140 ms (2240) 2200 Hz, 140 ms 1500 Hz, 80 ms (1280) pause
            let m = pos % 5_760;
            if m < 2_240 {
                2_200
            } else if m < 4_480 {
                1_500
            } else {
                0
            }
        }
        KIND_THREAT => {
            // 200 ms (3200) 1950 Hz, 200 ms 1450 Hz, 250 ms (4000) pause
            let m = pos % 10_400;
            if m < 3_200 {
                1_950
            } else if m < 6_400 {
                1_450
            } else {
                0
            }
        }
        KIND_RAID => {
            // 1.25 s (20000) sweep 1200..2000 Hz
            let m = pos % 20_000;
            let tri = if m < 10_000 { m } else { 20_000 - m };
            1_200 + (tri * 800) / 10_000
        }
        _ => {
            // Clear: 250 ms 1600 Hz -> 350 ms 1250 Hz
            if pos < 4_000 {
                1_600
            } else if pos < 9_600 {
                1_250
            } else {
                0
            }
        }
    }
}

extern "C" fn tick(_timer: *mut u8) {
    let r = uk::ram();
    if r.snd_stop != 0 || r.snd_handle == 0 || r.snd_sample >= r.snd_total {
        stop();
        return;
    }
    // таймер іде раз на 20 мс і спізнюється, тож буфер щоразу доливаємо повний, інакше звук уривається
    for _ in 0..8 {
        if r.snd_sample >= r.snd_total || !fill() {
            return;
        }
    }
}

/// Шматок звуку; false, коли в буфері вже немає місця.
#[inline(never)]
fn fill() -> bool {
    let r = uk::ram();
    let space = call!(STREAM_GET_SPACE, fn(u32) -> i32)(r.snd_stream);
    if space < 4 {
        return false;
    }
    let max_samples = ((space as usize) / 2).min(CHUNK_SAMPLES);
    let left = (r.snd_total - r.snd_sample) as usize;
    let count = max_samples.min(left);
    let [_, _, vol] = load_cfg();
    let amp: i32 = match vol {
        1 => 3_500,
        2 => 8_000,
        _ => 13_500,
    };

    let mut pcm = [0u8; CHUNK_SAMPLES * 2];
    let mut phase = r.snd_phase;
    let base = r.snd_sample;
    let kind = r.snd_kind;
    for i in 0..count {
        let freq = tone_freq(kind, base + i as u32);
        let sample = if freq == 0 {
            0i16
        } else {
            let inc = (freq << 16) / SAMPLE_RATE;
            phase = phase.wrapping_add(inc) & 0xFFFF;
            let tri = if phase < 0x8000 {
                (phase as i32 * 2) - 0x8000
            } else {
                0x8000 - ((phase as i32 - 0x8000) * 2)
            };
            ((tri * amp) >> 15) as i16
        };
        pcm[i * 2..i * 2 + 2].copy_from_slice(&sample.to_le_bytes());
    }
    r.snd_phase = phase;
    let wrote = call!(AUDIO_TRACK_WRITE, fn(u32, *const u8, u32) -> i32)(
        r.snd_handle,
        pcm.as_ptr(),
        (count * 2) as u32,
    );
    if wrote > 0 {
        r.snd_sample += (wrote as u32) / 2;
    }
    wrote > 0
}

// --- Налаштування -> Звук тривоги -------------------------------------------

pub fn add_row(data: *mut u8, last: *mut u8) -> *mut u8 {
    let [_, when, _] = load_cfg();
    let row = settings::add_row(data, last, HAPTIC_ICON, &TITLE, &WHEN_NAMES[usize::from(when)], opened, 0);
    if !row.is_null() {
        uk::ram().snd_row = row as u32;
    }
    row
}

extern "C" fn opened(event: *mut u8) {
    let row = word(event, PARENT);
    let list = word(row, PARENT);
    uk::ram().snd_row = row as u32;
    build_panel(word(list, PARENT), row);
}

#[inline(never)]
fn pill_btn(parent: Obj, w: i32, h: i32, x: i32, y: i32, bg: u32, fg: u32, txt: &[u8], id: usize) {
    let p = boxed(parent, w, h, h as u32 / 2, bg);
    align(p, TOP_MID, x, y);
    style(p, LV_STYLE_BG_COLOR, SURFACE_HIGH, PRESSED);
    let lbl = label(p, &TEXT24, txt);
    style(lbl, LV_STYLE_TEXT_COLOR, fg, 0);
    align(lbl, CENTER, 0, 0);
    on_click(p, tapped, id);
}

#[inline(never)]
fn build_panel(screen: Obj, row: Obj) {
    let all = boxed(screen, 466, 466, 0, 0);
    unsafe { *(all.add(USER_DATA) as *mut Obj) = row };
    call!(LV_OBJ_ADD_FLAG, fn(Obj, u32))(all, SCROLLABLE);
    call!(SCROLL_DIR, fn(Obj, u32))(all, VERTICAL);
    call!(LV_OBJ_ADD_EVENT_CB, fn(Obj, extern "C" fn(*mut u8), u32, usize) -> *mut u8)(all, gone, DELETED, 0);
    call!(LV_DISP_ADD_KNOB_OBJ, fn(Obj))(all);
    uk::ram().snd_overlay = all as u32;
    fill_panel(all);
}

#[inline(never)]
fn fill_panel(all: Obj) {
    let count = call!(wp2_stub::stock::LV_OBJ_GET_CHILD_CNT, fn(Obj) -> u32)(all);
    for _ in 0..count {
        call!(LV_OBJ_DEL, fn(Obj))(wp2_stub::shade::child(all, -1));
    }
    let [triggers, when, vol] = load_cfg();
    let (on, ink) = system();

    let title = label(all, &TEXT28, "Звук тривоги\0".as_bytes());
    style(title, LV_STYLE_TEXT_COLOR, ON_SURFACE, 0);
    align(title, TOP_MID, 0, 28);

    let (wbg, wfg) = if when != 0 { (on.into(), ink.into()) } else { (SURFACE, ON_SURFACE) };
    pill_btn(all, 310, 52, 0, 72, wbg, wfg, WHEN_PILLS[usize::from(when)], ACT_WHEN);

    for (i, &lbl) in TRIG_LABELS.iter().enumerate() {
        let active = triggers & (1 << i) != 0;
        let (bg, fg) = if active { (on.into(), ink.into()) } else { (SURFACE, ON_SURFACE) };
        pill_btn(all, 310, 48, 0, 134 + i as i32 * 56, bg, fg, lbl, i);
    }

    pill_btn(all, 166, 52, -72, 368, SURFACE, ON_SURFACE, VOL_LABELS[usize::from(vol - 1)], ACT_VOL);
    pill_btn(all, 130, 52, 90, 368, on.into(), ink.into(), "Тест\0".as_bytes(), ACT_TEST);

    let pad = boxed(all, 1, 24, 0, 0);
    style(pad, LV_STYLE_BG_OPA, 0, 0);
    align(pad, TOP_MID, 0, 438);
}

extern "C" fn tapped(event: *mut u8) {
    let id = call!(LV_EVENT_GET_USER_DATA, fn(*mut u8) -> usize)(event);
    let [mut triggers, mut when, mut vol] = load_cfg();
    match id {
        0..4 => triggers ^= 1 << id,
        ACT_WHEN => when = (when + 1) % 5,
        ACT_VOL => vol = vol % 3 + 1,
        ACT_TEST => {
            if uk::ram().snd_handle != 0 {
                stop();
            } else {
                start(KIND_BALLISTIC, true);
            }
            return;
        }
        _ => return,
    }
    save_cfg(triggers, when, vol);
    let row = uk::ram().snd_row as Obj;
    if !row.is_null() {
        settings::set_rec(wp2_stub::shade::child(row, SUBTITLE), &WHEN_NAMES[usize::from(when)]);
    }
    let all = uk::ram().snd_overlay as Obj;
    if !all.is_null() {
        fill_panel(all);
    }
}

extern "C" fn gone(_event: *mut u8) {
    stop();
    uk::ram().snd_overlay = 0;
}

pub fn back() -> bool {
    let all = uk::ram().snd_overlay as Obj;
    if !all.is_null() {
        stop();
        call!(LV_OBJ_DEL, fn(Obj))(all);
        return true;
    }
    false
}

