//! Розширена історія сповіщень у PSRAM (до 40 записів замість стокових 10) та фільтр дублікатів.

use core::mem::{size_of, transmute};
use wp2_core::air_alert;
use wp2_core::dial::{self, Change, Entry, List, MAX_ENTRIES};
use wp2_core::notes::{digest, ENTRIES};
use wp2_core::stock::PS_ALLOC;
use wp2_stub::ble;
use wp2_stub::uk::{self, part_on, PART_HISTORY};

const STOCK_LIST: *const List = 0x3800_BFD4 as *const _;
const DELETE_MESSAGE: usize = 0x100C_482D;

#[repr(C)]
struct Store {
    entries: [Entry; MAX_ENTRIES],
    seen: [u64; ENTRIES],
    /// останній повтор, `seen_id`
    repeat: u64,
    print: u32,
    revision: u32,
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

fn alert(entry: &Entry) -> Option<air_alert::Alert> {
    air_alert::read(dial::title(entry), dial::body(entry))
}

fn change(old: &Entry, new: &Entry) -> (Change, usize) {
    if dial::change(dial::title(old), dial::title(new)).0 != Change::Same {
        return (Change::New, 0);
    }
    dial::change(dial::body(old), dial::body(new))
}

/// Номер повідомлення, яке `entry` повторює або виправляє, не давніше за пів години. Короткі «Ок» і «+» люди справді
/// пишуть двічі, тож для них це 15 секунд. Нову тривогу пропускати не можна: 2 хвилини, і лише поки не було іншої.
#[inline(never)]
fn repeats(st: &Store, entry: &Entry) -> Option<usize> {
    let kind = alert(entry);
    let first = dial::newest_first(&st.entries).find(|&i| {
        let (change, long) = change(&st.entries[i], entry);
        let window = if kind.is_some() { 120 } else if long < dial::LONG { 15 } else { 30 * 60 };
        change != Change::New && dial::time(entry).abs_diff(dial::time(&st.entries[i])) < window
    })?;
    if alert(&st.entries[first]) != kind {
        return None;
    }
    let other = |&i: &usize| alert(&st.entries[i]).is_some();
    if kind.is_some() && dial::newest_first(&st.entries).find(other) != Some(first) {
        return None;
    }
    Some(first)
}

fn seen_id(entry: &Entry) -> u64 {
    (u64::from(dial::time(entry)) << 32) | u64::from(digest(entry))
}

/// Дешева ознака того, що стоковий буфер змінився: місце, час і початок тексту кожного повідомлення.
fn print() -> u32 {
    stock_list().iter().fold(1, |all, entry| {
        let word = |at: usize| u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]);
        [u32::from(entry[0]), word(4), word(0x44), word(0x4C)].iter().fold(all, |h, w| (h ^ w).wrapping_mul(0x0100_0193))
    })
}

/// Переносить нові повідомлення зі стокового буфера в історію. Повертає число, яке змінюється разом зі списком.
#[inline(never)]
pub fn update() -> u32 {
    let print = print();
    let Some(st) = store() else { return print };
    if st.print == print {
        return st.revision;
    }
    st.print = print;
    let stock = stock_list();
    // найстаріші спершу, щоб зберегти порядок
    let mut order = [0u8; ENTRIES];
    let mut n = 0;
    for i in dial::newest_first(stock) {
        order[n] = i as u8;
        n += 1;
    }
    for &i in order[..n].iter().rev() {
        let entry = &stock[usize::from(i)];
        let id = seen_id(entry);
        if st.seen.contains(&id) {
            continue;
        }
        if let Some(first) = repeats(st, entry) {
            // на тому самому місці у списку, але з новим текстом
            let place = st.entries[first][0];
            if change(&st.entries[first], entry).0 == Change::Edited {
                st.revision = st.revision.wrapping_add(1);
            }
            st.entries[first] = *entry;
            st.entries[first][0] = place;
            st.repeat = id;
        } else {
            push(st, entry);
            st.revision = st.revision.wrapping_add(1);
        }
    }
    st.seen = [0; ENTRIES];
    for (seen, &i) in st.seen.iter_mut().zip(&order[..n]) {
        *seen = seen_id(&stock[usize::from(i)]);
    }
    st.revision
}

/// Чи найновіше повідомлення на годиннику повторює або виправляє старіше.
pub fn repeated() -> bool {
    update();
    store().is_some_and(|st| dial::newest_first(stock_list()).next().is_some_and(|i| st.repeat == seen_id(&stock_list()[i])))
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

/// Повідомлення, як їх залишив останній `update`: історія (40) або стоковий буфер (10).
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
    for _ in 0..ENTRIES {
        let Some(i) = dial::newest_first(stock_list()).find(|&i| change(entry, &stock_list()[i]).0 != Change::New) else { break };
        delete_stock_place(stock_list()[i][0]);
    }
}

/// Прочитано лише повідомлення `i`.
pub fn read_one(i: usize) {
    tell_phone(core::iter::once(i));
    forget(i);
}

fn forget(i: usize) {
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
    st.entries[i] = [0; wp2_core::notes::ENTRY];
    for e in &mut st.entries {
        if e[0] > rank {
            e[0] -= 1;
        }
    }
    st.revision = st.revision.wrapping_add(1);
    delete_stock_matching(&removed);
}

/// «Прочитано» на годиннику: FMC Companion позначає ці чати прочитаними на телефоні.
/// Повідомлення: "UKR1", далі на кожен чат кількість літер і хеш імені (`dial::name_hash`).
fn tell_phone(mut who: impl Iterator<Item = usize>) {
    let mut out = [0u8; 4 + 5 * 24];
    out[..4].copy_from_slice(b"UKR1");
    let mut n = 4;
    while let (true, Some(i)) = (n < out.len(), who.next()) {
        let (letters, hash) = dial::name_hash(dial::title(&list()[i]));
        if letters > 0 {
            out[n] = letters;
            out[n + 1..n + 5].copy_from_slice(&hash.to_le_bytes());
            n += 5;
        }
    }
    if n > 4 {
        ble::tell_phone(&out[..n]);
    }
}

/// Прибирає геть усе, і з історії, і зі стокового буфера.
pub fn clear() {
    let mut people = [(0, 0); MAX_ENTRIES];
    let n = dial::people(list(), &mut people);
    tell_phone(people[..n].iter().map(|person| person.0.into()));
    if let Some(st) = store() {
        st.entries.iter_mut().for_each(|entry| entry[0] = 0);
        st.revision = st.revision.wrapping_add(1);
    }
    for _ in 0..ENTRIES {
        let Some(i) = dial::newest_first(stock_list()).next() else { break };
        delete_stock_place(stock_list()[i][0]);
    }
}

pub fn read_all(i: usize) {
    let cur = list();
    if i >= cur.len() || cur[i][0] == 0 {
        return;
    }
    let who = cur[i];
    tell_phone(core::iter::once(i));
    while let Some(next) = dial::newest_first(list()).find(|&n| dial::title(&list()[n]) == dial::title(&who)) {
        forget(next);
    }
}

