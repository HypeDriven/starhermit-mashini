//! Lite rendering at the two lowest graphics levels (quantum 0, atomic 1): built-in lit
//! materials only (no shader material, no physical clearcoat or refraction), no environment
//! lighting, sky dome, clouds, colour grade or anti-aliasing pass, and a single translucent
//! water surface per bucket. Chosen when the studio is built.
use std::cell::Cell;

thread_local! {
    static LITE: Cell<bool> = const { Cell::new(false) };
}

pub fn set_level(level: u32) {
    LITE.with(|l| l.set(level < 2 || crate::dev::on("lite")));
}

pub fn lite() -> bool {
    LITE.with(Cell::get)
}
