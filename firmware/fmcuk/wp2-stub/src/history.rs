//! Розширена історія сповіщень у PSRAM (до 40 записів замість стокових 10) та фільтр дублікатів.

use core::mem::{size_of, transmute};
use wp2_core::dial::{self, Entry, List, MAX_ENTRIES};
use wp2_core::notes::{digest, ENTRIES};
use wp2_core::stock::{PS_ALLOC, SYS_CLOCK_TICK_GET};
use wp2_stub::uk::{self, part_on, PART_HISTORY};

const STOCK_LIST: *const List = 0x3800_BFD4 as *const _;
const DELETE_MESSAGE: usize = 0x100C_482D;
const SPAM_WINDOW_MS: u64 = 15_000;

#[repr(C)]
struct Store {
    entries: [Entry; MAX_ENTRIES],
    seen: [u64; ENTRIES],
    last_key: u32,
    last_at: u64,
}

fn now() -> u64 {
    let f: extern "C" fn() -> u64 = unsafe { transmute(SYS_CLOCK_TICK_GET as usize) };
    f()
}

fn stock_list() -> &'static List {
    unsafe { &*STOCK_LIST }
}

fn store() -> Option<&'static mut Store> {
    if !part_on(PART_HISTORY) {
        return None;
    }
    let r = uk::ram();
    if r.history == 0 {
        let alloc: extern "C" fn(u32) -> *mut u8 = unsafe { transmute(PS_ALLOC as usize) };
        let ptr = alloc(size_of::<Store>() as u32);
        if ptr.is_null() {
            return None;
        }
        unsafe { core::ptr::write_bytes(ptr, 0, size_of::<Store>()) };
        r.history = ptr as u32;
    }
    Some(unsafe { &mut *(r.history as *mut Store) })
}

fn text_key(entry: &Entry) -> u32 {
    let t = dial::title(entry);
    let b = dial::body(entry);
    let mut h = 0x811C_9DC5u32;
    for &c in t.iter().chain(core::iter::once(&0)).chain(b.iter()) {
        h = (h ^ u32::from(c)).wrapping_mul(0x0100_0193);
    }
    h | 1
}

fn seen_id(entry: &Entry) -> u64 {
    (u64::from(dial::time(entry)) << 32) | u64::from(digest(entry))
}

/// Дзеркалить нові повідомлення зі стокового буфера у PSRAM; повертає `true`, якщо це дублікат.
#[inline(never)]
pub fn ingest(from_popup: bool) -> bool {
    if from_popup {
        uk::ram().suppress_buzz = 0;
    }
    let Some(st) = store() else { return false };
    let stock = stock_list();
    let t = now();
    let mut duplicate = false;

    // найстаріші спершу, щоб зберегти хронологічний порядок
    let mut order = [0u8; ENTRIES];
    let mut n = 0usize;
    for i in dial::newest_first(stock) {
        if n < ENTRIES {
            order[n] = i as u8;
            n += 1;
        }
    }
    for &idx in order[..n].iter().rev() {
        let entry = &stock[usize::from(idx)];
        let id = seen_id(entry);
        if st.seen.contains(&id) {
            continue;
        }
        let key = text_key(entry);
        if from_popup && idx == order[0] && st.last_key == key && t.saturating_sub(st.last_at) < SPAM_WINDOW_MS {
            duplicate = true;
            uk::ram().suppress_buzz = 1;
            // оновлюємо час найновішого збігу без створення дубля
            if let Some(pos) = st.entries.iter().position(|e| e[0] == 1) {
                st.entries[pos][4..8].copy_from_slice(&entry[4..8]);
            }
            continue;
        }
        push(st, entry);
        st.last_key = key;
        st.last_at = t;
    }
    // фіксуємо актуальні seen зі стоку
    st.seen = [0; ENTRIES];
    for (slot, i) in st.seen.iter_mut().zip(dial::newest_first(stock)) {
        *slot = seen_id(&stock[i]);
    }
    duplicate
}

fn push(st: &mut Store, entry: &Entry) {
    let mut free = None;
    for (i, e) in st.entries.iter_mut().enumerate() {
        if e[0] == 0 {
            free.get_or_insert(i);
        } else if e[0] as usize >= MAX_ENTRIES {
            e[0] = 0;
            free = Some(i);
        } else {
            e[0] += 1;
        }
    }
    let slot = free.unwrap_or(0);
    st.entries[slot] = *entry;
    st.entries[slot][0] = 1;
}

/// Повертає активний список повідомлень: PSRAM-історію (40) або стоковий буфер (10).
pub fn list() -> &'static [Entry] {
    match store() {
        Some(st) => &st.entries[..],
        None => &stock_list()[..],
    }
}

fn delete_stock_place(place: u8) {
    let f: extern "C" fn(u32) -> i32 = unsafe { transmute(DELETE_MESSAGE) };
    f(u32::from(place));
}

fn delete_stock_matching(entry: &Entry) {
    let want = text_key(entry);
    loop {
        let hit = dial::newest_first(stock_list()).find(|&i| text_key(&stock_list()[i]) == want);
        match hit {
            Some(i) => delete_stock_place(stock_list()[i][0]),
            None => break,
        }
    }
}

pub fn forget(i: usize) {
    let Some(st) = store() else {
        if i < ENTRIES {
            let p = stock_list()[i][0];
            if p != 0 {
                delete_stock_place(p);
            }
        }
        return;
    };
    if i >= MAX_ENTRIES || st.entries[i][0] == 0 {
        return;
    }
    let removed = st.entries[i];
    let rank = removed[0];
    if text_key(&removed) == st.last_key {
        st.last_key = 0;
    }
    st.entries[i] = [0; wp2_core::notes::ENTRY];
    for e in &mut st.entries {
        if e[0] > rank {
            e[0] -= 1;
        }
    }
    delete_stock_matching(&removed);
}

pub fn read_all(i: usize) {
    let cur = list();
    if i >= cur.len() || cur[i][0] == 0 {
        return;
    }
    let who = cur[i];
    while let Some(next) = dial::newest_first(list()).find(|&n| dial::title(&list()[n]) == dial::title(&who)) {
        forget(next);
    }
}

