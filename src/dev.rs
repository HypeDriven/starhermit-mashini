//! Dev A/B switches for device GPU-cost measurements, from the `dev` launch parameter
//! (browser `#p.dev=unlit~noenv`, native `--param dev=unlit~noenv`). Tokens are separated by
//! `~` (launch values allow only `[A-Za-z0-9._~-]`). Unknown tokens are ignored.
//!
//! - `opaque`: translucent surfaces are drawn opaque (overdraw A/B).
//! - `lambert`: lit materials are MeshLambertMaterial instead of Standard (lit-cost A/B).
//! - `nohud`: after 300 frames the HUD is built only when the page changes and every 30th
//!   frame (guest-CPU A/B).
//! - `lite`: the lite rendering of the two lowest graphics levels at any level.
//! - `unlit`: every material becomes MeshBasicMaterial (no lit path, no shader material).
//! - `noenv`: no environment map (no image-based lighting).
//! - `nosky`: the sky dome is off (the plain background colour shows).
//! - `noclouds`: no volumetric clouds (no noise bake, cloud shadow or cloud passes).
//! - `nograde`: no colour grade and vignette (no post chain for them).
//! - `noaa`: anti-aliasing off.
//! - `nopaint`: car paint is standard instead of clear-coated physical.
//! - `noglass`: bucket walls and basins are standard instead of clear-coated physical.
//! - `norim`: the bucket rims without their shader material.
//! - `nowaterfx`: no engine WaterMaterial refraction (the plain translucent water instead).
//! - `nowater`: bucket water (surface and sides) is not drawn.
//! - `nobuckets`: bucket walls, basins and rims are not drawn.
//! - `nomerge`: lite keeps the fixed track meshes separate instead of one mesh per material.
//! - `simhash`: logs a hash of the cars' poses each simulated second (`simhash t=… h=…`), so two
//!   builds (say, other compiler settings) can be shown to step identical physics.
use starhermit_guest::module_call;
use std::cell::RefCell;

thread_local! {
    static TOKENS: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

pub fn on(token: &str) -> bool {
    TOKENS.with(|t| {
        t.borrow_mut()
            .get_or_insert_with(|| {
                let ctx = module_call("starhermit:platform", "launchContext", "[]");
                let dev = ctx
                    .get("params")
                    .and_then(|p| p.get("dev"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                dev.split('~')
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect()
            })
            .iter()
            .any(|t| t == token)
    })
}

thread_local! {
    static HUD_BUILT: std::cell::Cell<(u32, u32, u32)> = const { std::cell::Cell::new((u32::MAX, 0, 0)) };
}
/// `nohud` (guest-CPU A/B for an engine-side retained HUD): true on the frames the HUD build
/// is skipped. The first 300 frames build as usual (so play scripts can find their buttons
/// while setting up); after that it builds only when `page` changes and every 30th frame,
/// keeping buttons tappable, and the frames between draw no HUD at all.
pub fn skip_hud(page: u32) -> bool {
    if !on("nohud") {
        return false;
    }
    HUD_BUILT.with(|b| {
        let (last, frames, total) = b.get();
        let total = total.saturating_add(1);
        if total > 300 && last == page && frames < 30 {
            b.set((last, frames + 1, total));
            true
        } else {
            b.set((page, 0, total));
            false
        }
    })
}

/// Material arguments (`[{...}]`) without the given top-level keys.
pub fn strip(args: &str, keys: &[&str]) -> String {
    let inner = args.trim().trim_start_matches("[{").trim_end_matches("}]");
    let (mut parts, mut depth, mut quoted, mut start) = (Vec::new(), 0i32, false, 0);
    for (i, ch) in inner.char_indices() {
        match ch {
            '"' => quoted = !quoted,
            '[' | '{' if !quoted => depth += 1,
            ']' | '}' if !quoted => depth -= 1,
            ',' if !quoted && depth == 0 => {
                parts.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&inner[start..]);
    let kept: Vec<&str> = parts
        .into_iter()
        .filter(|kv| !kv.is_empty() && !keys.iter().any(|k| kv.trim().starts_with(&format!(r#""{k}":"#))))
        .collect();
    format!("[{{{}}}]", kept.join(","))
}
/// `opaque` (overdraw A/B): translucent surfaces drawn opaque.
pub fn opaque(args: &str) -> String {
    if on("opaque") {
        strip(args, &["transparent", "opacity", "depthWrite"])
    } else {
        args.to_owned()
    }
}
/// A lit material: MeshStandardMaterial, or with `lambert` (lit-cost A/B) MeshLambertMaterial
/// without roughness and metalness. `opaque` applies too.
pub fn lit(args: &str) -> starhermit_guest::Handle {
    let args = opaque(args);
    if on("lambert") {
        starhermit_guest::new("MeshLambertMaterial", &strip(&args, &["roughness", "metalness"]))
    } else {
        starhermit_guest::new("MeshStandardMaterial", &args)
    }
}
/// A MeshBasicMaterial, with `opaque` applied.
#[allow(dead_code)]
pub fn basic(args: &str) -> starhermit_guest::Handle {
    starhermit_guest::new("MeshBasicMaterial", &opaque(args))
}
