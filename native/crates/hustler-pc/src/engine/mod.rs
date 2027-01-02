//! What is changed in the engine itself, apart from the functions that reached for the console (those are [`crate::render`]'s, [`crate::system`]'s
//! and the sound's): mistakes of its own that a PC brings out, sizes it has for one screen only, and what the player's settings ask of it.
//!
//! All of it is of one build of the game. Every change compares the bytes it replaces first; one that does not fit stops the start, for then the
//! program is not the one these tables are of.
use std::sync::atomic::AtomicUsize;

use larp_game::hooks::{Function, Hooks};

mod addon_records;
mod aim_selection;
mod anim_walk;
mod at_speed;
mod batch_contexts;
mod beside;
pub(crate) mod beside_shared;
pub mod budget;
pub mod color_filter;
mod crashguard;
pub mod crowds;
mod csm_tuning;
mod drawn_steps;
pub(crate) mod driver_threads;
mod early;
pub mod effects;
mod entity_components;
mod event_pool;
pub mod exit_game;
mod fade_in;
mod far_objects;
pub(crate) mod fast_startup;
pub mod first_person;
mod gradient;
mod hair;
mod hand_over;
mod highfps_fixes;
pub mod hud_width;
mod image;
mod interior_bounds;
pub(crate) mod job_room;
pub(crate) mod job_trace;
pub(crate) mod jobs;
mod junctionguard;
mod kind_lookup;
pub(crate) mod lamp_shadows;
mod lamp_sort;
mod masked_stores;
pub(crate) mod mirror_trees;
mod model_check;
mod model_detail;
pub(crate) mod model_waits;
mod node_lock;
mod node_wait;
mod occlusion;
pub(crate) mod order;
mod page_transitions;
mod patch_pair;
mod people;
mod phone;
mod photo_mode;
#[cfg(test)]
mod program_tests;
mod pt_plants;
pub mod rain;
mod rain_range;
mod ranges;
mod ray_bodies;
pub(crate) mod ray_pool;
pub(crate) mod ray_scene;
mod record_room;
mod record_sets;
pub(crate) mod reflections;
mod release_lists;
mod rt_gather;
mod save_wait;
mod script_rate;
pub mod shapes;
mod shared_pages;
mod small;
mod stability_fixes;
mod stale_job;
mod steady_reflections;
mod street_lamps;
mod sun_every_pixel;
mod tables;
pub(crate) mod texture_distance;
mod textures;
pub mod threads;
mod tick_2628;
mod tick_4da0;
mod tick_4dcd;
mod tick_63cd0;
mod tick_96f50;
mod tick_cscene_b;
mod tick_world;
pub(crate) mod timecycle;
mod title_cap_eh;
mod title_code;
mod title_perf_eh;
pub(crate) mod title_pools;
mod tree_change;
mod tree_fade;
mod tree_keys;
mod tree_quality;
pub(crate) mod turns;
mod update_profile;
mod uploads;
mod vehcontacts;
mod vehicle_lod_distances;
mod vehicleguard;
mod vehfree;
mod vehlock;
pub mod view_angle;
mod view_guard;
mod visible;
pub(crate) mod watchdog;
mod water_order;
mod water_step;
pub(crate) mod weather;
pub(crate) mod wet_ground;
mod wheelguard;
pub mod wide;
mod wide_clear;
pub mod wide_interface;
mod world_clear;

pub use small::leave_out_levels;

/// Where the engine has its functions and data.
pub fn places() -> Result<&'static Hooks, String> {
    larp_game::hooks::hooks(crate::title::BUILD).ok_or_else(|| "the engine: no table for this build of the game".into())
}

/// What a table must have for this build.
fn known<T>(entry: Option<T>, what: &str) -> Result<T, String> {
    entry.ok_or_else(|| format!("the engine: {what} is not in the table for this build"))
}

