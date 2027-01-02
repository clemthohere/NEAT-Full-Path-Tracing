//! What the player set (`docs/PC_SYSTEM.md`, "Settings"): `settings.ini` beside the saves, and what comes of it.
//!
//! An option is one of three kinds. Most are the engine's: fields of its own settings, for which the console's version has no menu. They go into
//! every block of settings the engine is about to make current ([`applying`]), so that already the first one has them. Some are ours, and who hears
//! of those stands in [`tell`]. The rest are options of the program that ran this game before: there is nothing for them here yet. They stay in the
//! file as they are, and the log names those that would change something.
//!
//! The file is the player's: a key is only ever replaced in its line, when the player changes it here. An environment variable that says the same
//! wins over it.
mod file;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use larp_core::patience::Patience;
use larp_game::hooks::SettingsManager;
use larp_game::settings::{BLOCK_SIZE, Kind, Page, SETTINGS, ScreenEffect, Setting, TITLE_SIZES, Target, When, size, size_of, title_lists};

use crate::engine;

/// An option, and what the player wants of it.
struct Opt {
    def: &'static Setting,
    /// Which of its choices stands in the file; none: as the engine has it, or we.
    pick: Option<usize>,
    /// What an environment variable says.
    env: Option<f64>,
    /// A render scale (0.33..=1.0) or custom FPS cap (10..=1000) between the menu's steps, until the player picks a step or resets it.
    between: Option<f64>,
    /// What it is where nobody says anything ([`usual`]): the engine's own value as its first settings have it, or a better one.
    own: Option<f64>,
    /// What went into the engine's first settings (inside, none: they were left as they are), of an option that only counts from the next start on.
    begun: Option<Option<f64>>,
}

impl Opt {
    fn value(&self) -> Option<f64> {
        self.env.or(self.between).or_else(|| self.pick.map(|i| self.def.choices[i].value))
    }

    /// A value as the file would have it.
    fn text(&self, v: f64) -> String {
        match (self.def.choices.iter().find(|c| (c.value - v).abs() < 1e-4), self.def.target) {
            (Some(c), _) => c.text.into(),
            (None, Target::OutputSize { .. }) => {
                let (w, h) = size_of(v);
                format!("{w}x{h}")
            }
            _ => format!("{}", (v * 1000.0).round() / 1000.0),
        }
    }
}

struct State {
    path: PathBuf,
    /// Why nothing of what stands in the file counts.
    unread: Option<String>,
    opts: Vec<Opt>,
    /// The size of the pictures the engine makes, once its first settings are current.
    output: Option<(u32, u32)>,
    /// What of the engine's own the player changed, and the engine has not heard of.
    changed: Vec<&'static str>,
    /// More of them follow at once ([`apply_preset`]): it is to hear of all together.
    several: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- The file and the environment ---------------------------------------------------------------------------------------------------------

/// The choice of `of` with this text, or with this number; `Some(None)`: `default`; none: it has no such choice.
fn choice(of: &Setting, text: &str) -> Option<Option<usize>> {
    if text.eq_ignore_ascii_case("default") {
        return Some(None);
    }
    if of.target == Target::Hdr {
        return match text.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "false" | "no" => Some(Some(0)),
            "1" | "on" | "true" | "yes" | "hdr10" | "renodx" => Some(Some(1)),
            _ => None,
        };
    }
    if of.target == Target::HdrUiNits {
        let n = text.parse::<f64>().ok().filter(|v| v.is_finite())?.clamp(48.0, 500.0);
        return of
            .choices
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (a.value - n).abs().total_cmp(&(b.value - n).abs()))
            .map(|(i, _)| Some(i));
    }
    // Legacy NEAT Sandwich-v1 `settings.ini` compatibility for peak and tone mapper.
    if of.target == Target::Reno4(1)
        && (text.eq_ignore_ascii_case("auto") || text.eq_ignore_ascii_case("display") || text.trim() == "0")
    {
        return Some(None);
    }
    let text = if of.target == Target::Reno4(0) {
        match text.trim().to_ascii_lowercase().as_str() {
            "game" | "off" => "vanilla",
            "renodrt" | "renodx" | "aces" | "dice" | "reinhard" => "photopic_drt",
            _ => text,
        }
    } else {
        text
    };
    let by_text = of.choices.iter().position(|c| c.text.eq_ignore_ascii_case(text));
    let by_number = || text.parse::<f64>().ok().and_then(|n| of.choices.iter().position(|c| (c.value - n).abs() < 1e-4));
    // (Upscalers and a generator for other cards, which files of older versions still name. DLSS stands in their place; the line stays until the player
    // chooses.)
    let gone = || {
        let old: &[&str] = match of.target {
            Target::Upscaler => &["fsr", "xess", "2", "3"],
            Target::FrameGenerator => &["fsr", "2"],
            _ => &[],
        };
        let one = old.iter().any(|old| text.eq_ignore_ascii_case(old));
        one.then(|| of.choices.iter().position(|c| c.text == "dlss")).flatten()
    };
    by_text.or_else(by_number).or_else(gone).map(Some)
}

/// A part of the whole: "75%", "0.75".
fn part(text: &str, from: f64, to: f64) -> Option<f64> {
    let part = match text.strip_suffix('%') {
        Some(percent) => percent.trim().parse::<f64>().ok()? / 100.0,
        None => text.parse().ok()?,
    };
    (from..=to).contains(&part).then_some(part)
}

/// What the text of an option's environment variable means.
fn meant(of: &Setting, text: &str) -> Option<f64> {
    let text = text.trim();
    let word = text.to_ascii_lowercase();
    match of.target {
        // (Any rate, not only those of the menus.)
        Target::Field { .. } => text.parse::<u32>().ok().filter(|n| (1..=1000).contains(n)).map(f64::from),
        Target::DrawScale => part(text, 0.2, 1.5),
        Target::CrowdDensity | Target::TrafficDensity => part(text, 0.0, 1.5),
        Target::ColorFilter => part(text, 0.0, 1.0),
        Target::OutputSize { .. } => larp_game::settings::output_choice(text).map(|(w, h)| size(w, h)),
        Target::DisplayMode => match word.as_str() {
            "windowed" | "window" | "0" => Some(0.0),
            "borderless" | "borderless-fullscreen" | "borderless_fullscreen" | "fullscreen" | "exclusive" | "1" => Some(1.0),
            _ => None,
        },
        Target::Hdr => match word.as_str() {
            "0" | "off" | "false" | "no" => Some(0.0),
            "1" | "on" | "true" | "yes" | "hdr10" | "renodx" => Some(1.0),
            _ => None,
        },
        Target::DolbyVision => match word.as_str() {
            "0" | "off" | "false" | "no" => Some(0.0),
            "1" | "on" | "true" | "yes" => Some(1.0),
            "2" | "auto" => Some(2.0),
            _ => None,
        },
        Target::Reno4(field) => larp_game::settings::reno4_env(field, text),
        Target::HdrUiNits => text.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| n.clamp(48.0, 500.0)),
        Target::HdrPaperWhite => text.parse::<f64>().ok().filter(|n| n.is_finite()).map(|n| n.clamp(80.0, 500.0)),
        Target::UpscalerScale => match choice(of, text).flatten() {
            Some(i) => Some(of.choices[i].value),
            None => text.parse::<f64>().ok().filter(|n| (0.33..=1.0).contains(n)),
        },
        Target::PauseIdle => match choice(of, text).flatten() {
            Some(i) => Some(of.choices[i].value),
            None => text.parse::<u64>().ok().filter(|&n| n <= 86_400).map(|n| n as f64),
        },
        _ => match (choice(of, text).flatten(), word.as_str()) {
            (Some(i), _) => Some(of.choices[i].value),
            (None, "off" | "false" | "no") => Some(0.0),
            (None, "on" | "true" | "yes") => Some(1.0),
            _ => None,
        },
    }
}

/// Custom numeric values accepted between named presets in `settings.ini`:
/// render scale (`0.33..=1.0`) and custom FPS cap (`10..=1000`).
fn custom_between(of: &Setting, text: &str) -> Option<f64> {
    if of.target == Target::UpscalerScale {
        return text.trim().parse::<f64>().ok().filter(|n| (0.33..=1.0).contains(n));
    }
    if of.key == "frame_rate" {
        return text.trim().parse::<u32>().ok().filter(|n| (10..=1000).contains(n)).map(f64::from);
    }
    None
}

fn environment(of: &Setting) -> Option<f64> {
    let name = of.env?;
    let text = std::env::var(name).ok()?;
    let value = meant(of, &text);
    if value.is_none() {
        tracing::warn!("settings: {name}={text} is nothing {} can be; the file counts", of.key);
    }
    value
}

/// The options as `file` has them. Of a key that stands there twice the last value counts that is one.
fn options(path: &Path, file: &file::File) -> Vec<Opt> {
    let mut opts: Vec<_> = SETTINGS.iter().map(|def| Opt { def, pick: None, env: environment(def), between: None, own: None, begun: None }).collect();
    for line in file.strays() {
        tracing::warn!("settings: {} line {line}: no `key = value`", path.display());
    }
    for e in file.entries() {
        let at = format!("{} line {}", path.display(), e.line);
        let Some(o) = opts.iter_mut().find(|o| o.def.key == e.key) else {
            tracing::warn!("settings: {at}: nobody knows `{}`", e.key);
            continue;
        };
        // (There was a preset for Series S too. The game always runs as Series X, so the name now is that one's; what it set stands in the file, and stays.)
        let was_small = e.key == "graphics_preset" && e.value.eq_ignore_ascii_case("series-s");
        let pick = choice(o.def, if was_small { "series-x" } else { e.value });
        if pick.is_none() && let Some(n) = custom_between(o.def, e.value) {
            o.pick = None;
            o.between = Some(n);
            continue;
        }
        match pick {
            // (The size of the picture is given at the start of the program.)
            Some(pick) if o.def.at_launch() => {
                if pick.is_some() {
                    tracing::warn!("settings: {at}: {} is given by {}, not here", e.key, o.def.env.unwrap_or_default());
                }
            }
            Some(pick) => {
                o.pick = pick;
                o.between = None;
            }
            None => tracing::warn!("settings: {at}: {} is one of {}, not `{}`", e.key, file::values(o.def), e.value),
        }
    }
    opts
}

/// How long somebody else may have the file for himself.
const PATIENCE: Duration = Duration::from_secs(3);

