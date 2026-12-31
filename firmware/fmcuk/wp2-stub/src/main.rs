#![no_std]
#![no_main]
#![allow(non_upper_case_globals)]

use wp2_stub::StubHeader;

#[unsafe(link_section = ".header")]
#[used]
static HEADER: StubHeader = wp2_stub::HEADER;

/// Room for texts of the program that outgrow the old ones; src/build.py writes them here.
#[unsafe(no_mangle)]
#[used]
static wp2_texts: [u8; 256] = [0xFF; 256];
