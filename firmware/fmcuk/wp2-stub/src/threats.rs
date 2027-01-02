//! Налаштування -> Загрози: коли довго вібрувати (і сигналити, sound.rs) на КАБ, шахеди й ракети, `Alert::Threat`.
//! Моніторингові канали пишуть про них цілу ніч, тож типово «Не турбувати» їх глушить. Балістики, повітряної тривоги й
//! відбою це не стосується.

use wp2_stub::settings::{self, rec, TextRec};
use wp2_stub::shade::{child, prop, Obj};
use wp2_stub::stock::{read_file, write_file};

const PATH: &[u8] = b"/NAND:/wp2apps/threat.cfg\0";
const PROP_DND_NOW: u32 = 0x09;
const HAPTIC_ICON: usize = 7;
const SUBTITLE: i32 = 2;
const TARGET: usize = 4; // lv_event_t.current_target

const EXCEPT_DND: usize = 0;
const ALWAYS: usize = 1;
const USUAL: usize = 2;

static TITLE: TextRec = rec("Загрози\0".as_bytes());
static MODES: [TextRec; 3] = [
    rec("Крім «Не турбувати»\0".as_bytes()),
    rec("Вібрувати завжди\0".as_bytes()),
    rec("Як звичайні\0".as_bytes()),
];

fn mode() -> usize {
    let mut saved = [EXCEPT_DND as u8];
    read_file(PATH, &mut saved);
    usize::from(saved[0]).min(USUAL)
}

/// Чи загроза вібрує довго. Якщо ні, то про вібрацію дбає стокова прошивка, як для будь-якого повідомлення.
pub fn buzz() -> bool {
    match mode() {
        ALWAYS => true,
        USUAL => false,
        _ => prop(PROP_DND_NOW) == 0,
    }
}

/// Повертає новий рядок або `last`, якщо на нього не вистачило пам'яті.
pub fn add_row(data: *mut u8, last: *mut u8) -> *mut u8 {
    let row = settings::add_row(data, last, HAPTIC_ICON, &TITLE, &MODES[mode()], tapped, 0);
    if row.is_null() { last } else { row }
}

extern "C" fn tapped(event: *mut u8) {
    let row = unsafe { *(event.add(TARGET) as *const Obj) };
    let next = (mode() + 1) % MODES.len();
    write_file(PATH, &[next as u8]);
    settings::set_rec(child(row, SUBTITLE), &MODES[next]);
}