fn read(path: &Path) -> std::io::Result<Option<String>> {
    match Patience::of(PATIENCE).with(|| larp_core::text::read(path)) {
        Ok(text) if text.contains('\0') => Err(std::io::Error::other("it has bytes that are no text")),
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Puts `text` in the place of the file, which still has to say `before` (nothing: there is none). Either all of it is there afterwards or nothing
/// has changed.
fn write(path: &Path, before: Option<&str>, text: &str) -> std::io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let new = path.with_extension(format!("ini.{}.{}.new", std::process::id(), NEXT.fetch_add(1, Relaxed)));
    let mut file = std::fs::File::create_new(&new)?;
    let done = (|| {
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        Patience::of(PATIENCE).with(|| {
            if read(path)?.as_deref() != before {
                return Err(std::io::Error::other("somebody else changed it meanwhile"));
            }
            std::fs::rename(&new, path)
        })
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    done
}

fn one_writes() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes what is chosen for one option into the file. One after the other, and each what is chosen by then: of two changes in quick succession the last
/// one stands there.
fn keep_chosen(path: &Path, of: &'static Setting) -> Result<(), String> {
    let _one = one_writes();
    let pick = state().as_ref().and_then(|s| s.opts.iter().find(|o| o.def.key == of.key)?.pick);
    let kept = keep(path, of, pick.map_or("default", |i| of.choices[i].text));
    kept.map_err(|e| format!("it counts until the game ends; it is not kept: {e}"))
}

/// Writes a value for one option into the file, as it is by now.
fn keep(path: &Path, of: &Setting, value: &str) -> std::io::Result<()> {
    keep_lines(path, &[(of.key, value)], of.page)
}

/// Atomically updates multiple `key = value` lines in `path` under `page`.
fn keep_lines(path: &Path, lines: &[(&str, &str)], page: Page) -> std::io::Result<()> {
    let before = read(path)?;
    let mut file = file::File::parse(&before.clone().unwrap_or_else(file::default_text));
    for &(key, value) in lines {
        file.set(key, value, page);
    }
    write(path, before.as_deref(), &file.text())
}

/// Reads the player's settings (a file with every option at its default is written if there is none) and tells everybody of ours. Once, before the
/// engine is changed.
pub fn load(path: PathBuf) {
    let mut unread = None;
    let text = match read(&path) {
        Ok(Some(text)) => text,
        Ok(None) => {
            let text = file::default_text();
            if let Err(e) = write(&path, None, &text) {
                tracing::warn!("settings: {} is not written: {e}", path.display());
            }
            text
        }
        Err(e) => {
            tracing::warn!("settings: {} is not read, everything is as if nothing were set: {e}", path.display());
            unread = Some(format!("settings.ini was not read, and nothing in it counts until the next start: {e}"));
            String::new()
        }
    };
    let opts = options(&path, &file::File::parse(&text));
    let set = opts.iter().filter(|o| o.value().is_some());
    let (later, now): (Vec<_>, Vec<_>) = set.partition(|o| idle(o.def));
    let [now, later] = [now, later].map(|some| some.into_iter().filter_map(|o| Some((o.def.key, o.text(o.value()?)))).collect::<Vec<_>>());
    crate::session::settings(&path, &now, &later, opts.len());
    opts.iter().for_each(tell);
    *state() = Some(State { path, unread, opts, output: None, changed: Vec::new(), several: false });
}

/// What the player should know of the file.
pub(crate) fn trouble() -> Option<String> {
    state().as_ref()?.unread.clone()
}

/// Re-applies explicit `[controls]` values from `settings.ini` after `hustler_input::install` has loaded `controls.ini`.
pub(crate) fn apply_controls() {
    let controls: Vec<Opt> = state()
        .as_ref()
        .into_iter()
        .flat_map(|s| &s.opts)
        .filter(|o| o.def.page == Page::Controls && o.value().is_some())
        .map(|o| Opt { def: o.def, pick: o.pick, env: o.env, between: o.between, own: o.own, begun: o.begun })
        .collect();
    controls.iter().for_each(tell);
}

// ---- What is ours -------------------------------------------------------------------------------------------------------------------------

/// Tells who has to know of an option that is not only a field of the engine's settings.
fn tell(o: &Opt) {
    let value = o.value();
    match o.def.target {
        // (The engine counts its time by the field; how long a frame really takes is the renderer's.)
        Target::Field { .. } if o.def.key == "frame_rate" => crate::render::frames::limit(value.map(|v| v.round() as u32)),
        // (Given to the driver at once where the device is there, else when it is made: see `render::reflex`.)
        Target::Reflex => crate::render::reflex::set_value(value),
        // (The frame generator changing may let NVAPI Reflex rest or take its mode back.)
        Target::FrameGenerator | Target::FrameGeneration => crate::render::reflex::rest(),
        Target::Upscaler | Target::UpscalerScale | Target::RayReconstruction => crate::render::dlss::chosen(),
        Target::DisplayMode => crate::system::window::covers(value != Some(0.0)),
        Target::Hdr => crate::render::hdr::ask(value),
        Target::DolbyVision => crate::render::hdr::dolby::set(crate::render::hdr::dolby::Mode::of(value)),
        Target::Reno4(field) => crate::reno4::set(field, value.map(|v| v as f32)),
        Target::HdrUiNits => crate::render::hdr::set_ui_nits(value.unwrap_or(203.0) as f32),
        Target::HdrPaperWhite => crate::render::hdr::set_white(value.map(|v| v as f32)),
        Target::Sharpening => crate::render::sharpen::ask(value),
        Target::Sharpener => crate::render::sharpen::ask_filter(value),
        Target::TextureDetail => engine::leave_out_levels(value.unwrap_or(0.0) as u32),
        Target::FirstPerson => engine::first_person::set(value == Some(1.0)),
        Target::FirstPersonFov => engine::view_angle::set(value.map(|v| v as f32).filter(|&v| v > 0.0)),
        Target::ThirdPersonFov => engine::view_angle::set_third_person(value.map(|v| v as f32).filter(|&v| v > 0.0)),
        Target::PauseIdle => crate::render::idle::set(Duration::from_secs(value.unwrap_or(0.0) as u64)),
        Target::CrowdDensity => engine::crowds::set_people(value.map(|v| v as f32)),
        Target::TrafficDensity => engine::crowds::set_cars(value.map(|v| v as f32)),
        Target::ColorFilter => engine::color_filter::set(value.map(|v| v as f32)),
        Target::ScreenEffect(effect) => {
            if effect == ScreenEffect::Vignette {
                crate::reno4::master_vignette(value != Some(0.0));
            }
            engine::effects::keep(effect, value != Some(0.0));
            if effect == ScreenEffect::DepthOfField {
                engine::effects::focus_in_cutscenes_only(value == Some(2.0));
            }
        }
        Target::RainFix => engine::rain::set(value.map(|v| v != 0.0)),
        Target::ExitGameMenu => engine::exit_game::set(value != Some(0.0)),
        Target::ReflectionRays => engine::reflections::ask(value),
        Target::VibrationStrength => {
            hustler_input::vibration::set_strength(hustler_input::vibration::STRENGTH_KEY, value.unwrap_or(100.0) as f32);
        }
        Target::TriggerVibrationStrength => {
            hustler_input::vibration::set_strength(hustler_input::vibration::TRIGGER_KEY, value.unwrap_or(100.0) as f32);
        }
        Target::LtStrength => {
            hustler_input::strength::set(hustler_input::strength::LT_KEY, value.unwrap_or(100.0) as f32);
        }
        Target::RtStrength => {
            hustler_input::strength::set(hustler_input::strength::RT_KEY, value.unwrap_or(100.0) as f32);
        }
        // (Beer RR composes at read time in `effective`; nothing's file value is rewritten for it.)
        Target::BeerRr if value == Some(1.0) => tracing::info!(
            "settings: beer_rr = on: effective upscaler = dlss, ray_reconstruction = on, rr_raw = on, rr_rt_blend = off, \
             rt_ultra = on (kept if already on, crisp if off); reflections are traced at the size that is drawn \
             (every ray unless reflection_rays = game), and Super Resolution is unchanged where Ray \
             Reconstruction is unavailable"
        ),
        Target::GraphicsPreset => match value {
            Some(1.0) => apply_preset("ps5-pro"),
            Some(2.0) => apply_preset("series-x"),
            _ => {}
        },
        _ => {}
    }
}

// ---- Console graphics presets -----------------------------------------------------------------------------------------------------------
//
// Ported from LarpSandwich_Native's built-in "PS5 Pro" and "Series X" presets
// (launcher/LarpSandwich-Launcher.ps1, $GfxPresets). Their launcher fields map to the engine settings the
// launcher itself writes into settings.ini (Sync-TitleSettingsIni), which is the mapping used below:
//   GfxBvh -> bvh_quality, GfxDecals -> decal_quality, GfxDirShadows -> directional_shadow_quality,
//   GfxGi -> global_illumination_quality, GfxGrassLod -> grass_lod, GfxGrassShadows -> shadow_grass_shadows,
//   GfxImposters -> imposter_quality, GfxLighting -> lighting_quality, GfxLocalShadows -> local_shadow_quality,
//   GfxLodScale -> lod_scale, GfxMirrors -> mirror_quality, GfxParticles -> particle_quality,
//   GfxPartShadows -> shadow_particle_shadows, GfxPom -> pom_quality, GfxReflections -> reflection_quality,
//   GfxRtDirShadows -> rt_directional_shadows, GfxRtLocalShadows -> rt_local_shadows,
//   GfxRtLodLights -> rt_lod_light_shadows (their PlainRows), GfxSoftShadows -> shadow_soft_shadows,
//   GfxSss -> subsurface_scatter_quality, GfxTessellation -> tessellation, GfxTexStreaming -> texture_streaming_quality,
//   GfxTrees -> tree_quality, GfxTreeTess -> tree_tessellation_enabled, GfxVolumetrics -> volumetrics_quality,
//   GfxWaterQuality -> water_quality, GfxWaterTess -> water_tessellation_quality,
//   GfxWaterWaves -> water_surface_wave_sim_quality.
// UpscalerScale maps through their Convert-LauncherScaleToIni to upscaler_mode (quality -> quality,
// balanced -> balanced). DlssPreset has no equivalent here: there is no DLSS-model setting (render::dlss
// hints the split-default K/M/L models; LARP_DLSS_PRESET is read only by larp-gpu's dlss), and both
// presets carry "default" (auto) anyway, so it is skipped and named in the applied line. Console is
// "series-x" in both, which is what the game runs as. (Theirs for Series S is left out for that.) Env is
// empty in both presets, so no environment entries are applied. Their PresetIniOff / GfxPresetIniKeys sweep is
// kept (INI_SWEEP below: keys a preset does not name go back to default, vrs_enabled off), so a preset
// taken after another does not leave the other's ini tweaks standing; their PresetFreeKeys
// (rt_dynamic_shadows, motion_blur, manual_mip_bias, depth_of_field, vignette) are never touched.

/// One ported preset: its menu name and the settings it sets, ours first
/// (the Gfx rows and UpscalerScale), then its Ini keys.
struct PresetDef {
    name: &'static str,
    sets: &'static [(&'static str, &'static str)],
}

/// Feroz's PS5 Pro V2 preset, on the Series X console.
const PS5_PRO: PresetDef = PresetDef {
    name: "ps5-pro",
    sets: &[
        ("bvh_quality", "ultra"),
        ("decal_quality", "default"),
        ("directional_shadow_quality", "high"),
        ("global_illumination_quality", "high"),
        ("grass_lod", "default"),
        ("shadow_grass_shadows", "medium"),
        ("imposter_quality", "default"),
        ("lighting_quality", "medium"),
        ("local_shadow_quality", "high"),
        ("lod_scale", "default"),
        ("mirror_quality", "high"),
        ("particle_quality", "default"),
        ("shadow_particle_shadows", "default"),
        ("pom_quality", "default"),
        ("reflection_quality", "low"),
        ("rt_directional_shadows", "default"),
        ("rt_local_shadows", "default"),
        ("rt_lod_light_shadows", "on"),
        ("shadow_soft_shadows", "low"),
        ("subsurface_scatter_quality", "default"),
        ("tessellation", "high"),
        ("texture_streaming_quality", "medium"),
        ("tree_quality", "medium"),
        ("tree_tessellation_enabled", "off"),
        ("volumetrics_quality", "default"),
        ("water_quality", "default"),
        ("water_tessellation_quality", "default"),
        ("water_surface_wave_sim_quality", "high"),
        ("upscaler_mode", "quality"),
        ("decoration_resolution_shift", "0"),
        ("hair_gpu_memory_budget", "high"),
        ("hair_simulation_quality", "high"),
        ("lens_flares_screen_res_div_exponent", "2"),
        ("shadow_alpha_shadow_quality", "high"),
        ("shadow_alpha_tinted_shadows", "on"),
        ("texture_quality", "high"),
        ("timecycle_quality", "medium"),
        ("vehicle_hd_count", "2"),
        ("vehicle_max_texture_quality", "ultra"),
        ("volumetrics_lighting_quality", "medium"),
        ("water_lighting_quality", "high"),
        ("water_reflection_ssr", "on"),
        ("water_simulation_quality", "high"),
        ("weapon_max_texture_quality", "medium"),
    ],
};

/// The game's own Series X settings: every Gfx row at default, DLSS Quality.
const SERIES_X: PresetDef = PresetDef {
    name: "series-x",
    sets: &[
        ("bvh_quality", "default"),
        ("decal_quality", "default"),
        ("directional_shadow_quality", "default"),
        ("global_illumination_quality", "default"),
        ("grass_lod", "default"),
        ("shadow_grass_shadows", "default"),
        ("imposter_quality", "default"),
        ("lighting_quality", "default"),
        ("local_shadow_quality", "default"),
        ("lod_scale", "default"),
        ("mirror_quality", "default"),
        ("particle_quality", "default"),
        ("shadow_particle_shadows", "default"),
        ("pom_quality", "default"),
        ("reflection_quality", "default"),
        ("rt_directional_shadows", "default"),
        ("rt_local_shadows", "default"),
        ("rt_lod_light_shadows", "default"),
        ("shadow_soft_shadows", "default"),
        ("subsurface_scatter_quality", "default"),
        ("tessellation", "default"),
        ("texture_streaming_quality", "default"),
        ("tree_quality", "default"),
        ("tree_tessellation_enabled", "off"),
        ("volumetrics_quality", "default"),
        ("water_quality", "default"),
        ("water_tessellation_quality", "default"),
        ("water_surface_wave_sim_quality", "default"),
        ("upscaler_mode", "quality"),
    ],
};

const PRESETS: &[PresetDef] = &[PS5_PRO, SERIES_X];

/// The ini keys a preset change rewrites even where the preset does not name them (their
/// $GfxPresetIniKeys): the preset's value where it has one, else default; vrs_enabled off ($PresetIniOff).
const INI_SWEEP: &[&str] = &[
    "texture_detail", "tex_lod_scale_global", "ped_max_texture_quality", "ped_prop_max_texture_quality",
    "vehicle_max_texture_quality", "vehicle_hd_count", "weapon_max_texture_quality", "volumetrics_lighting_quality",
    "volumetrics_raymarch_resolution_unclamped", "water_lighting_quality", "water_simulation_quality",
    "water_reflection_ssr", "shadow_alpha_shadow_quality", "shadow_alpha_tinted_shadows", "ssro_sample_count",
    "water_reflection_res_x", "water_reflection_res_y", "shadow_long_shadows", "directional_screen_space_shadow_quality",
    "world_height_shadow_quality", "fur_display_quality", "hair_gpu_memory_budget", "hair_simulation_quality",
    "deepsurface_quality", "alpha_transmission", "vrs_enabled", "map_msaa", "timecycle_quality", "texture_quality",
    "async_compute_enabled", "damage_models_enabled", "decoration_resolution_shift", "lens_flares_screen_res_div_exponent",
    "small_cull_threshold", "max_tex_upgrades_per_frame", "graphics_quality_preset",
];

/// Everything a preset sets, in order: its own settings, then the sweep keys it does not name reset.
fn preset_sets(name: &str) -> Option<Vec<(&'static str, &'static str)>> {
    let preset = PRESETS.iter().find(|p| p.name == name)?;
    let mut sets: Vec<(&'static str, &'static str)> = preset.sets.to_vec();
    for &key in INI_SWEEP {
        if !sets.iter().any(|&(k, _)| k == key) {
            sets.push((key, if key == "vrs_enabled" { "off" } else { "default" }));
        }
    }
    Some(sets)
}

/// Writes one ini-only key into the settings file, as a stray the title still reads. No preset
/// needs it today (every ini key they name is a SETTINGS entry here); it is the path for one
/// that is not.
fn keep_stray(path: &Path, key: &str, value: &str) -> Result<(), String> {
    let before = read(path).map_err(|e| format!("it is not kept: {e}"))?;
    let mut file = file::File::parse(&before.clone().unwrap_or_else(file::default_text));
    file.set(key, value, Page::Untested);
    write(path, before.as_deref(), &file.text()).map_err(|e| format!("it is not kept: {e}"))
}

/// Many changes begin, or are through. (The engine may make all its pictures anew for one, and takes the next when it has.)
fn several(more: bool) {
    if let Some(s) = state().as_mut() {
        s.several = more;
        CHANGED.store(!s.changed.is_empty(), Release);
    }
}

/// Applies a graphics preset as if each of its settings were chosen in the menu: the same path
/// ([`choose`], so the file, the live tell and the engine's changed list all agree), except that a
/// setting the environment fixes is skipped and named once below rather than failing the preset.
/// Called from [`tell`] when the preset is chosen; at load the settings the preset applied already
/// stand in the file, so there is nothing to apply again.
fn apply_preset(name: &str) {
    if state().as_ref().is_none() {
        tracing::info!("settings: graphics_preset = {name}: the settings it applied stand in the file");
        return;
    }
    let path = state().as_ref().map(|s| s.path.clone()).unwrap_or_default();
    let (mut applied, mut strays, mut skipped) = (0usize, 0usize, Vec::new());
    several(true);
    for (key, text) in preset_sets(name).unwrap_or_default() {
        match SETTINGS.iter().find(|d| d.key == key) {
            Some(def) => match choice(def, text) {
                Some(pick) => match choose(key, pick) {
                    Ok(()) => applied += 1,
                    Err(why) if why.contains("in the environment") => skipped.push(key),
                    Err(why) => tracing::warn!("settings: graphics_preset = {name}: {key} = {text}: {why}"),
                },
                None => tracing::warn!("settings: graphics_preset = {name}: {key} = {text}: no such choice here"),
            },
            None => match keep_stray(&path, key, text) {
                Ok(()) => strays += 1,
                Err(why) => tracing::warn!("settings: graphics_preset = {name}: {key} = {text}: {why}"),
            },
        }
    }
    several(false);
    let skipped = if skipped.is_empty() {
        String::new()
    } else {
        format!("; skipped, set by the environment: {}", skipped.join(", "))
    };
    tracing::info!(
        "settings: graphics_preset = {name}: {applied} settings applied, {strays} ini-only keys written; \
         its DLSS model preset skipped (these presets carry the default, and there is no DLSS-model setting here){skipped}"
    );
}

/// What the player wants of one thing: what an environment variable says where there is one, else what stands in the file; none where nothing
/// is set, or the settings are not loaded yet. Beer RR (`beer_rr = on`) composes here, at read time only (see [`effective`]): the file's own
/// values for the keys it composes are left as the player set them.
pub(crate) fn wanted(target: Target) -> Option<f64> {
    let guard = state();
    effective(&guard.as_ref()?.opts, target)
}

/// One thing's effective value among `opts`. While Beer RR is on: upscaler DLSS, Ray Reconstruction on, raw reflections on, the RR/RT blend
/// off, and ray tracing quality on (kept where it already was on, crisp where it was off). While it is off, every key is as the player set it,
/// and what the player left alone is [`best`].
fn effective(opts: &[Opt], target: Target) -> Option<f64> {
    let raw = |t: Target| opts.iter().find(|o| o.def.target == t).and_then(Opt::value);
    // (The aim and speed vignette follows the plain vignette where the player has not said
    // either way about it: `vignette = off` alone leaves the darkening that comes on at
    // speed — the black band at the bottom of the picture while driving — where turning
    // Vignette off is expected to take every darkening of the edges with it. An explicit
    // `aim_vignette` stands either way. After larp-more-better's `aim_vignette_enabled`.)
    if target == Target::ScreenEffect(ScreenEffect::AimVignette)
        && let None = raw(target)
    {
        return raw(Target::ScreenEffect(ScreenEffect::Vignette));
    }
    if raw(Target::BeerRr) == Some(1.0) {
        match target {
            Target::Upscaler | Target::RayReconstruction | Target::RrRaw | Target::RtUltra => return Some(1.0),
            Target::RrRtBlend => return Some(0.0),
            _ => {}
        }
    }
    raw(target).or_else(|| best(opts, target))
}

/// What makes the best picture, where the player said nothing: DLSS (the title's own upscaler stays where the card has none), Ray Reconstruction
/// and path traced light (`normal`) with it, and the reflections as they were traced, at the size that is drawn. (Where path tracing cannot be, the
/// title's own light stays: `render::paths::hindered` has why.)
fn best(opts: &[Opt], target: Target) -> Option<f64> {
    match target {
        Target::Upscaler | Target::RrRaw => Some(1.0),
        Target::RayReconstruction => (effective(opts, Target::Upscaler) == Some(1.0)).then_some(1.0),
        Target::PathTracing => (effective(opts, Target::Upscaler) == Some(1.0)).then_some(2.0),
        _ => None,
    }
}

/// Whether one of the engine's effects of the screen stays.
pub fn screen_effect_kept(effect: ScreenEffect) -> bool {
    wanted(Target::ScreenEffect(effect)) != Some(0.0)
}

/// The size of the picture if it is given by `LARP_RESOLUTION` or `ultrawide\uw-options.ini` (`LARP_ULTRAWIDE=1`).
pub fn output() -> Option<(u32, u32)> {
    output_of(&state().as_ref()?.opts)
}

fn output_of(opts: &[Opt]) -> Option<(u32, u32)> {
    let given = opts.iter().find(|o| o.def.at_launch())?.value();
    if let Some(output) = engine::wide::asked().filter(|_| given.is_none_or(|v| title_lists(size_of(v).0, size_of(v).1))) {
        return Some(output);
    }
    given.map(size_of)
}

fn listed(w: u32, h: u32) -> (u32, u32) {
    let fits = TITLE_SIZES.iter().copied().filter(|&(lw, lh)| lw <= w && lh <= h);
    fits.max_by_key(|&(lw, lh)| u64::from(lw) * u64::from(lh)).unwrap_or((1280, 720))
}

/// Whether the figures of how the game runs are on the left side, and how large they are.
pub(crate) fn panel_left() -> bool {
    wanted(Target::PanelSide) == Some(0.0)
}

pub(crate) fn panel_scale() -> f32 {
    wanted(Target::PanelScale).map_or(1.0, |v| v.clamp(0.25, 4.0) as f32)
}

/// An option as a menu shows it.
pub(crate) struct Shown {
    pub(crate) def: &'static Setting,
    /// What it is if nothing is chosen, if that is known.
    pub(crate) usual: String,
    pub(crate) pick: Option<usize>,
    /// An environment variable says it: the value, and which.
    pub(crate) fixed: Option<(String, &'static str)>,
}

/// All options that do something here and can be chosen while the game runs.
pub(crate) fn shown() -> Vec<Shown> {
    let guard = state();
    let there = |o: &&Opt| !(o.def.at_launch() || o.def.ini_only() || idle(o.def));
    let all = guard.iter().flat_map(|s| &s.opts).filter(there).map(|o| Shown {
        def: o.def,
        usual: o
            .between
            .map(|v| o.text(v))
            .or_else(|| o.def.target.layer_default().map(str::to_owned))
            .or_else(|| o.own.map(|v| o.text(v)))
            .unwrap_or_default(),
        pick: o.pick,
        fixed: o.env.map(|v| (o.text(v), o.def.env.unwrap_or_default())),
    });
    all.collect()
}

/// This program has nothing for it to change (yet).
fn idle(of: &Setting) -> bool {
    use Target::*;
    // (Of the last two Ray Reconstruction only writes in the log how they stand: see `render::dlss::create`.)
    let later = [FrameWarp, NeuralRendering, NeuralRenderingScale, RrRtBlend, RtUltra];
    // (The engine makes all its pictures anew for `scaling_mode`, in the sizes they had: its own upscaler has the say, see `crate::scale`.)
    // (`ray_reconstruction` and Beer RR do something now: with DLSS wanted, the guide decode, the title's camera
    // and the masks are handed to NGX Ray Reconstruction at a dispatch, in `render::dlss`, falling back to Super
    // Resolution where anything is missing (its specular hit-distance snapshot is not ported; see `render::dlss`
    // there). With raw reflections effectively on, the title's reflections are traced at the size that is drawn
    // (`engine::reflections`, gated here by `reflection_rays`). Beer RR's composite counts at read time in
    // `effective`, which is what `render::dlss` asks for.)
    // (`frame_generation`/`frame_generator` do something now: with
    // `frame_generator = dlss` or `skodar` Streamline's frame generation runs over
    // DLSS's depth and motion vectors, at the count `frame_generation`
    // asks for, read at every present (`render::skodar`); with `xess`,
    // Intel's swap chain stands in for the window's and counts at once
    // (`render::xess`) unless Skodar started this run. Choosing Skodar
    // while the game runs is kept for the next start, as Streamline has
    // to be in before the device is made; see `choose`.)
    later.contains(&of.target) || ["sync_interval", "scaling_mode"].contains(&of.key)
}

/// Save the whole RenoDX.4 reset once, then publish it live only after the write succeeds.
/// Skips env-locked settings and leaves `hdr`, `hdr_paper_white`, and `dolby_vision` untouched.
pub(crate) fn reset_reno4() -> Result<(), String> {
    let _writer = one_writes();
    let mut guard = state();
    let s = guard.as_mut().ok_or("Settings unavailable")?;
    let mut lines = Vec::new();
    let mut changes = Vec::new();
    for (i, o) in s.opts.iter().enumerate() {
        if o.env.is_some() {
            continue;
        }
        let value = match o.def.target {
            // Explicit diffuse white prevents inheriting an unrelated overlay white.
            Target::Reno4(2) => "203",
            Target::Reno4(_) | Target::HdrUiNits => "default",
            _ => continue,
        };
        let pick = choice(o.def, value).ok_or_else(|| format!("Invalid default for {}", o.def.key))?;
        lines.push((o.def.key, value));
        changes.push((i, pick));
    }
    if changes.is_empty() {
        return Err("All RenoDX settings are locked".into());
    }
    keep_lines(&s.path, &lines, Page::Picture).map_err(|e| e.to_string())?;
    for (i, pick) in changes {
        let o = &mut s.opts[i];
        o.pick = pick;
        tell(o);
    }
    Ok(())
}

/// The player chooses for an option: one of its choices, or none. It counts at once where that is possible; the file keeps it. An error says why it
/// does not, or that it only counts until the game ends.
pub(crate) fn choose(key: &str, pick: Option<usize>) -> Result<(), String> {
    let (path, def) = take(key, pick)?;
    keep_chosen(&path, def)
}

/// An option gets another value until the game ends, as the file would name it. (For scenes.)
pub(crate) fn try_out(key: &str, value: &str) -> Result<(), String> {
    take(key, named(key, value)?).map(|_| ())
}

/// The choice of an option that the file would name so (none: its default).
pub(crate) fn named(key: &str, value: &str) -> Result<Option<usize>, String> {
    let pick = SETTINGS.iter().find(|def| def.key == key).and_then(|def| choice(def, value));
    pick.ok_or_else(|| format!("no setting is {key} = {value}"))
}

/// The choice counts, as far as that is possible at once. The file, and the option it is.
fn take(key: &str, pick: Option<usize>) -> Result<(PathBuf, &'static Setting), String> {
    let mut guard = state();
    let s = guard.as_mut().ok_or("there are no settings")?;
    let o = s.opts.iter_mut().find(|o| o.def.key == key).ok_or("nobody knows it")?;
    if let Some(by) = o.def.env.filter(|_| o.env.is_some()) {
        return Err(format!("{by} in the environment says it"));
    }
    if pick.is_some_and(|i| i >= o.def.choices.len()) {
        return Err("it has no such choice".into());
    }
    // (XeSS FG is not there where its library is not: refused here, before the choice is taken. The
    // asking loads the library once, as `render::xess` says.)
    if o.def.target == Target::FrameGenerator && pick.is_some_and(|i| o.def.choices[i].value == crate::render::xess::GENERATOR_XESS) {
        if let Some(why) = crate::render::xess::why_not() {
            return Err(format!("it cannot make them here: {why}"));
        }
    }
    o.between = None;
    o.pick = pick;
    let def = o.def;
    tracing::info!("settings: {key} = {}", pick.map_or("default", |i| def.choices[i].text));
    if def.target == Target::FrameGenerator
        && pick.is_some_and(|i| def.choices[i].value == crate::render::xess::GENERATOR_XESS)
        && crate::render::skodar::capturing()
    {
        tracing::info!(
            "settings: frame_generator = xess: Skodar's Streamline is in before the graphics device in this run, so this takes effect at the next start"
        );
    }
    if def.target.in_block() && !matches!(def.when, When::Start(_)) {
        s.changed.push(def.key);
        CHANGED.store(true, Release);
    }
    // (Told with the lock let go: a preset's tell chooses its bundle's settings, which take it again.)
    let told = Opt { def, pick: o.pick, env: o.env, between: o.between, own: o.own, begun: o.begun };
    let path = s.path.clone();
    drop(guard);
    if matches!(def.target, Target::FrameGenerator | Target::FrameGeneration) && crate::render::skodar::asked() && !crate::render::skodar::capturing() {
        tracing::info!(
            "settings: DLSS frame generation: Streamline must go in before the graphics device is made, so this takes effect at the next start"
        );
    }
    tell(&told);
    Ok((path, def))
}

/// The player looks through the eyes of the person played, or does not any more; the file keeps it.
pub fn change_first_person() {
    let on = !engine::first_person::on();
    engine::first_person::set(on);
    let path = state().as_mut().and_then(|s| {
        let o = s.opts.iter_mut().find(|o| o.def.target == Target::FirstPerson)?;
        o.pick = choice(o.def, if on { "on" } else { "off" }).flatten();
        Some((s.path.clone(), o.def))
    });
    let Some((path, def)) = path else { return };
    // (Whoever presses the key is the thread the game runs on, and a disk may take its time.)
    let written = move || match keep_chosen(&path, def) {
        Ok(()) => tracing::info!("settings: {} = {}", def.key, if on { "on" } else { "off" }),
        Err(why) => tracing::warn!("settings: {} = {}: {why}", def.key, if on { "on" } else { "off" }),
    };
    if let Err(e) = std::thread::Builder::new().name("pc-settings".into()).spawn(written) {
        tracing::warn!("settings: what was changed is not kept: {e}");
    }
}

// ---- The engine's own ---------------------------------------------------------------------------------------------------------------------

/// A block of the engine's settings.
#[derive(Clone, Copy)]
struct Block(*mut u8);

impl Block {
    /// # Safety
    /// It is a block of the engine's, which nobody else is at, and has a field of `kind` at `at`.
    unsafe fn get(self, at: usize, kind: Kind) -> f64 {
        // SAFETY: by contract.
        unsafe {
            let at = self.0.add(at);
            match kind {
                Kind::Bool => f64::from(at.read()),
                Kind::U32 => f64::from(at.cast::<u32>().read_unaligned()),
                Kind::I32 => f64::from(at.cast::<i32>().read_unaligned()),
                Kind::F32 => f64::from(at.cast::<f32>().read_unaligned()),
            }
        }
    }

    /// # Safety
    /// As for [`Self::get`].
    unsafe fn put(self, at: usize, kind: Kind, v: f64) {
        // SAFETY: by contract.
        unsafe {
            let at = self.0.add(at);
            match kind {
                Kind::Bool => at.write((v != 0.0).into()),
                Kind::U32 => at.cast::<u32>().write_unaligned(v as u32),
                Kind::I32 => at.cast::<i32>().write_unaligned(v as i32),
                Kind::F32 => at.cast::<f32>().write_unaligned(v as f32),
            }
        }
    }

    /// The value of an option; none: it is not one of the engine's.
    ///
    /// # Safety
    /// As for [`Self::get`]: the fields are those of the table.
    unsafe fn has(self, target: Target) -> Option<f64> {
        // SAFETY: by contract.
        unsafe {
            match target {
                Target::Field { at, kind } => Some(self.get(at, kind)),
                Target::OutputSize { width_at, height_at } => Some(size(self.get(width_at, Kind::U32) as u32, self.get(height_at, Kind::U32) as u32)),
                _ => None,
            }
        }
    }

    /// # Safety
    /// As for [`Self::has`].
    unsafe fn takes(self, target: Target, v: f64) {
        // SAFETY: by contract.
        unsafe {
            match target {
                Target::Field { at, kind } => self.put(at, kind, v),
                Target::OutputSize { width_at, height_at } => {
                    let (w, h) = size_of(v);
                    self.put(width_at, Kind::U32, w.into());
                    self.put(height_at, Kind::U32, h.into());
                }
                _ => {}
            }
        }
    }
}

/// What the option for how far things are drawn makes of the engine's own value of a field; none: it does not concern this one.
fn at_distance(key: &str, own: f64, scale: f64) -> Option<f64> {
    Some(match key {
        "lod_scale" if own > 0.0 => (own * scale).clamp(0.15, 4.0),
        "grass_lod" if own > 0.0 => (own * scale).clamp(0.1, 4.0),
        // (From which size on something is left out: it goes the other way, and only things closer than usual are.)
        "small_cull_threshold" if scale < 1.0 && own > 0.0 => (own / scale).min(4.0),
        "small_cull_threshold" if scale < 1.0 => ((1.0 - scale) * 2.5).clamp(0.0, 4.0),
        _ => return None,
    })
}

/// What an option of the engine's is where nobody says anything: its own value, or a better one if a card with so many bytes has the room.
fn usual(key: &str, own: f64, card: u64) -> f64 {
    // (What is sold as 16 GB.)
    const LARGE: u64 = 15 << 30;
    match key {
        // Trees far off are pictures of trees. With `ultra` their leaves and twigs are finer: 465 MB on the card, and no time that could be measured.
        "imposter_quality" if card >= LARGE => own.max(3.0),
        _ => own,
    }
}

/// The engine is about to make these settings current: the player's go in. What there is to say, the first time.
///
/// # Safety
/// `block` is a block of the engine's settings, and nobody else is at it.
unsafe fn applying(s: &mut State, block: Block) -> Option<String> {
    let first = s.output.is_none();
    let scale = s.opts.iter().find(|o| o.def.target == Target::DrawScale).and_then(Opt::value);
    let card = crate::render::card_memory();
    let mut ours = Vec::new();
    // SAFETY: by contract; the places of the fields are the table's.
    unsafe {
        for o in &mut s.opts {
            let Some(was) = block.has(o.def.target) else { continue };
            let usual = usual(o.def.key, was, card);
            let own = *o.own.get_or_insert(usual);
            let now = o.value().or_else(|| at_distance(o.def.key, own, scale?)).or_else(|| (usual != was).then_some(usual));
            // (The player may have chosen another one meanwhile: that is for the next start, whatever else changes now.)
            let now = if matches!(o.def.when, When::Start(_)) { *o.begun.get_or_insert(now) } else { now };
            if let Some(v) = now {
                block.takes(o.def.target, v);
                ours.push(format!("{} = {} (it had {})", o.def.key, o.text(v), o.text(was)));
            }
        }
        // The size of the picture is settled once: the engine makes its pictures once.
        if let Some(o) = s.opts.iter().find(|o| o.def.at_launch()) {
            let (w, h) = output_of(&s.opts).unwrap_or_else(|| size_of(block.has(o.def.target).unwrap_or_default()));
            let accepted = title_lists(w, h) || engine::wide::plane().is_some() || engine::shapes::fitted();
            let (w, h) = *s.output.get_or_insert(if accepted { (w, h) } else { listed(w, h) });
            block.takes(o.def.target, size(w, h));
            interface(block, (w, h));
            ours.push(format!("the picture is {w}x{h}"));
        }
    }
    first.then(|| ours.join(", "))
}

/// The engine can draw its interface into a picture of its own over the other one. It is to have one of 3840x2160 (or of the
/// picture's shape if it is laid out for that: [`engine::wide`]) unless the picture is 3840x2160 itself with no wide plane:
/// the memory for both is measured for that ([`engine::budget`]).
///
/// # Safety
/// As for [`applying`].
unsafe fn interface(block: Block, output: (u32, u32)) {
    const OWN: usize = 0x638;
    const WIDTH: usize = 0x63C;
    const HEIGHT: usize = 0x640;
    // SAFETY: by contract; read in the engine's code.
    unsafe {
        if output == (3840, 2160) && engine::wide::plane().is_none() {
            block.put(OWN, Kind::Bool, 0.0);
        } else {
            block.put(OWN, Kind::Bool, 1.0);
            let (width, height) = engine::wide::plane().unwrap_or((3840, 2160));
            block.put(WIDTH, Kind::U32, f64::from(width));
            block.put(HEIGHT, Kind::U32, f64::from(height));
        }
    }
}

static BASE: OnceLock<usize> = OnceLock::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

extern "system" fn apply(manager: usize, block: *mut u8, flag: u32) -> u64 {
    let told = state().as_mut().map(|s| {
        let given = s.opts.iter().any(|o| o.def.at_launch() && o.value().is_some());
        // SAFETY: the engine's settings, which it is about to copy.
        let said = unsafe { applying(s, Block(block)) };
        (said, s.output.filter(|_| !given))
    });
    if let Some((Some(said), output)) = told {
        tracing::info!("settings: the engine's first ones: {said}");
        // (A size it kept itself is not known before.)
        if let (Some((w, h)), Some(&base)) = (output, BASE.get()) {
            // SAFETY: the program of this build, which makes its pictures after this.
            if let Err(why) = unsafe { engine::budget::fit(base, w, h) } {
                tracing::error!("{why}");
            }
        }
    }
    // SAFETY: the engine's function, with its own arguments.
    unsafe {
        let original: extern "system" fn(usize, *mut u8, u32) -> u64 = std::mem::transmute(ORIGINAL.load(Relaxed));
        original(manager, block, flag)
    }
}

/// Something waits for the engine to hear of it.
static CHANGED: AtomicBool = AtomicBool::new(false);
static ASKED: AtomicUsize = AtomicUsize::new(0);
/// So much memory of the card's may be in pictures the engine gave up for the change before when it hears of the next: a change may have it make
/// all of them anew, and there is not room for many sets of them.
pub(crate) const GIVEN_UP: u64 = 512 << 20;
/// What the option for how far things are drawn changes ([`at_distance`]).
const BY_DISTANCE: [&str; 3] = ["lod_scale", "grass_lod", "small_cull_threshold"];

/// Puts what the player changed into a copy of the engine's settings. What it was, for the log.
///
/// # Safety
/// As for [`applying`].
unsafe fn changing(s: &mut State, block: Block) -> String {
    if s.several {
        return String::new();
    }
    let changed = std::mem::take(&mut s.changed);
    let farther = changed.contains(&"draw_scale");
    let scale = s.opts.iter().find(|o| o.def.target == Target::DrawScale).and_then(Opt::value);
    let mut given = Vec::new();
    for o in &s.opts {
        let key = o.def.key;
        let Some(own) = o.own.filter(|_| changed.contains(&key) || (farther && BY_DISTANCE.contains(&key))) else { continue };
        let v = o.value().or_else(|| at_distance(key, own, scale?)).unwrap_or(own);
        // SAFETY: by contract.
        unsafe { block.takes(o.def.target, v) };
        given.push(format!("{key} = {}", o.text(v)));
    }
    given.join(", ")
}

/// The engine asks once a frame whether its settings want something done. What the player changed meanwhile goes to it then, the way its own menus
/// would change it: a copy of what is current with the new values in it, given to its function for that. It makes them current when it is time.
extern "system" fn asked(manager: usize) -> u64 {
    if CHANGED.load(Acquire)
        && crate::render::pictures_given_up() < GIVEN_UP
        && let Some(m) = engine::places().ok().and_then(|places| places.settings.as_ref())
    {
        // SAFETY: the engine's keeper of its settings, on the thread that looks after them.
        unsafe { hand_over(manager, m) };
    }
    // SAFETY: the engine's function, with its own argument.
    let original: extern "system" fn(usize) -> u64 = unsafe { std::mem::transmute(ASKED.load(Relaxed)) };
    original(manager)
}

/// # Safety
/// `manager` is the engine's keeper of its settings, as `m` has it, and nobody else is at it.
unsafe fn hand_over(manager: usize, m: &SettingsManager) {
    // SAFETY: by contract.
    let waits = [m.pending_flag_at, m.restart_flag_at].iter().any(|at| unsafe { ((manager + at) as *const u8).read() } != 0);
    if waits {
        // (It is still at the change before: with the next frame, then.)
        return;
    }
    let mut copy = vec![0u128; BLOCK_SIZE.div_ceil(16)];
    let block = copy.as_mut_ptr().cast::<u8>();
    let given = {
        let mut guard = state();
        let Some(s) = guard.as_mut() else { return };
        CHANGED.store(false, Relaxed);
        // SAFETY: as many bytes on both sides; the copy is ours alone.
        unsafe {
            std::ptr::copy_nonoverlapping((manager + m.current_at) as *const u8, block, BLOCK_SIZE);
            changing(s, Block(block))
        }
    };
    if given.is_empty() {
        return;
    }
    // SAFETY: the function in the keeper's own table; it copies the block.
    let took = unsafe {
        let table = (manager as *const usize).read();
        let take: extern "system" fn(usize, *const u8) -> u8 = std::mem::transmute(((table + m.set_slot) as *const usize).read());
        take(manager, block) & 1 != 0
    };
    tracing::info!("settings: the engine {}: {given}", if took { "changes" } else { "has already" });
}

/// How long the engine's settings want a frame to be, in microseconds; none if they leave it open. (What it tells its device is a change behind:
/// [`SettingsManager::frame_length`].)
pub(crate) fn frame_length() -> Option<u32> {
    let at = BASE.get()? + engine::places().ok()?.settings.as_ref()?.frame_length;
    // SAFETY: a number of the program of this build, which is mapped at `BASE` for good.
    let length = unsafe { (at as *const AtomicU32).as_ref()? }.load(Relaxed);
    (length > 1000).then_some(length)
}

/// Puts [`applying`] before the engine's own function that makes settings current, and [`asked`] before the one that says whether there are new ones.
///
/// # Safety
/// The program of this build is mapped at `base` and nothing of it runs yet; [`load`] was called.
pub unsafe fn install(base: usize) -> Result<(), String> {
    let _ = BASE.set(base);
    let manager = engine::places()?.settings.as_ref().ok_or("the engine: its settings are not in the table for this build")?;
    let f = &manager.apply;
    // SAFETY: by contract; the bytes are compared.
    unsafe {
        if let Some((w, h)) = output() {
            // (The game is worth more than the shape of its interface.)
            let wide = engine::wide::install(base, w, h).unwrap_or_else(|why| {
                tracing::error!("{why}; the interface keeps 16:9");
                false
            });
            engine::budget::fit(base, w, h)?;
            if let Some(interface) = engine::wide::plane().filter(|_| wide) {
                let edges = wanted(Target::HudPlacement) == Some(1.0);
                engine::wide_interface::install(base, (w, h), interface, edges);
            } else {
                engine::shapes::fit(base, w, h)?;
            }
        }
        let ours = [(f, apply as *const () as usize, &ORIGINAL), (&manager.needs_update, asked as *const () as usize, &ASKED)];
        for (f, ours, original) in ours {
            larp_loader::detour(base + f.rva, f.entry, f.rip_relative, ours, original).map_err(|e| format!("settings: the engine's at +{:#x}: {e}", f.rva))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use larp_game::settings::BLOCK_SIZE;

    use super::*;
    use std::os::windows::fs::OpenOptionsExt as _;

    fn opts(text: &str) -> Vec<Opt> {
        let mut all = options(Path::new("settings.ini"), &file::File::parse(text));
        // (Whoever runs the tests may have some of the variables.)
        all.iter_mut().for_each(|o| o.env = None);
        all
    }

    fn opt<'a>(all: &'a mut [Opt], key: &str) -> &'a mut Opt {
        all.iter_mut().find(|o| o.def.key == key).unwrap()
    }

    fn setting(key: &str) -> &'static Setting {
        SETTINGS.iter().find(|s| s.key == key).unwrap()
    }

    #[test]
    fn the_last_good_value_counts_and_the_environment_before_it() {
        let mut all = opts("[picture]\nframe_rate = 30\nframe_rate = 40\nframe_rate = 5\nvignette = OFF\nvignette = typo\nheat_haze = off\nheat_haze = default\nwho = 1\nstray\n");
        assert_eq!(opt(&mut all, "frame_rate").value(), Some(40.0));
        assert_eq!((opt(&mut all, "vignette").value(), opt(&mut all, "heat_haze").value()), (Some(0.0), None));
        let rate = opt(&mut all, "frame_rate");
        rate.env = Some(144.0);
        assert_eq!((rate.value(), rate.text(144.0), rate.text(40.0)), (Some(144.0), "144".into(), "40".into()));
    }

    #[test]
    fn a_variable_may_say_it_in_its_own_words() {
        let all = [
            ("frame_rate", "144", Some(144.0)),
            ("frame_rate", "0", None),
            ("frame_rate", "fast", None),
            ("traffic_density", "75%", Some(0.75)),
            ("traffic_density", "0.5", Some(0.5)),
            ("traffic_density", "9", None),
            ("yellow_filter", "35%", Some(0.35)),
            ("yellow_filter", "0", Some(0.0)),
            ("yellow_filter", "110%", None),
            ("display_mode", " Windowed ", Some(0.0)),
            ("display_mode", "fullscreen", Some(1.0)),
            ("resolution", "2560x1440", Some(size(2560, 1440))),
            ("resolution", "2560x1441", None),
            ("resolution", "1920x1200", Some(size(1920, 1200))),
            ("resolution", "3840x1200", Some(size(3840, 1200))),
            ("resolution", "2880x1620", Some(size(2880, 1620))),
            ("hud_placement", "centered", Some(0.0)),
            ("hud_placement", "Screen Edges", Some(1.0)),
            ("hdr", "true", Some(1.0)),
            ("beer_rr", "on", Some(1.0)),
            ("rr_raw", "1", Some(1.0)),
            ("rr_rt_blend", "off", Some(0.0)),
            ("rt_ultra", "true", Some(1.0)),
            ("upscaler", "off", Some(0.0)),
            ("first_person", "1", Some(1.0)),
        ];
        for (key, text, want) in all {
            assert_eq!(meant(setting(key), text), want, "{key}={text}");
        }
    }

    #[test]
    fn the_log_names_what_cannot_be_done_yet() {
        let text = "reflex = on\nhdr = off\nupscaler_sharpening = 0.2\nframe_warp = on\ndepth_of_field = off\nvignette = on\naim_vignette = off\nframe_generation = 2x\nframe_generator = dlss\nray_reconstruction = off\nframe_rate = 60\npanel_scale = 100%\n";
        let missing: Vec<_> = opts(text).iter().filter(|o| o.value().is_some() && idle(o.def)).map(|o| o.def.key).collect();
        // (`frame_generation`/`frame_generator` are not missing any more:
        // Skodar's Streamline frame generation takes them, see `idle`.)
        // (`hdr` does something now: it gates `render::hdr`, see `tell`/`idle`.)
        // (`ray_reconstruction` does something now too: it evaluates in `render::dlss`, see `idle`.)
        assert_eq!(missing, ["frame_warp"]);
    }

    #[test]
    fn a_choice_changes_one_line_of_the_players_file() {
        let folder = std::env::temp_dir().join(format!("hustler-settings-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("settings.ini");
        // None yet: all of it is written, and reads as nothing set.
        keep(&path, setting("first_person"), "on").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let set: Vec<_> = opts(&text).iter().filter(|o| o.value().is_some()).map(|o| o.def.key).collect();
        assert_eq!(set, ["first_person"]);
        // The player's own, with notes, other line ends and keys nobody here knows.
        let theirs = "; mine\r\n[picture]\r\nhdr = on ; for the TV\r\nsync_interval_of_mine = 1\r\nfirst_person = on\r\n";
        std::fs::write(&path, theirs).unwrap();
        keep(&path, setting("first_person"), "off").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs.replace("first_person = on", "first_person = off"));
        // Somebody else wrote it meanwhile: theirs stays.
        assert!(write(&path, Some("what it was"), "ours").is_err());
        assert!(write(&path, None, "ours").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs.replace("first_person = on", "first_person = off"));
        // Written with an editor that takes two bytes for a letter: read all the same, and written the usual way.
        let wide = |text: &str| [vec![0xFF, 0xFE], text.encode_utf16().flat_map(u16::to_le_bytes).collect()].concat();
        std::fs::write(&path, wide(theirs)).unwrap();
        keep(&path, setting("first_person"), "off").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs.replace("first_person = on", "first_person = off"));
        // Somebody has it for himself for a moment.
        let held = std::fs::File::options().read(true).share_mode(0).open(&path).unwrap();
        assert!(std::fs::read(&path).is_err());
        std::thread::scope(|s| {
            s.spawn(move || {
                std::thread::sleep(Duration::from_millis(200));
                drop(held);
            });
            keep(&path, setting("first_person"), "on").unwrap();
        });
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "nothing is left over");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_engines_settings_get_the_players_and_keep_the_rest() {
        let mut block = vec![0u8; BLOCK_SIZE];
        let b = Block(block.as_mut_ptr());
        let field = |key: &str| match setting(key).target {
            Target::Field { at, kind } => (at, kind),
            _ => panic!("{key} is no field"),
        };
        let (rate, lod, grass, small) = (field("frame_rate"), field("lod_scale"), field("grass_lod"), field("small_cull_threshold"));
        let Target::OutputSize { width_at, height_at } = setting("resolution").target else { panic!() };
        // SAFETY: a block of this test's.
        unsafe {
            let fill = || {
                b.put(rate.0, rate.1, 30.0);
                b.put(lod.0, lod.1, 1.0);
                b.put(grass.0, grass.1, 0.5);
                b.put(small.0, small.1, 0.0);
                b.put(width_at, Kind::U32, 1920.0);
                b.put(height_at, Kind::U32, 1200.0);
                b.put(0x638, Kind::Bool, 0.0);
            };
            fill();
            let mut s = State { path: PathBuf::new(), unread: None, opts: opts("frame_rate = 60\ngrass_lod = default\n"), output: None, changed: Vec::new(), several: false };
            opt(&mut s.opts, "draw_scale").env = Some(0.5);
            let said = applying(&mut s, b).unwrap();
            assert!(said.contains("frame_rate = 60 (it had 30)") && said.contains("the picture is 1920x1080"), "{said}");
            let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-5, "{a} {b}");
            near(b.get(rate.0, rate.1), 60.0);
            near(b.get(lod.0, lod.1), 0.5);
            near(b.get(grass.0, grass.1), 0.25);
            near(b.get(small.0, small.1), 1.25);
            // The size the engine does not have became one it has, and the interface has its own picture.
            assert_eq!((b.get(width_at, Kind::U32), b.get(height_at, Kind::U32)), (1920.0, 1080.0));
            assert_eq!([0x638, 0x63C, 0x640].map(|at| b.get(at, if at == 0x638 { Kind::Bool } else { Kind::U32 })), [1.0, 3840.0, 2160.0]);
            // Again: the same comes out of it, and nothing is said.
            fill();
            assert_eq!(applying(&mut s, b), None);
            near(b.get(lod.0, lod.1), 0.5);
            assert_eq!(b.get(height_at, Kind::U32), 1080.0);
            // As large as the interface's picture: it needs none.
            let mut s = State { path: PathBuf::new(), unread: None, opts: opts(""), output: None, changed: Vec::new(), several: false };
            b.put(width_at, Kind::U32, 3840.0);
            b.put(height_at, Kind::U32, 2160.0);
            assert!(applying(&mut s, b).unwrap().ends_with("the picture is 3840x2160"));
            assert_eq!(b.get(0x638, Kind::Bool), 0.0);
        }
        assert_eq!([(2560, 1600), (3440, 1440), (1680, 1050), (800, 600)].map(|(w, h)| listed(w, h)), [(2560, 1440), (2560, 1440), (1664, 936), (1280, 720)]);
    }

    #[test]
    fn what_counts_from_the_next_start_on_does_not_come_in_with_another_change() {
        let mut bytes = vec![0u8; BLOCK_SIZE];
        let block = Block(bytes.as_mut_ptr());
        let of = |key: &str| setting(key).target;
        for (text, begins) in [("reflection_quality = high\n", 2.0), ("", 1.0)] {
            let mut s = State { path: PathBuf::new(), unread: None, opts: opts(text), output: None, changed: Vec::new(), several: false };
            // SAFETY: a block of this test's.
            let apply = |s: &mut State| unsafe {
                block.takes(of("reflection_quality"), 1.0);
                block.takes(of("particle_quality"), 1.0);
                applying(s, block);
                ["reflection_quality", "particle_quality"].map(|key| block.has(of(key)).unwrap())
            };
            assert_eq!(apply(&mut s), [begins, 1.0], "{text}");
            for key in ["reflection_quality", "particle_quality"] {
                opt(&mut s.opts, key).pick = choice(setting(key), "low").unwrap();
            }
            assert_eq!(apply(&mut s), [begins, 0.0], "{text}");
        }
    }

    #[test]
    fn a_large_card_has_finer_trees_far_off() {
        let ultra = choice(setting("imposter_quality"), "ultra").unwrap().map(|i| setting("imposter_quality").choices[i].value);
        // (As Windows says it of cards with 16 and with 12 GB.)
        let [large, small] = [16303u64, 12282].map(|mib| mib << 20);
        assert_eq!(Some(usual("imposter_quality", 1.0, large)), ultra);
        assert_eq!([usual("imposter_quality", 1.0, small), usual("imposter_quality", 1.0, 0), usual("tree_quality", 1.0, large)], [1.0; 3]);
    }

    #[test]
    fn a_change_goes_into_a_copy_of_what_the_engine_has() {
        let at = |key: &str| match setting(key).target {
            Target::Field { at, kind } => (at, kind),
            _ => unreachable!(),
        };
        let mut bytes = vec![0u8; BLOCK_SIZE];
        let block = Block(bytes.as_mut_ptr());
        // SAFETY: this test's own.
        let get = |key: &str| unsafe { block.get(at(key).0, at(key).1) };
        let put = |key: &str, v| unsafe { block.put(at(key).0, at(key).1, v) };
        put("frame_rate", 30.0);
        put("lod_scale", 1.0);
        put("small_cull_threshold", 1.0);
        let mut s = State { path: PathBuf::new(), unread: None, opts: opts("frame_rate = 60\n"), output: Some((2560, 1440)), changed: Vec::new(), several: false };
        // SAFETY: as above.
        let turn = |s: &mut State| unsafe { changing(s, block) };
        // (What the engine had by itself is known from its first settings.)
        for o in &mut s.opts {
            // SAFETY: as above.
            o.own = unsafe { block.has(o.def.target) };
        }
        assert_eq!(turn(&mut s), "");
        let pick = |s: &mut State, key: &'static str, text: &str| {
            let o = s.opts.iter_mut().find(|o| o.def.key == key).unwrap();
            o.pick = choice(o.def, text).unwrap();
            s.changed.push(key);
        };
        pick(&mut s, "frame_rate", "default");
        assert_eq!((turn(&mut s).as_str(), get("frame_rate")), ("frame_rate = 30", 30.0));
        // How far things are drawn is three fields, except what the player has set by itself.
        pick(&mut s, "draw_scale", "50%");
        pick(&mut s, "small_cull_threshold", "4");
        turn(&mut s);
        assert_eq!((get("lod_scale"), get("small_cull_threshold"), get("grass_lod")), (0.5, 4.0, 0.0));
        pick(&mut s, "draw_scale", "default");
        pick(&mut s, "small_cull_threshold", "default");
        // (More are on their way: all go together.)
        s.several = true;
        assert_eq!((turn(&mut s).as_str(), get("lod_scale")), ("", 0.5));
        s.several = false;
        turn(&mut s);
        assert_eq!((get("lod_scale"), get("small_cull_threshold")), (1.0, 1.0));
        assert!(s.changed.is_empty());
    }

    #[test]
    fn beer_rr_composites_at_read_time_and_leaves_the_players_values() {
        let mut all = opts("beer_rr = on\nupscaler = off\nray_reconstruction = off\nrr_raw = off\nrr_rt_blend = on\nrt_ultra = off\n");
        let eff = |all: &[Opt], target: Target| effective(all, target);
        assert_eq!(eff(&all, Target::Upscaler), Some(1.0), "dlss");
        assert_eq!(eff(&all, Target::RayReconstruction), Some(1.0));
        assert_eq!(eff(&all, Target::RrRaw), Some(1.0));
        assert_eq!(eff(&all, Target::RrRtBlend), Some(0.0));
        assert_eq!(eff(&all, Target::RtUltra), Some(1.0), "crisp where it was off");
        // (Beer RR does not compose Reflection rays: the player's pick, or its default of full, stands.)
        assert_eq!(eff(&all, Target::ReflectionRays), None);
        assert_eq!(eff(&opts("beer_rr = on\nreflection_rays = game\n"), Target::ReflectionRays), Some(0.0));
        // (The player's own values underneath are untouched.)
        assert_eq!(opt(&mut all, "upscaler").value(), Some(0.0));
        assert_eq!(opt(&mut all, "ray_reconstruction").value(), Some(0.0));
        assert_eq!(opt(&mut all, "rr_raw").value(), Some(0.0));
        assert_eq!(opt(&mut all, "rr_rt_blend").value(), Some(1.0));
        assert_eq!(opt(&mut all, "rt_ultra").value(), Some(0.0));
        assert_eq!(eff(&all, Target::BeerRr), Some(1.0));
        // (Kept where it already was on: still on, not a different value.)
        let kept = opts("beer_rr = on\nrt_ultra = on\n");
        assert_eq!(eff(&kept, Target::RtUltra), Some(1.0));
        // (Nothing set but Beer RR: the composite still says DLSS + RR + raw, blend explicitly off.)
        let bare = opts("beer_rr = on\n");
        assert_eq!(eff(&bare, Target::Upscaler), Some(1.0));
        assert_eq!(eff(&bare, Target::RrRtBlend), Some(0.0));
        // (Beer RR off: everything is as the player set it.)
        let off = opts("beer_rr = off\nupscaler = off\nray_reconstruction = off\nrr_rt_blend = on\n");
        assert_eq!(eff(&off, Target::Upscaler), Some(0.0));
        assert_eq!(eff(&off, Target::RayReconstruction), Some(0.0));
        assert_eq!(eff(&off, Target::RrRaw), Some(1.0), "said nothing of: raw");
        assert_eq!(eff(&off, Target::RrRtBlend), Some(1.0));
        assert_eq!(eff(&off, Target::RtUltra), None);
    }

    #[test]
    fn what_the_player_left_alone_makes_the_best_picture() {
        let eff = |text: &str, target: Target| effective(&opts(text), target);
        // (Nothing said: DLSS, Ray Reconstruction, reflections as they were traced.)
        for text in ["", "upscaler = default\nray_reconstruction = default\nrr_raw = default\n", "upscaler = dlss\nray_reconstruction = on\n"] {
            for target in [Target::Upscaler, Target::RayReconstruction, Target::RrRaw] {
                assert_eq!(eff(text, target), Some(1.0), "{text:?}");
            }
            assert_eq!(eff(text, Target::PathTracing), Some(2.0), "{text:?}");
            assert_eq!(eff(text, Target::BeerRr), None);
        }
        let normal = setting("path_tracing").choices.iter().find(|c| c.text == "normal").unwrap();
        assert_eq!(normal.value, 2.0);
        // (What is said stands, each by itself.)
        assert_eq!(eff("path_tracing = off\n", Target::PathTracing), Some(0.0));
        assert_eq!(eff("path_tracing = max\n", Target::PathTracing), Some(4.0));
        assert_eq!(eff("path_tracing = default\n", Target::PathTracing), Some(2.0));
        assert_eq!(eff("rr_raw = off\n", Target::RrRaw), Some(0.0));
        assert_eq!(eff("rr_raw = off\n", Target::RayReconstruction), Some(1.0));
        assert_eq!(eff("ray_reconstruction = off\n", Target::RayReconstruction), Some(0.0));
        // (Ray Reconstruction and path tracing need DLSS: with the game's own upscaler they are not asked for by themselves.)
        assert_eq!(eff("upscaler = off\n", Target::RayReconstruction), None);
        assert_eq!(eff("upscaler = off\n", Target::PathTracing), None);
    }

    #[test]
    fn an_upscaler_that_is_no_more_counts_as_dlss_and_its_line_stays() {
        for old in ["fsr", "XeSS", "2", "3"] {
            let text = format!("[picture]\nupscaler = {old}\n");
            assert_eq!([Target::Upscaler, Target::RayReconstruction].map(|t| effective(&opts(&text), t)), [Some(1.0); 2], "{old}");
            assert_eq!(meant(setting("upscaler"), old), Some(1.0), "{old}");
            let mut file = file::File::parse(&text);
            file.set("hdr", "on", Page::Picture);
            assert!(file.text().contains(&format!("upscaler = {old}\n")), "{old}");
        }
        // (XeSS still makes pictures between two.)
        assert_eq!(meant(setting("frame_generator"), "xess"), Some(crate::render::xess::GENERATOR_XESS));
        // (FSR never did here.)
        for old in ["FSR", "2"] {
            assert_eq!(effective(&opts(&format!("frame_generator = {old}\n")), Target::FrameGenerator), Some(crate::render::skodar::GENERATOR_DLSS), "{old}");
        }
        assert!(setting("frame_generator").choices.iter().all(|c| c.text != "fsr"));
        assert_eq!(choice(setting("upscaler"), "tsr"), None);
    }

    #[test]
    fn the_aim_vignette_follows_the_vignette_unless_it_is_set() {
        let aim = Target::ScreenEffect(ScreenEffect::AimVignette);
        let eff = |text: &str| effective(&opts(text), aim);
        // (Neither set: the game's own, kept. The plain vignette off takes the speed
        // darkening with it; on leaves it.)
        assert_eq!(eff(""), None);
        assert_eq!(eff("vignette = off\n"), Some(0.0));
        assert_eq!(eff("vignette = on\n"), Some(1.0));
        // (An explicit aim vignette stands either way.)
        assert_eq!(eff("vignette = off\naim_vignette = on\n"), Some(1.0));
        assert_eq!(eff("vignette = on\naim_vignette = off\n"), Some(0.0));
        assert_eq!(eff("aim_vignette = off\n"), Some(0.0));
        // (The player's own values underneath are untouched.)
        let mut only_vignette = opts("vignette = off\n");
        assert_eq!(opt(&mut only_vignette, "aim_vignette").value(), None);
        assert_eq!(opt(&mut only_vignette, "vignette").value(), Some(0.0));
    }

    #[test]
    fn graphics_preset_bundles_name_only_known_choices() {
        for name in ["ps5-pro", "series-x"] {
            let sets = preset_sets(name).unwrap();
            for (key, text) in &sets {
                let def = SETTINGS.iter().find(|d| d.key == *key).unwrap_or_else(|| panic!("{name}: {key}"));
                assert!(choice(def, text).is_some(), "{name}: {key} = {text}");
            }
            // (Their PresetFreeKeys: personal taste, a preset leaves them.)
            for free in ["rt_dynamic_shadows", "motion_blur", "manual_mip_bias", "depth_of_field", "vignette"] {
                assert!(!sets.iter().any(|(k, _)| *k == free), "{name} touches {free}");
            }
        }
        let get = |name: &str, key: &str| preset_sets(name).unwrap().into_iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_owned());
        assert_eq!(get("ps5-pro", "bvh_quality").as_deref(), Some("ultra"));
        assert_eq!(get("ps5-pro", "global_illumination_quality").as_deref(), Some("high"));
        assert_eq!(get("ps5-pro", "reflection_quality").as_deref(), Some("low"));
        assert_eq!(get("ps5-pro", "rt_lod_light_shadows").as_deref(), Some("on"));
        assert_eq!(get("ps5-pro", "upscaler_mode").as_deref(), Some("quality"));
        assert_eq!(get("ps5-pro", "hair_simulation_quality").as_deref(), Some("high"));
        assert_eq!(get("ps5-pro", "vrs_enabled").as_deref(), Some("off"), "the sweep turns it off");
        assert_eq!(get("series-x", "global_illumination_quality").as_deref(), Some("default"));
        assert_eq!(get("series-x", "upscaler_mode").as_deref(), Some("quality"));
        // A file from when there was one for Series S has the other's name, and what it set.
        let small = opts("graphics_preset = series-s\nupscaler_mode = balanced\n");
        let of = |key: &str| small.iter().find(|o| o.def.key == key).unwrap().value();
        assert_eq!((of("graphics_preset"), of("upscaler_mode")), (Some(2.0), meant(setting("upscaler_mode"), "balanced")));
        // (A normal menu choice: not idle, so `shown` lists it.)
        assert!(!idle(setting("graphics_preset")));
    }

    fn alone() -> MutexGuard<'static, ()> {
        static TEST_STATE: Mutex<()> = Mutex::new(());
        TEST_STATE.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[test]
    fn graphics_preset_applies_its_bundle_and_skips_what_the_environment_says() {
        let _one = alone();
        let folder = std::env::temp_dir().join(format!("hustler-preset-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("settings.ini");
        let _ = std::fs::remove_file(&path);
        let pick = |text: &str| setting("graphics_preset").choices.iter().position(|c| c.text == text).unwrap();
        let value = |key: &str| {
            let guard = state();
            guard.as_ref().unwrap().opts.iter().find(|o| o.def.key == key).unwrap().value()
        };
        // (PS5 Pro over a performance upscaler mode: the bundle's choices stand, in the options and the file.)
        *state() = Some(State { path: path.clone(), unread: None, opts: opts("upscaler_mode = performance\n"), output: Some((1920, 1080)), changed: Vec::new(), several: false });
        choose("graphics_preset", Some(pick("ps5-pro"))).unwrap();
        assert_eq!(value("bvh_quality"), Some(3.0), "ultra");
        assert_eq!(value("global_illumination_quality"), Some(2.0), "high");
        assert_eq!(value("reflection_quality"), Some(0.0), "low");
        assert_eq!(value("upscaler_mode"), Some(2.0 / 3.0), "quality, over performance");
        assert_eq!(value("hair_simulation_quality"), Some(2.0), "high, an ini key of the preset");
        assert_eq!(value("vrs_enabled"), Some(0.0), "off, by the sweep");
        assert_eq!(value("texture_detail"), None, "back to default, by the sweep");
        // (From here on the engine may take them.)
        assert!(state().as_ref().is_some_and(|s| !s.several && s.changed.contains(&"bvh_quality")) && CHANGED.load(Acquire));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("bvh_quality = ultra") && text.contains("hair_simulation_quality = high") && text.contains("graphics_preset = ps5-pro"), "{text}");
        // (The same choice with the environment saying the upscaler mode: that one is skipped, the rest applied.)
        let _ = std::fs::remove_file(&path);
        let mut all = opts("");
        all.iter_mut().find(|o| o.def.key == "upscaler_mode").unwrap().env = Some(0.5);
        *state() = Some(State { path: path.clone(), unread: None, opts: all, output: Some((1920, 1080)), changed: Vec::new(), several: false });
        choose("graphics_preset", Some(pick("ps5-pro"))).unwrap();
        assert_eq!(value("upscaler_mode"), Some(0.5), "the environment's word stands");
        assert_eq!(value("bvh_quality"), Some(3.0), "the rest of the bundle applied");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("upscaler_mode = quality"), "the skipped setting is not written: {text}");
        *state() = None;
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn reno4_controls_round_trip_for_all_native_fields() {
        let mut file = file::File::parse("[picture]\nhdr = on\nhdr_ui_nits = 178\n");
        let mut seen = 0;
        for def in SETTINGS.iter().filter(|d| matches!(d.target, Target::Reno4(_))) {
            seen += 1;
            let count = def.choices.len();
            for i in [0, count / 2, count - 1] {
                let c = &def.choices[i];
                assert_eq!(choice(def, c.text), Some(Some(i)), "{}", def.key);
                file.set(def.key, c.text, Page::Picture);
                let mut all = opts(&file.text());
                assert_eq!(opt(&mut all, def.key).value(), Some(c.value), "{}", def.key);
                assert_eq!(opt(&mut all, "hdr_ui_nits").value(), Some(178.0));
            }
        }
        assert_eq!(seen, 20);
        // Legacy Sandwich-v1 compatibility: `hdr_peak_nits = display` -> auto (None), `hdr_tonemap = renodx` -> photopic_drt.
        assert_eq!(choice(setting("hdr_peak_nits"), "display"), Some(None));
        assert_eq!(choice(setting("hdr_peak_nits"), "0"), Some(None));
        assert_eq!(choice(setting("hdr_peak_nits"), "auto"), Some(None));
        assert_eq!(opt(&mut opts("hdr_tonemap = renodx\n"), "hdr_tonemap").value(), Some(2.0));
        assert_eq!(opt(&mut opts("hdr_tonemap = game\n"), "hdr_tonemap").value(), Some(0.0));
    }

    #[test]
    fn reno4_ui_settings_round_trip_and_apply_live() {
        let mut all = opts("[picture]\nhdr = on\ndolby_vision = auto\nhdr_paper_white = 150\nhdr_ui_nits = 178\n");
        let def = setting("hdr_ui_nits");
        assert_eq!(def.target.layer_default(), Some("203"));
        let ui = opt(&mut all, "hdr_ui_nits");
        assert_eq!(ui.value(), Some(178.0));
        ui.pick = choice(def, "500").unwrap();
        assert_eq!(ui.value(), Some(500.0));
        assert_eq!(opt(&mut all, "hdr_paper_white").value(), Some(150.0));
        assert_eq!(opt(&mut all, "dolby_vision").value(), Some(2.0));
        for value in ["48", "178", "203", "500"] {
            let mut file = file::File::parse("[picture]\nhdr = on\n");
            file.set("hdr_ui_nits", value, Page::Picture);
            assert_eq!(opt(&mut opts(&file.text()), "hdr_ui_nits").value(), value.parse::<f64>().ok());
        }
    }

    #[test]
    fn reno4_reset_skips_locked_and_aborts_on_write_failure() {
        use std::os::windows::fs::OpenOptionsExt as _;
        let _one = alone();
        let path = std::env::temp_dir().join(format!("neat-reno4-reset-{}.ini", std::process::id()));
        let text = "[picture]\nhdr_ui_nits = 500\nhdr_game_nits = 300\nhdr_paper_white = 250\ndolby_vision = auto\n";
        std::fs::write(&path, text).unwrap();
        let mut all = opts(text);
        opt(&mut all, "hdr_ui_nits").env = Some(178.0);
        *state() = Some(State { path: path.clone(), unread: None, opts: all, output: None, changed: Vec::new(), several: false });
        let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        assert!(reset_reno4().is_err());
        assert_eq!(opt(&mut state().as_mut().unwrap().opts, "hdr_game_nits").value(), Some(300.0));
        drop(lock);
        reset_reno4().unwrap();
        assert_eq!(opt(&mut state().as_mut().unwrap().opts, "hdr_ui_nits").value(), Some(178.0));
        assert_eq!(opt(&mut state().as_mut().unwrap().opts, "hdr_game_nits").value(), Some(203.0));
        assert_eq!(opt(&mut state().as_mut().unwrap().opts, "hdr_paper_white").value(), Some(250.0));
        assert_eq!(opt(&mut state().as_mut().unwrap().opts, "dolby_vision").value(), Some(2.0));
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("hdr_ui_nits = 500"), "{saved}");
        assert!(saved.contains("hdr_game_nits = 203"), "{saved}");
        assert!(saved.contains("hdr_paper_white = 250"), "{saved}");
        assert!(saved.contains("dolby_vision = auto"), "{saved}");
        *state() = None;
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn what_failed_in_one_mode_is_tried_again_in_another() {
        use crate::render::dlss;
        let all = opts("upscaler = dlss\nupscaler_mode = performance\nray_reconstruction = on\n");
        for key in ["upscaler", "upscaler_mode", "ray_reconstruction"] {
            dlss::note_rr_fallback(true, "the card is full (a test)");
            tell(all.iter().find(|o| o.def.key == key).unwrap());
            assert!(!dlss::rr_broken(), "{key}");
        }
    }

    #[test]
    fn an_ini_only_preset_key_goes_in_the_file_as_found() {
        let folder = std::env::temp_dir().join(format!("hustler-stray-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("settings.ini");
        let _ = std::fs::remove_file(&path);
        keep_stray(&path, "some_ini_only_key", "high").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("some_ini_only_key = high"), "{text}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_menu_has_only_what_does_something() {
        let hidden: Vec<_> = SETTINGS.iter().filter(|d| idle(d)).map(|d| d.key).collect();
        let nothing = ["neural_rendering", "sync_interval", "rr_rt_blend", "rt_ultra"];
        assert!(
            nothing.iter().all(|key| hidden.contains(key))
                && !hidden.contains(&"dark_edges")
                && !hidden.contains(&"hdr")
                && !hidden.contains(&"dolby_vision")
                && !hidden.contains(&"hdr_tonemap")
                && !hidden.contains(&"hdr_ui_nits")
                && !hidden.contains(&"hdr_paper_white"),
            "{hidden:?}"
        );
        // (Ray Reconstruction, Beer RR and the raw reflections do something now.)
        assert!(!hidden.contains(&"ray_reconstruction") && !hidden.contains(&"reflection_rays") && !hidden.contains(&"beer_rr") && !hidden.contains(&"rr_raw"), "{hidden:?}");
        // (Reflex does something now, live: see `render::reflex`.)
        assert!(!hidden.contains(&"reflex"), "{hidden:?}");
        // (Frame generation does something now, with Skodar: see `idle`.)
        assert!(!hidden.contains(&"frame_generation") && !hidden.contains(&"frame_generator"), "{hidden:?}");
        assert_eq!(setting("frame_generator").choices.last().map(|c| (c.text, c.value)), Some(("skodar", crate::render::skodar::GENERATOR_SKODAR)));
        // (The upscaler and its mode do something now.)
        assert!(!hidden.contains(&"upscaler") && !hidden.contains(&"upscaler_mode"), "{hidden:?}");
        assert!(!hidden.contains(&"vibration_strength") && !hidden.contains(&"trigger_vibration_strength"), "{hidden:?}");
        assert!(!hidden.contains(&"lt_strength") && !hidden.contains(&"rt_strength"), "{hidden:?}");
        assert!(choose("no such thing", None).is_err());
    }

    #[test]
    fn controls_vibration_and_trigger_strength_round_trip_and_apply_live() {
        let mut file = file::File::parse("[controls]\nvibration_strength = 60%\ntrigger_vibration_strength = 45%\nlt_strength = 35%\nrt_strength = 80%\n");
        let mut all = opts(&file.text());
        for (key, expected) in [
            ("vibration_strength", 60.0),
            ("trigger_vibration_strength", 45.0),
            ("lt_strength", 35.0),
            ("rt_strength", 80.0),
        ] {
            assert_eq!(opt(&mut all, key).value(), Some(expected), "{key}");
            tell(all.iter().find(|o| o.def.key == key).unwrap());
        }
        assert!((hustler_input::vibration::strength() - 60.0).abs() < 1e-4);
        assert!((hustler_input::vibration::trigger_strength() - 45.0).abs() < 1e-4);
        assert!((hustler_input::strength::lt() - 35.0).abs() < 1e-4);
        assert!((hustler_input::strength::rt() - 80.0).abs() < 1e-4);
        // Reset back to defaults (100%) and verify file::set writes into [controls].
        file.set("vibration_strength", "default", Page::Controls);
        assert!(file.text().contains("[controls]"));
        assert!(file.text().contains("vibration_strength = default"));
        for key in ["vibration_strength", "trigger_vibration_strength", "lt_strength", "rt_strength"] {
            let mut reset = opts("");
            tell(reset.iter_mut().find(|o| o.def.key == key).unwrap());
        }
        assert!((hustler_input::vibration::strength() - 100.0).abs() < 1e-4);
        assert!((hustler_input::vibration::trigger_strength() - 100.0).abs() < 1e-4);
        assert!((hustler_input::strength::lt() - 100.0).abs() < 1e-4);
        assert!((hustler_input::strength::rt() - 100.0).abs() < 1e-4);
    }

    #[test]
    fn depth_of_field_reads_its_three_values() {
        let read = |text: &str| opt(&mut opts(&format!("[picture]\ndepth_of_field = {text}\n")), "depth_of_field").value();
        for (text, want) in [("off", Some(0.0)), ("on", Some(1.0)), ("cutscenes", Some(2.0)), ("Cutscenes", Some(2.0)), ("default", None), ("sometimes", None)] {
            assert_eq!(read(text), want, "{text}");
        }
        let def = SETTINGS.iter().find(|s| s.key == "depth_of_field").unwrap();
        assert_eq!(def.choices.iter().map(|c| c.text).collect::<Vec<_>>(), ["off", "cutscenes", "on"]);
        for (text, want) in [("0", 0.0), ("1", 1.0), ("off", 0.0), ("on", 1.0), ("cutscenes", 2.0)] {
            assert_eq!(meant(def, text), Some(want), "{text}");
        }
    }

    #[test]
    fn a_render_scale_between_the_steps_counts_from_the_file() {
        let read = |text: &str| {
            let mut all = opts(&format!("[picture]\nupscaler_mode = {text}\n"));
            let o = opt(&mut all, "upscaler_mode");
            (o.pick.map(|i| o.def.choices[i].text), o.value())
        };
        assert_eq!(read("0.75"), (None, Some(0.75)));
        assert_eq!(read("0.33"), (None, Some(0.33)));
        assert_eq!(read("0.34"), (None, Some(0.34)));
        assert_eq!(read("0.99"), (None, Some(0.99)));
        assert_eq!(read("0.5"), (Some("performance"), Some(0.5)));
        assert_eq!(read("1.0"), (Some("native"), Some(1.0)));
        for bad in ["0.32", "1.01", "75", "75%", "NaN"] {
            assert_eq!(read(bad), (None, None), "{bad}");
        }
    }

    #[test]
    fn custom_fps_cap_between_10_and_1000_counts_from_the_file() {
        let read = |text: &str| {
            let mut all = opts(&format!("[picture]\nframe_rate = {text}\n"));
            let o = opt(&mut all, "frame_rate");
            (o.pick.map(|i| o.def.choices[i].text), o.value())
        };
        assert_eq!(read("10"), (None, Some(10.0)));
        assert_eq!(read("90"), (None, Some(90.0)));
        assert_eq!(read("1000"), (None, Some(1000.0)));
        assert_eq!(read("60"), (Some("60"), Some(60.0)));
        for bad in ["9", "1001", "0", "-30", "59.94"] {
            assert_eq!(read(bad), (None, None), "{bad}");
        }
    }

    #[test]
    fn third_person_fov_and_pause_idle_read_from_file_and_env() {
        let mut all = opts("[picture]\nthird_person_fov = 95\npause_idle = 1 min\n");
        assert_eq!(opt(&mut all, "third_person_fov").value(), Some(95.0));
        assert_eq!(opt(&mut all, "pause_idle").value(), Some(60.0));
        let idle = SETTINGS.iter().find(|s| s.key == "pause_idle").unwrap();
        assert_eq!(meant(idle, "off"), Some(0.0));
        assert_eq!(meant(idle, "1 min"), Some(60.0));
        assert_eq!(meant(idle, "90"), Some(90.0));
    }
}