/// Puts `ours` before a function of the engine's, which can be called through `original` from then on.
///
/// # Safety
/// `f` is of the program mapped at `base`, of which nothing runs yet, and `ours` has the function's signature.
unsafe fn before(base: usize, f: &Function, ours: usize, original: &AtomicUsize, what: &str) -> Result<(), String> {
    // SAFETY: by contract; the bytes are compared.
    unsafe { larp_loader::detour(base + f.rva, f.entry, f.rip_relative, ours, original) }.map_err(|e| format!("the engine: {what} at +{:#x}: {e}", f.rva))
}

/// Changes some bytes of the engine's code.
///
/// # Safety
/// `rva` is in the program mapped at `base`, and nobody runs that code now.
unsafe fn change(base: usize, rva: usize, old: &[u8], new: &[u8], what: &str) -> Result<(), String> {
    // SAFETY: by contract; the bytes are compared.
    unsafe { larp_loader::patch(base + rva, old, new) }.map_err(|e| format!("the engine: {what} at +{rva:#x}: {e}"))
}

/// Whether the engine's code has these bytes at these places; else which it has not.
///
/// # Safety
/// The places are in the program mapped at `base`.
unsafe fn seen(base: usize, code: &[(usize, &[u8])]) -> Result<(), String> {
    // SAFETY: by contract.
    let not = code.iter().find(|&&(rva, bytes)| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, bytes.len()) } != bytes);
    not.map_or(Ok(()), |(rva, _)| Err(format!("other code than expected at +{rva:#x}")))
}

/// Puts two functions of ours in the places of two of the engine's that only work with each other. Their bytes were compared ([`seen`]); if the second
/// cannot be changed after the first was, the game must not begin.
///
/// # Safety
/// The two are functions of the program mapped at `base`, of which nothing runs yet, by the instructions they begin with (five bytes or more), and ours
/// have their signatures.
unsafe fn instead(base: usize, both: [((usize, &[u8]), usize); 2], what: &str) -> Result<(), String> {
    for ((rva, entry), ours) in both {
        // SAFETY: by contract.
        unsafe { larp_loader::replace(base + rva, entry, ours) }.map_err(|e| format!("the engine: {what} at +{rva:#x}: {e}"))?;
    }
    tracing::info!("the engine: {what} is ours");
    Ok(())
}

/// A fix that does not find the code it was written for is left out, and the log says so.
fn or_without(placed: Result<(), String>) {
    if let Err(why) = placed {
        tracing::warn!("{why}; left out");
    }
}

/// Whether a switch is on: it is unless the environment says `0`, `off`, `false` or `no`.
fn on_unless_off(name: &str) -> bool {
    !std::env::var(name).is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Alias used by guards adapted from Tequila / LarpSandwich Native.
fn enabled(name: &str) -> bool {
    on_unless_off(name)
}

#[cfg(test)]
pub(super) fn enabled_with(_name: &str, value: Option<&std::ffi::OsStr>) -> bool {
    !value.is_some_and(|v| matches!(v.to_string_lossy().trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// How many bytes the program mapped at `base` takes, by its own headers.
///
/// # Safety
/// A program is mapped at `base`.
unsafe fn image_bytes(base: usize) -> usize {
    use crate::title::get;
    // SAFETY: the headers of a mapped program: where its second one begins, and in that one the size of the whole.
    unsafe { get::<u32>(base + get::<u32>(base + 0x3C) as usize + 0x50) as usize }
}

#[cfg(test)]
static TEST_TLS_ZERO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
pub(super) fn use_slot_zero_for_tests() {
    TEST_TLS_ZERO.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The calling thread's block of the program's thread-local data (nought: it has none).
pub(crate) fn thread_block() -> usize {
    let array: usize;
    // SAFETY: the thread's own pointer to its array of blocks.
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly, preserves_flags)) };
    let slot = larp_loader::title_tls_index().or_else(|| {
        #[cfg(test)]
        {
            TEST_TLS_ZERO.load(std::sync::atomic::Ordering::Relaxed).then_some(0)
        }
        #[cfg(not(test))]
        {
            None
        }
    });
    match slot {
        // SAFETY: the array has a place for every module with such data.
        Some(slot) if array != 0 => unsafe { ((array + slot as usize * 8) as *const usize).read() },
        _ => 0,
    }
}

/// Puts all of them in place.
///
/// # Safety
/// The program of this build ([`crate::title::BUILD`]) is mapped at `base` and nothing of it runs yet; the settings are loaded.
pub unsafe fn install(base: usize) -> Result<(), String> {
    let hooks = places()?;
    let bytes = unsafe { image_bytes(base) };
    // SAFETY: by contract.
    unsafe {
        early::install(crate::title::BUILD, base)?;
        visible::install(crate::title::BUILD, base)?;
        shared_pages::install(crate::title::BUILD, base);
        ranges::install(base, hooks)?;
        tables::install(base, hooks)?;
        textures::install(base)?;
        small::install(base, hooks)?;
        reflections::install(base, hooks)?;
        turns::install();
        jobs::install(base)?;
        job_room::install(base)?;
        job_trace::install(base)?;
        hand_over::install(base);
        order::install(base, hooks)?;
        ray_scene::install(base)?;
        pt_plants::install(base);
        ray_pool::install(base, crate::render::card_memory());
        far_objects::install(base);
        ray_bodies::install(base);
        steady_reflections::install(base);
        drawn_steps::install(base);
        photo_mode::install(crate::title::BUILD, base);
        phone::install(base)?;
        save_wait::install(base)?;
        model_waits::install(base)?;
        effects::install(base)?;
        texture_distance::install(base)?;
        at_speed::install(base);
        first_person::install(base, hooks)?;
        view_angle::install(base)?;
        crowds::install(base, hooks)?;
        color_filter::install(base);
        rain_range::install(base, hooks)?;
        // Before tree_quality, which takes over from it at the four sites both change.
        tree_change::install(crate::title::BUILD, base)?;
        // (Exit Game. Optional and on unless asked off in the settings: it steps aside for its standalone mod when that mod, loaded from
        // bin\mods first, has already done the same change, and it does not stop the start when this build's code is not as expected.)
        exit_game::install(base)?;
        // (From the layer's own side of NEAT: mistakes of the engine's that crash it or show in the picture, and its test of what is hidden in wider
        // instructions. Each has a switch, and none stops the start: where the code is not as expected the engine's own stays, and the log says so.)
        record_room::install(base);
        title_cap_eh::install(crate::title::BUILD, base);
        record_sets::install(base);
        batch_contexts::install(base);
        title_pools::install(base);
        hair::install(base);
        let trees = tree_quality::install(crate::title::BUILD, base)?;
        // Only a successful tree_quality installation owns all three group vtable slots.
        model_detail::install(base, trees)?;
        tree_fade::install(crate::title::BUILD, base);
        // Verify untouched retail bytes for SIMD lamp_sort before lamp_shadows hooks +0x16C_85A7, then cooperate with zero RVA overlap.
        lamp_sort::prepare(base);
        let lamp_shadows_on = lamp_shadows::install(base);
        lamp_sort::finish(base, lamp_shadows_on);
        mirror_trees::install(base);
        rt_gather::install(base);
        beside::install(base);
        occlusion::install(base);
        water_order::install(base, bytes);
        water_step::install(base);
        watchdog::install(base);
        // (Engine crash and 30 s watchdog deadlock guards from Tequila v1.0.0–v1.1.0, larp-more-better, Darner, LarpSandwich Native, EngineHook, and Suspect Native.)
        crashguard::install(crate::title::BUILD, base);
        vehicleguard::install(crate::title::BUILD, base);
        junctionguard::install(crate::title::BUILD, base);
        title_perf_eh::slow_frames(base);
        view_guard::install(crate::title::BUILD, base);
    }
    vehfree::install(crate::title::BUILD, base, bytes);
    vehlock::install();
    // SAFETY: by contract.
    unsafe { vehcontacts::install(crate::title::BUILD, base) };
    node_lock::install(crate::title::BUILD, base);
    node_wait::install(crate::title::BUILD, base);
    // SAFETY: by contract.
    unsafe { wheelguard::install(crate::title::BUILD, base) };
    event_pool::install(base);
    vehicle_lod_distances::install(base);
    interior_bounds::install(base);
    entity_components::install(base);
    page_transitions::install(base);
    model_check::install(base);
    anim_walk::install(base);
    kind_lookup::install(base);
    addon_records::install(base);
    uploads::install(base);
    // SAFETY: by contract.
    unsafe {
        aim_selection::install(base, bytes);
        release_lists::install(base);
    }
    let clock = hooks.weather.map_or(0, |w| base + w.globals.clock);
    // SAFETY: by contract.
    unsafe { street_lamps::install(base, clock) };
    // SAFETY: still idle. tree_quality checks the original selector before gradient wraps it.
    unsafe {
        gradient::install(crate::title::BUILD, base)?;
        fade_in::install(crate::title::BUILD, base)?;
    }
    // (Tequila v2.0.0 Batch 2: world clear order, script frame rate, 5 high-FPS fixes after water_step + fade_in,
    // stale-job guard, full-res sun shadow mask everywhere, and 7 title stability faults.)
    // SAFETY: by contract; water_step and fade_in are already in place.
    unsafe {
        world_clear::install(base);
        script_rate::install(base);
        highfps_fixes::install(base);
        or_without(stale_job::install(base));
        or_without(sun_every_pixel::install(base));
        stability_fixes::install(base);
    }
    watchdog::begin();
    // (Both are on unless `LARP_WEATHER_FIX=0`, `LARP_RAIN_FIX=0` or the setting `rain_fix` say otherwise.)
    weather::install(base);
    rain::install(base, weather::installed());
    // (Stops blocky dynamic half-res CSM fallback by default; `LARP_SHADOW_FIX=1` enables full sun + night shadow tuning.)
    csm_tuning::install(crate::title::BUILD, base);
    // (Only with `LARP_UPDATE_PROFILE`. It changes nothing of the program's.)
    // SAFETY: by contract.
    unsafe { update_profile::start(base, bytes) };
    // (Tequila v1.1.0 N5 CPU/GPU micro-wins; zero RVA overlap with NEAT hooks.)
    // SAFETY: the program of this build is mapped at `base` and nothing runs yet.
    unsafe {
        tick_cscene_b::install(base)?;
        tick_96f50::install(crate::title::BUILD, base);
        tick_2628::install(crate::title::BUILD, base)?;
        tick_63cd0::install(base);
        tick_world::install(base);
        masked_stores::install(base);
    }
    wide_clear::install(base);
    tick_4dcd::install(base);
    tick_4da0::install(base);
    tracing::info!("the engine: every change is in place");
    Ok(())
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree};

    /// Addresses as a mapped program has them, with memory only where a test puts something.
    pub(super) struct Image {
        pub base: usize,
    }

    impl Image {
        pub(super) fn new(bytes: usize) -> Image {
            // SAFETY: addresses of its own.
            let base = unsafe { VirtualAlloc(None, bytes, MEM_RESERVE, PAGE_EXECUTE_READWRITE) } as usize;
            assert_ne!(base, 0);
            Image { base }
        }

        pub(super) fn put(&self, rva: usize, bytes: &[u8]) {
            let at = self.base + rva;
            // SAFETY: inside the addresses above (the system says so if not), in memory made here.
            unsafe {
                assert!(!VirtualAlloc(Some(at as *const _), bytes.len(), MEM_COMMIT, PAGE_EXECUTE_READWRITE).is_null());
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
            }
        }

        pub(super) fn get(&self, rva: usize, len: usize) -> &[u8] {
            // SAFETY: what [`Self::put`] made memory of.
            unsafe { std::slice::from_raw_parts((self.base + rva) as *const u8, len) }
        }
    }

    impl Drop for Image {
        fn drop(&mut self) {
            // SAFETY: made in `new`, let go once.
            unsafe {
                let _ = VirtualFree(self.base as *mut _, 0, MEM_RELEASE);
            }
        }
    }
}
