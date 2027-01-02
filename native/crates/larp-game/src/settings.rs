//! The title's graphics settings the layer offers the player (the
//! settings file and the menu over the game, `larp_hle::settings`):
//! where each lies in the title's settings block, its type, the values
//! offered, and when a change reaches the picture.
//!
//! The block (0x6F8 bytes) is the one `frame_settings_mgr_apply` takes
//! and makes current: a profile part at +0x10 and the system part at
//! +0x450, whose graphics part is at +0x460, its advanced graphics part
//! at +0x4E0 and its video part at +0x628. Offsets here are of the
//! block, as read in the title's code.

/// The size of a settings block.
pub const BLOCK_SIZE: usize = 0x6F8;

/// How a field is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One byte, 0 or 1.
    Bool,
    U32,
    I32,
    F32,
}

/// What an option sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A field of the title's settings block, at this offset.
    Field { at: usize, kind: Kind },
    /// The render size while an upscaler of ours answers the title's, as
    /// a part of the output size (`apps/larp` `fsr_render_size`).
    UpscalerScale,
    /// The driver's low latency mode (`larp_gpu::reflex`): 0 off, 1 on,
    /// 2 on with boost.
    Reflex,
    /// Native experimental Frame Warp & Async Reprojection (`larp_gpu::framewarp`):
    /// 0 off (default), 1 auto (NVIDIA Reflex 2 / Native), 2 nvidia, 3 native, 4 async.
    FrameWarp,
    /// What answers the title's upscaler (`hustler_pc::render::dlss`): 0
    /// the title's own, 1 DLSS. (2 and 3 were FSR and XeSS once.)
    Upscaler,
    /// The upscaled picture's sharpening (`larp_gpu::sharpen`): 0 off
    /// to 1.
    Sharpening,
    /// Which sharpening filter runs on DLSS output (`larp_gpu::sharpen`):
    /// 0 AMD RCAS (default), 1 AMD CAS.
    Sharpener,
    /// Path traced light in the place of the title's own: 0 off, 1 light to 4 the most.
    PathTracing,
    /// DLSS Ray Reconstruction: 0 off, 1 on.
    RayReconstruction,
    /// How the rays of reflections find what they show, under Ray Reconstruction: 0 in the picture first (the title's way), 1 every ray traced.
    ReflectionRays,
    /// Beer RR (Crisp Reflections): a composite toggle, 0 off, 1 on. While
    /// on, the effective upscaler is DLSS, Ray Reconstruction is on, raw
    /// reflections are on, the RR/RT blend is off and ray tracing quality
    /// is on (kept where it already was, crisp where it was off); the
    /// player's own values for those keys are left as they were set.
    BeerRr,
    /// Raw reflections under Ray Reconstruction (Beer RR): 0 off, 1 on.
    RrRaw,
    /// The RR ray-tracing blend: 0 off, 1 on. Beer RR turns it off.
    RrRtBlend,
    /// Ray tracing quality (the old renderer's RT ultra): 0 off, 1 on.
    RtUltra,
    /// DLSS 5 neural rendering on the finished picture
    /// (`larp_gpu::dlss::nr`, experimental): 0 off, 1 on.
    NeuralRendering,
    /// The size its model works at, each side as a part of the picture's
    /// (`larp_gpu::dlss::nr::ask_scale`): 1, 0.75 or 0.5.
    NeuralRenderingScale,
    /// The pictures frame generation makes to each of the title's frames
    /// (`larp_gpu::dlssfg`): 0 none, 1 to 3.
    FrameGeneration,
    /// What generates them (`larp_gpu::dlssfg` in the old renderer,
    /// `hustler_pc::render::skodar` for Skodar and
    /// `hustler_pc::render::xess` for XeSS here): 1 DLSS, 2 FSR,
    /// 3 XeSS, 4 Skodar (DLSS through Streamline).
    FrameGenerator,
    /// The levels below the title's choice every streamed texture is asked
    /// for (`larp_gpu::cardmem` `ask_texture_drop`): 0 to 2.
    TextureDetail,
    /// The title's first-person camera: 0 off, 1 on.
    FirstPerson,
    /// Horizontal field of view in whole degrees at 16:9. Default leaves the camera alone.
    FirstPersonFov,
    /// Third-person horizontal field of view in whole degrees at 16:9. Default leaves the camera alone.
    ThirdPersonFov,
    /// Paused and untouched for so many seconds, the game goes at 5 frames a second (0: never).
    PauseIdle,
    /// One of the title's screen effects ([`ScreenEffect`]): 0 left out, 1 kept (the
    /// title's own look).
    ScreenEffect(ScreenEffect),
    /// A size, two u32 fields of the title's settings block: the width at
    /// `width_at`, the height at `height_at`. Its choices' values are
    /// [`size`]'s.
    OutputSize { width_at: usize, height_at: usize },
    /// How the presentation window is shown (`larp_gpu::ask_display_mode`):
    /// 0 windowed, 1 borderless fullscreen (default; Alt+Enter toggles).
    DisplayMode,
    /// HDR10 output (`hustler_pc::render::hdr`): 0 off (SDR), 1 on (HDR10 with RenoDX.4).
    Hdr,
    /// Opt-in Windows Dolby Vision metadata isolation (`hustler_pc::render::hdr::dolby`):
    /// 0 off (default), 2 auto (engage when Windows reports DV active), 1 on (always suppress HDR10 static metadata).
    DolbyVision,
    /// One RenoDX.4 PhotopicDRT shader control (`shaders/reno4/control.rs`), indexed by dword slot in `b13 space50`.
    Reno4(usize),
    /// Game HUD/UI brightness in HDR (`hdr_ui_nits`, field 13 in `b13 space50`, 48..=500 nits, default 203).
    HdrUiNits,
    /// NEAT overlay (F9/F10) brightness in HDR (`hdr_paper_white`, 80..=500 nits, default 150).
    HdrPaperWhite,
    /// Composite draw distance scale (`lod_scale`, `grass_lod`, and inverse
    /// `small_cull_threshold` for `< 100%`) applied dynamically to un-overridden fields.
    DrawScale,
    /// Live ambient & scenario pedestrian crowd density multiplier (`larp_hle::population`).
    CrowdDensity,
    /// Live road & parked vehicle traffic density multiplier (`larp_hle::population`).
    TrafficDensity,
    /// How much of the title's warm tint stays, 0 to 1 (`hustler_pc::engine::color_filter`).
    ColorFilter,
    /// Where the HUD, the menus and the HUD of the mini-games stand on a picture wider than 16:9:
    /// 0 in the 16:9 middle, 1 at the screen's edges (`hustler_pc::engine::wide_interface`).
    HudPlacement,
    /// F9 performance overlay size relative to the monitor's text scale.
    PanelScale,
    /// Which top corner the F9 performance overlay sits in
    /// (`larp_gpu::overlay::ask_panel_side`): 0 left, 1 right.
    PanelSide,
    /// A console graphics preset, applied as a bundle by the runner when
    /// chosen: 0 off (no preset), 1 PS5 Pro, 2 Series X. (3 was Series S.)
    GraphicsPreset,
    /// The pause menu's Exit Game item shown, ending the title (built-in,
    /// from the Exit Game mod, skuza-oss/vodka#2857): 0 off, 1 on.
    ExitGameMenu,
    /// Rain where the title's data says rain and none falls: 0 off, 1 on.
    RainFix,
    /// Controller grip vibration & DualSense haptics strength (0..=100%).
    VibrationStrength,
    /// Controller trigger vibration strength (Xbox impulse triggers & DualSense trigger rumble, 0..=100%).
    TriggerVibrationStrength,
    /// Keyboard/mouse left-trigger key press strength (5..=100%).
    LtStrength,
    /// Keyboard/mouse right-trigger key press strength (5..=100%).
    RtStrength,
}

impl Target {
    /// The text of what the layer does with one of its own options left
    /// at default; `None` for a field of the title's, whose default is the
    /// title's value.
    pub const fn layer_default(self) -> Option<&'static str> {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } => None,
            Target::Upscaler => Some("dlss"),
            Target::UpscalerScale => Some("quality"),
            Target::Sharpening => Some("0.2"),
            Target::RayReconstruction => Some("on with DLSS"),
            Target::RrRaw => Some("on"),
            Target::PathTracing => Some("normal with DLSS"),
            Target::BeerRr | Target::RrRtBlend | Target::RtUltra => Some("off"),
            Target::ReflectionRays => Some("full"),
            Target::NeuralRendering => Some("off"),
            Target::NeuralRenderingScale => Some("100%"),
            Target::Sharpener => Some("rcas"),
            Target::Reflex => Some("on"),
            Target::FrameWarp => Some("off"),
            Target::FrameGeneration => Some("off"),
            Target::FrameGenerator => Some("dlss"),
            Target::TextureDetail => Some("full"),
            Target::FirstPerson => Some("off"),
            Target::FirstPersonFov | Target::ThirdPersonFov => Some("game"),
            Target::PauseIdle => Some("off"),
            Target::ScreenEffect(_) => Some("on"),
            Target::DisplayMode => Some("borderless"),
            Target::Hdr | Target::DolbyVision => Some("off"),
            Target::Reno4(field) => Some(reno4_default(field)),
            Target::HdrUiNits => Some("203"),
            Target::HdrPaperWhite => Some("150"),
            Target::HudPlacement => Some("centered"),
            Target::DrawScale
            | Target::CrowdDensity
            | Target::TrafficDensity
            | Target::ColorFilter
            | Target::PanelScale
            | Target::VibrationStrength
            | Target::TriggerVibrationStrength
            | Target::LtStrength
            | Target::RtStrength => Some("100%"),
            Target::PanelSide => Some("right"),
            Target::GraphicsPreset => Some("off"),
            Target::ExitGameMenu | Target::RainFix => Some("on"),
        }
    }

    /// Whether it sets fields of the title's settings block (else it is one
    /// of the layer's own options).
    pub const fn in_block(self) -> bool {
        match self {
            Target::Field { .. } | Target::OutputSize { .. } | Target::DrawScale => true,
            Target::UpscalerScale
            | Target::Reflex
            | Target::FrameWarp
            | Target::Upscaler
            | Target::Sharpening
            | Target::Sharpener
            | Target::PathTracing
            | Target::RayReconstruction
            | Target::ReflectionRays
            | Target::BeerRr
            | Target::RrRaw
            | Target::RrRtBlend
            | Target::RtUltra
            | Target::NeuralRendering
            | Target::NeuralRenderingScale
            | Target::FrameGeneration
            | Target::FrameGenerator
            | Target::TextureDetail
            | Target::FirstPerson
            | Target::FirstPersonFov
            | Target::ThirdPersonFov
            | Target::PauseIdle
            | Target::ScreenEffect(_)
            | Target::DisplayMode
            | Target::Hdr
            | Target::DolbyVision
            | Target::Reno4(_)
            | Target::HdrUiNits
            | Target::HdrPaperWhite
            | Target::CrowdDensity
            | Target::TrafficDensity
            | Target::ColorFilter
            | Target::HudPlacement
            | Target::PanelScale
            | Target::PanelSide
            | Target::GraphicsPreset
            | Target::ExitGameMenu
            | Target::RainFix
            | Target::VibrationStrength
            | Target::TriggerVibrationStrength
            | Target::LtStrength
            | Target::RtStrength => false,
        }
    }
}

/// One of the title's screen effects the layer can leave out ([`Target::ScreenEffect`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenEffect {
    /// Depth of field: the circle of confusion made 0 (`larp_gpu::shader_cache`).
    DepthOfField,
    /// The vignette of the final composite (`larp_gpu::shader_cache`).
    Vignette,
    /// The darker vignette when aiming or moving fast (`apps/larp` `hooks::aim_vignette`).
    AimVignette,
    /// The screen gradient behind the dark screen edges, in the composite and the
    /// local-exposure grid (`larp_gpu::shader_cache`).
    DarkEdges,
    /// Heat-haze shimmer distortion in `PS_EarlyComposite_HeatHaze_*` and
    /// `CS_*ApplyDiffusionInScattering_HeatHaze` (`larp_gpu::shader_cache`).
    HeatHaze,
}

/// A size as one number, a [`Choice`]'s value for [`Target::OutputSize`]:
/// width x 65536 + height. Both sides are below 65536, so the number is
/// below 2^32 and an f64 holds it exactly; [`size_of`] gives the two back.
pub const fn size(width: u32, height: u32) -> f64 {
    (width as u64 * 65536 + height as u64) as f64
}

/// The width and the height of a number made by [`size`].
pub fn size_of(v: f64) -> (u32, u32) {
    let n = v as u64;
    ((n >> 16) as u32, (n & 0xFFFF) as u32)
}

/// The output sizes in the title's own fixed mode list (all 16:9). Any
/// other size of the Resolution option needs `larp-ultrawide`'s
/// any-resolution patches to be shown at that size.
pub const TITLE_SIZES: [(u32, u32); 5] = [
    (3840, 2160),
    (2560, 1440),
    (1920, 1080),
    (1664, 936),
    (1280, 720),
];

/// Whether the title lists `(width, height)` itself ([`TITLE_SIZES`]).
pub fn title_lists(width: u32, height: u32) -> bool {
    TITLE_SIZES.contains(&(width, height))
}

/// The largest the title's UI plane (its second set of back buffers) gets
/// for a `width` x `height` output, for the back-buffer budget: 3840x2160
/// for the sizes it lists; for any other, the size `larp-ultrawide` lays
/// the UI out at with default HUD scale, including the pause map adjustment
/// at native scale. On Series S the patches set the plane's target to this
/// size while `larp_hle` keeps `uiResolution` at 3840x2160.
pub fn ui_plane(width: u32, height: u32) -> (u32, u32) {
    if width == 0 || height == 0 || title_lists(width, height) {
        return (3840, 2160);
    }
    let (w, h) = (f64::from(width), f64::from(height));
    let mut k = (2160.0 / h)
        .max(3840.0 / w)
        .max(1.0)
        .min(16384.0 / w.max(h));
    if (k - 1.0).abs() <= 1e-3 {
        if u64::from(width) * 9 == u64::from(height) * 16 {
            return (width, height);
        }
        k = 1.01;
    }
    ((w * k).round() as u32, (h * k).round() as u32)
}

/// The size a `LARP_RESOLUTION`-style text names, if it is one of the
/// Resolution option's choices (case ignored, e.g. `2560x1600`) or a custom
/// even size from 640x360 to 7680x4320.
pub fn output_choice(text: &str) -> Option<(u32, u32)> {
    let def = SETTINGS
        .iter()
        .find(|s| matches!(s.target, Target::OutputSize { .. }))?;
    def.choices
        .iter()
        .find(|c| c.text.eq_ignore_ascii_case(text.trim()))
        .map(|c| size_of(c.value))
        .or_else(|| custom_size(text))
}

/// A size of the player's own (`WxH`, case ignored): both sides even, from
/// 640x360 to 7680x4320.
fn custom_size(text: &str) -> Option<(u32, u32)> {
    let (w, h) = text.trim().split_once(['x', 'X'])?;
    let side = |t: &str| (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())).then(|| t.parse::<u32>().ok())?;
    let (w, h) = (side(w)?, side(h)?);
    let fits = (640..=7680).contains(&w) && (360..=4320).contains(&h);
    (fits && w % 2 == 0 && h % 2 == 0).then_some((w, h))
}

/// When a changed value reaches the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// While it runs: the title does not list the field among those
    /// whose change needs a restart (`frame_settings_needs_restart_cmp`),
    /// and the change goes the way the title's own changes go (its
    /// settings manager's set, then its commit at the manager's update).
    Now,
    /// While it runs, by the title's frame reset: the title lists the
    /// field among those whose change it keeps apart
    /// (`frame_settings_needs_restart_cmp`). Its settings manager's set
    /// puts such a change into its restart-pending block and asks for a
    /// frame reset; at the next frame boundary the render thread commits
    /// the block, gives the alias pool back, runs the 48 callbacks that
    /// make the targets, pools and passes again from the current
    /// settings, and builds the pool anew (the frame reset).
    /// The change goes to the same set as one that takes
    /// effect at once.
    Reset,
    /// At the next start, for the reason given. Only [`Setting::at_launch`]
    /// options are excluded from the file and menu.
    Start(&'static str),
}

/// The page of the menu and the section of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// Fields whose effect was read in the title's code, and the layer's
    /// own option.
    Picture,
    /// Controller vibration and keyboard trigger strength controls.
    Controls,
    /// Fields the title reads whose effect on this host is not known.
    Untested,
}

/// One value offered: its text in the file and the menu, and the number
/// stored (as the field's kind; for one of the layer's own options, as its
/// [`Target`] says).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    pub text: &'static str,
    pub value: f64,
}

/// One option: of the file and the menu, or given at the launch alone
/// ([`Setting::at_launch`]).
#[derive(Debug, Clone, Copy)]
pub struct Setting {
    /// The file's key (ours, not the title's); the option's name in the log.
    pub key: &'static str,
    pub page: Page,
    pub label: &'static str,
    /// What it does, in one line.
    pub about: &'static str,
    pub target: Target,
    pub choices: &'static [Choice],
    pub when: When,
    /// An environment variable that sets the same thing and wins over
    /// the file.
    pub env: Option<&'static str>,
}

impl Setting {
    /// Parsed and preserved in settings.ini, never listed by either settings UI.
    pub const fn ini_only(&self) -> bool {
        matches!(self.target, Target::FrameWarp)
    }


    /// Whether the option is given at the launch alone, by its environment
    /// variable: the output size, which the launcher passes through
    /// `LARP_RESOLUTION` instead of writing into `settings.ini`.
    pub const fn at_launch(&self) -> bool {
        matches!(self.target, Target::OutputSize { .. })
    }
}

/// An option given at the launch alone has a variable to be given by.
const _: () = {
    let mut i = 0;
    while i < SETTINGS.len() {
        assert!(!SETTINGS[i].at_launch() || SETTINGS[i].env.is_some());
        i += 1;
    }
};

const fn c(text: &'static str, value: f64) -> Choice {
    Choice { text, value }
}

// Keep the INI text and the slider's numeric steps identical.
macro_rules! degrees {
    ($($angle:literal),+ $(,)?) => {
        &[$(c(stringify!($angle), $angle as f64)),+]
    };
}

const SWITCH: &[Choice] = &[c("off", 0.0), c("on", 1.0)];
const DEPTH_OF_FIELD: &[Choice] = &[c("off", 0.0), c("cutscenes", 2.0), c("on", 1.0)];
/// The title's quality levels (its enum table 0x146D70D18 also has
/// Custom 4 and Special 5, which are not offered).
const QUALITY: &[Choice] = &[c("low", 0.0), c("medium", 1.0), c("high", 2.0), c("ultra", 3.0)];
const DRAW_SCALE: &[Choice] = &[
    c("20%", 0.20),
    c("30%", 0.30),
    c("40%", 0.40),
    c("50%", 0.50),
    c("60%", 0.60),
    c("70%", 0.70),
    c("80%", 0.80),
    c("90%", 0.90),
    c("100%", 1.0),
    c("125%", 1.25),
    c("150%", 1.50),
];
/// Whole-percent strengths in 5% steps from 0% to 100% (trigger rumble).
const STRENGTH_0_100: &[Choice] = &[
    c("0%", 0.0), c("5%", 5.0), c("10%", 10.0), c("15%", 15.0), c("20%", 20.0),
    c("25%", 25.0), c("30%", 30.0), c("35%", 35.0), c("40%", 40.0), c("45%", 45.0),
    c("50%", 50.0), c("55%", 55.0), c("60%", 60.0), c("65%", 65.0), c("70%", 70.0),
    c("75%", 75.0), c("80%", 80.0), c("85%", 85.0), c("90%", 90.0), c("95%", 95.0),
    c("100%", 100.0),
];
/// Whole-percent grip vibration strengths in 5% steps from 0% to 200% (Tequila v2.0.0 `4fe1fe42`).
const STRENGTH_0_200: &[Choice] = &[
    c("0%", 0.0), c("5%", 5.0), c("10%", 10.0), c("15%", 15.0), c("20%", 20.0),
    c("25%", 25.0), c("30%", 30.0), c("35%", 35.0), c("40%", 40.0), c("45%", 45.0),
    c("50%", 50.0), c("55%", 55.0), c("60%", 60.0), c("65%", 65.0), c("70%", 70.0),
    c("75%", 75.0), c("80%", 80.0), c("85%", 85.0), c("90%", 90.0), c("95%", 95.0),
    c("100%", 100.0), c("105%", 105.0), c("110%", 110.0), c("115%", 115.0), c("120%", 120.0),
    c("125%", 125.0), c("130%", 130.0), c("135%", 135.0), c("140%", 140.0), c("145%", 145.0),
    c("150%", 150.0), c("155%", 155.0), c("160%", 160.0), c("165%", 165.0), c("170%", 170.0),
    c("175%", 175.0), c("180%", 180.0), c("185%", 185.0), c("190%", 190.0), c("195%", 195.0),
    c("200%", 200.0),
];
/// Keyboard/mouse trigger strengths in 5% steps from 5% to 100% (0% would unbind).
const STRENGTH_5_100: &[Choice] = &[
    c("5%", 5.0), c("10%", 10.0), c("15%", 15.0), c("20%", 20.0),
    c("25%", 25.0), c("30%", 30.0), c("35%", 35.0), c("40%", 40.0), c("45%", 45.0),
    c("50%", 50.0), c("55%", 55.0), c("60%", 60.0), c("65%", 65.0), c("70%", 70.0),
    c("75%", 75.0), c("80%", 80.0), c("85%", 85.0), c("90%", 90.0), c("95%", 95.0),
    c("100%", 100.0),
];
const PANEL_SCALES: &[Choice] = &[
    c("50%", 0.50),
    c("75%", 0.75),
    c("100%", 1.0),
    c("125%", 1.25),
    c("150%", 1.50),
    c("200%", 2.0),
    c("250%", 2.5),
];

/// The F9 overlay's corner.
const PANEL_SIDES: &[Choice] = &[c("left", 0.0), c("right", 1.0)];

/// Shares of the whole.
const PERCENT: &[Choice] = &[
    c("0%", 0.00), c("5%", 0.05), c("10%", 0.10), c("15%", 0.15), c("20%", 0.20), c("25%", 0.25), c("30%", 0.30),
    c("35%", 0.35), c("40%", 0.40), c("45%", 0.45), c("50%", 0.50), c("55%", 0.55), c("60%", 0.60), c("65%", 0.65),
    c("70%", 0.70), c("75%", 0.75), c("80%", 0.80), c("85%", 0.85), c("90%", 0.90), c("95%", 0.95), c("100%", 1.00),
];

const DENSITY_SCALE: &[Choice] = &[
    c("0%", 0.0),
    c("10%", 0.10),
    c("25%", 0.25),
    c("40%", 0.40),
    c("50%", 0.50),
    c("65%", 0.65),
    c("75%", 0.75),
    c("85%", 0.85),
    c("100%", 1.0),
    c("125%", 1.25),
    c("150%", 1.50),
];

const fn field(at: usize, kind: Kind) -> Target {
    Target::Field { at, kind }
}

const fn untested(
    key: &'static str,
    label: &'static str,
    about: &'static str,
    at: usize,
    kind: Kind,
    choices: &'static [Choice],
    when: When,
) -> Setting {
    Setting { key, page: Page::Untested, label, about, target: field(at, kind), choices, when, env: None }
}

include!("reno4_rows.rs");

/// Every option: those of the file and the menu in their order there, and
/// the one given at the launch alone. Left out of the
/// title's graphics, advanced graphics and video parts: what the layer's
/// presentation decides on this host (adapter and output, the other
/// resolutions, refresh rate, the window, triple buffering) and the HDR
/// fields (the layer's swap chain is not an HDR one).
pub const SETTINGS: &[Setting] = &[
    Setting {
        key: "resolution",
        page: Page::Picture,
        label: "Resolution",
        about: "Output size the title renders at: its window, its back buffers and the targets sized from the output (the render size is a part of it).",
        // video.resolutionFullscreen: frame_settings_fill_device_cfg copies
        // it into the device config and takes the mode of that size from
        // the title's own fixed list ([`TITLE_SIZES`]; one not in it
        // becomes a listed one there, while the frame resets take the
        // setting as it is). rdev_init makes the window and the back
        // buffers at the config's size, once; nothing makes the back
        // buffers again for a changed size. For unlisted sizes (16:10
        // and 3440x1440), `apps/larp` starts `larp-ultrawide`'s any-resolution
        // patches for them, which put the size in the list and give the
        // camera, the UI and the render pools its aspect.
        target: Target::OutputSize { width_at: 0x654, height_at: 0x658 },
        choices: &[
            c("5120x2160", size(5120, 2160)),
            c("5120x1440", size(5120, 1440)),
            c("3840x2400", size(3840, 2400)),
            c("3840x2160", size(3840, 2160)),
            c("3840x1600", size(3840, 1600)),
            c("3840x1200", size(3840, 1200)),
            c("3840x1080", size(3840, 1080)),
            c("3440x1440", size(3440, 1440)),
            c("2880x1920", size(2880, 1920)),
            c("2880x1800", size(2880, 1800)),
            c("2560x1600", size(2560, 1600)),
            c("2560x1440", size(2560, 1440)),
            c("2560x1080", size(2560, 1080)),
            c("2160x1440", size(2160, 1440)),
            c("1920x1200", size(1920, 1200)),
            c("1920x1080", size(1920, 1080)),
            c("1920x800", size(1920, 800)),
            c("1680x1050", size(1680, 1050)),
            c("1664x936", size(1664, 936)),
            c("1600x1200", size(1600, 1200)),
            c("1600x900", size(1600, 900)),
            c("1440x1080", size(1440, 1080)),
            c("1440x900", size(1440, 900)),
            c("1280x960", size(1280, 960)),
            c("1280x800", size(1280, 800)),
            c("1280x720", size(1280, 720)),
        ],
        when: When::Start("the title makes its window and back buffers at this size once, at start"),
        env: Some("LARP_RESOLUTION"),
    },
    Setting {
        key: "display_mode",
        page: Page::Picture,
        label: "Window mode",
        about: "Borderless: fills the whole monitor with Direct Flip and instant Alt+Tab (default). Windowed: standard movable window with a frame. Alt+Enter toggles while playing.",
        target: Target::DisplayMode,
        choices: &[c("borderless", 1.0), c("windowed", 0.0)],
        when: When::Now,
        env: Some("LARP_DISPLAY_MODE"),
    },
    Setting {
        key: "hdr",
        page: Page::Picture,
        label: "HDR10",
        about: "HDR10 output (BT.2020 PQ) with RenoDX.4 PhotopicDRT. Windows HDR is switched on for your display while the game runs, if supported; without it the picture stays SDR.",
        target: Target::Hdr,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Start("the title queries HDR capability once at startup"),
        env: Some("LARP_HDR"),
    },
    Setting {
        key: "dolby_vision",
        page: Page::Picture,
        label: "Windows Dolby Vision",
        about: "Opt-in Windows Dolby Vision metadata isolation (Coroq v1.5.1 / Tequila). Off sends standard HDR10 metadata; Auto suppresses it when Windows reports Dolby Vision active; On always suppresses it.",
        target: Target::DolbyVision,
        choices: &[c("off", 0.0), c("auto", 2.0), c("on", 1.0)],
        when: When::Now,
        env: Some("LARP_DOLBY_VISION"),
    },
    // RenoDX.4 PhotopicDRT live grading & tone mapping controls (b13 space50, 21 live controls total
    // including `hdr_ui_nits`, plus independent `hdr_paper_white` for NEAT's F9/F10 panels).
    reno4_row(0),
    reno4_row(1),
    reno4_row(2),
    Setting {
        key: "hdr_ui_nits",
        page: Page::Picture,
        label: "RenoDX UI brightness",
        about: "Game HUD and menu brightness in HDR (48 to 500 nits, 203 default). Independent of scene diffuse white and NEAT panels.",
        target: Target::HdrUiNits,
        choices: HDR_UI_NITS,
        when: When::Now,
        env: Some("LARP_HDR_UI_NITS"),
    },
    Setting {
        key: "hdr_paper_white",
        page: Page::Picture,
        label: "HDR overlay brightness",
        about: "How bright white is in NEAT's F9 and F10 panels in HDR, in nits (150 default). Game HUD follows RenoDX UI brightness.",
        target: Target::HdrPaperWhite,
        choices: &[c("80", 80.0), c("100", 100.0), c("125", 125.0), c("150", 150.0), c("175", 175.0), c("203", 203.0), c("225", 225.0), c("250", 250.0), c("275", 275.0), c("300", 300.0), c("350", 350.0), c("400", 400.0), c("500", 500.0)],
        when: When::Now,
        env: Some("LARP_HDR_PAPER_WHITE"),
    },
    reno4_row(12),
    reno4_row(4),
    reno4_row(5),
    reno4_row(6),
    reno4_row(7),
    reno4_row(8),
    reno4_row(9),
    reno4_row(10),
    reno4_row(11),
    reno4_row(27),
    reno4_row(31),
    reno4_row(32),
    reno4_row(33),
    reno4_row(28),
    reno4_row(29),
    reno4_row(30),
    reno4_row(14),
    Setting {
        key: "frame_rate",
        page: Page::Picture,
        label: "Frame-rate cap",
        about: "Frames a second the title aims for: the frame interval it asks for and the least step of its game clock.",
        // video.frameRateLimit: frame_settings_apply_display_q makes the
        // target interval and the game timer's least step from it at
        // every apply.
        target: field(0x660, Kind::U32),
        // (Hustler, 12-12: up to 240 in the menu too, for frame generation's headroom; the launch's
        // LARP_FRAME_RATE already took any value. Added after the console's four, which keep their places.)
        choices: &[c("20", 20.0), c("30", 30.0), c("40", 40.0), c("60", 60.0), c("120", 120.0), c("144", 144.0), c("240", 240.0)],
        when: When::Now,
        env: Some("LARP_FRAME_RATE"),
    },
    Setting {
        key: "upscaler",
        page: Page::Picture,
        label: "Upscaler",
        about: "DLSS draws as many pixels as Upscaler mode says and makes the full picture of them. Off is the game's own upscaler. Needs an NVIDIA RTX card.",
        target: Target::Upscaler,
        choices: &[c("off", 0.0), c("dlss", 1.0)],
        when: When::Reset,
        env: Some("LARP_UPSCALER"),
    },
    Setting {
        key: "upscaler_mode",
        page: Page::Picture,
        label: "Upscaler mode",
        about: "Native uses DLAA with DLSS. At 1920x1080, Quality renders at 1280x720.",
        target: Target::UpscalerScale,
        choices: &[
            c("native", 1.0),
            c("ultra quality", 0.77),
            c("quality", 2.0 / 3.0),
            c("balanced", 0.58),
            c("performance", 0.5),
            c("ultra performance", 1.0 / 3.0),
        ],
        when: When::Reset,
        env: Some("LARP_UPSCALER_SCALE"),
    },
    Setting {
        key: "upscaler_sharpening",
        page: Page::Picture,
        label: "Upscaler sharpening",
        about: "Sharpening strength for the upscaled picture (off to 1.0): runs AMD RCAS or CAS on DLSS's picture, none with the title's own upscaler.",
        target: Target::Sharpening,
        choices: &[
            c("off", 0.0),
            c("0.1", 0.1),
            c("0.2", 0.2),
            c("0.3", 0.3),
            c("0.4", 0.4),
            c("0.5", 0.5),
            c("0.6", 0.6),
            c("0.7", 0.7),
            c("0.8", 0.8),
            c("0.9", 0.9),
            c("1", 1.0),
        ],
        when: When::Now,
        env: Some("LARP_SHARPENING"),
    },
    Setting {
        key: "upscaler_sharpener",
        page: Page::Picture,
        label: "DLSS sharpener",
        about: "Sharpening filter used with DLSS: AMD RCAS (anti-ringing + denoise, default) or AMD CAS (contrast-adaptive micro-contrast). Switches live.",
        target: Target::Sharpener,
        choices: &[c("rcas", 0.0), c("cas", 1.0)],
        when: When::Now,
        env: Some("LARP_SHARPENER"),
    },
    Setting {
        key: "path_tracing",
        page: Page::Picture,
        label: "Path tracing",
        about: "All light follows real rays: on normal for a quarter to a third more time a frame. Paths a pixel, at most: light 1 on every other, normal 1, high 2, max 4. Needs an RTX card and DLSS, turns Ray Reconstruction on.",
        target: Target::PathTracing,
        choices: &[c("off", 0.0), c("light", 1.0), c("normal", 2.0), c("high", 3.0), c("max", 4.0)],
        when: When::Now,
        env: Some("LARP_PATH_TRACING"),
    },
    Setting {
        key: "ray_reconstruction",
        page: Page::Picture,
        label: "Ray Reconstruction",
        about: "Use DLSS to denoise ray-traced reflections and shadows. Requires nvngx_dlssd.dll. The title's spatial filters are configured at startup.",
        target: Target::RayReconstruction,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: Some("LARP_RR"),
    },
    Setting {
        key: "beer_rr",
        page: Page::Picture,
        label: "Beer RR (Crisp Reflections)",
        about: "Crisp raw reflections on Ray Reconstruction: DLSS upscaling, Ray Reconstruction on, raw reflections on, the RR/RT blend off, ray tracing quality on. Your own values for those are kept underneath.",
        target: Target::BeerRr,
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_BEER_RR"),
    },
    Setting {
        key: "rr_raw",
        page: Page::Picture,
        label: "Raw reflections",
        about: "Reflections traced at the size that is drawn and given to Ray Reconstruction as they are. Sharpest; off traces a quarter of the rays. Needs Ray Reconstruction.",
        target: Target::RrRaw,
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_RR_RAW"),
    },
    Setting {
        key: "rr_rt_blend",
        page: Page::Picture,
        label: "RR ray tracing blend",
        about: "Blend the ray-traced reflections with the title's own under Ray Reconstruction. Beer RR turns it off for raw reflections.",
        target: Target::RrRtBlend,
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_RR_RT_BLEND"),
    },
    Setting {
        key: "rt_ultra",
        page: Page::Picture,
        label: "Ray tracing quality",
        about: "The old renderer's RT ultra (crisp) ray tracing quality. Beer RR turns it on where it was off and keeps it where it was on.",
        target: Target::RtUltra,
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_RT_ULTRA"),
    },
    Setting {
        key: "reflection_rays",
        page: Page::Picture,
        label: "Reflection rays",
        about: "How reflections are found, only with Ray Reconstruction and raw reflections on. Full traces every ray and looks best. Game looks in the picture first and traces the rest, which is faster.",
        target: Target::ReflectionRays,
        choices: &[c("game", 0.0), c("full", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "graphics_preset",
        page: Page::Picture,
        label: "Graphics preset",
        about: "Console graphics (PS5 Pro, Series X) in one choice, applied at once. The game always runs as Xbox Series X.",
        target: Target::GraphicsPreset,
        choices: &[c("off", 0.0), c("ps5-pro", 1.0), c("series-x", 2.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "neural_rendering",
        page: Page::Picture,
        label: "Neural Rendering (DLSS 5)",
        about: "Off by default. Native Windows + upscaler. Get Runtimes in System. RTX 50 uses NVIDIA-signed NGX. RTX 20/30/40 uses hash-pinned openNR.",
        target: Target::NeuralRendering,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "neural_rendering_scale",
        page: Page::Picture,
        label: "Neural Rendering resolution",
        about: "Sets the model resolution. Lower settings reduce GPU work and fine detail. The display resolution stays the same.",
        target: Target::NeuralRenderingScale,
        choices: &[c("100%", 1.0), c("75%", 0.75), c("50%", 0.5)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "frame_generation",
        page: Page::Picture,
        label: "Frame generation",
        about: "Pictures generated between the title's frames: one to five to each. DLSS makes 2x on RTX 40 and 2x to 6x on RTX 50, where auto fills the screen's refresh rate. XeSS is 2x on NVIDIA. Needs DLSS upscaling.",
        target: Target::FrameGeneration,
        choices: &[c("off", 0.0), c("2x", 1.0), c("3x", 2.0), c("4x", 3.0), c("5x", 4.0), c("6x", 5.0), c("auto", 6.0)],
        when: When::Now,
        env: Some("LARP_FRAME_GENERATION"),
    },
    Setting {
        key: "frame_generator",
        page: Page::Picture,
        label: "Frame generator",
        about: "What generates the pictures between the title's frames: DLSS (Streamline; RTX 40/50; needs HAGS and the streamline\\ files; to or from it takes effect at the next start), XeSS (2x; needs the xess\\ files; Reflex rests while it runs), or Skodar (DLSS, and Streamline is in even with Frame generation off, so that it can be switched on while the game runs).",
        target: Target::FrameGenerator,
        choices: &[c("dlss", 1.0), c("xess", 3.0), c("skodar", 4.0)],
        when: When::Now,
        env: Some("LARP_FRAME_GENERATOR"),
    },
    Setting {
        key: "reflex",
        page: Page::Picture,
        label: "NVIDIA Reflex",
        about: "The driver starts each frame's game tick as late as the card can take the frame, so what the pad does shows sooner. Boost also holds the card at its highest clock. NVIDIA cards. DLSS frame generation turns it on.",
        target: Target::Reflex,
        choices: &[c("off", 0.0), c("on", 1.0), c("boost", 2.0)],
        when: When::Now,
        env: Some("LARP_REFLEX"),
    },
    Setting {
        key: "frame_warp",
        page: Page::Picture,
        label: "Reflex 2 Frame Warp (Experimental)",
        about: "Experimental NVIDIA Reflex 2 Frame Warp (requires nvngx_latewarp.dll in dlss/ or streamline/). Warps each HUDless 3D frame to your latest camera aim right before display while keeping the HUD unwarped. Best in 1st-person at high FPS without Frame Gen. Off by default.",
        target: Target::FrameWarp,
        choices: &[c("off", 0.0), c("on", 1.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "texture_detail",
        page: Page::Picture,
        label: "Texture detail",
        about: "Streamed textures one or two levels coarser than the title asks for, at every distance: each level down takes about three quarters off the nearest textures' memory on the card. For a card whose memory fills (the VRAM row of the panel, F9).",
        target: Target::TextureDetail,
        choices: &[c("full", 0.0), c("1 level down", 1.0), c("2 levels down", 2.0)],
        when: When::Now,
        env: Some("LARP_TEXTURE_DETAIL"),
    },
    Setting {
        key: "depth_of_field",
        page: Page::Picture,
        label: "Depth of field",
        about: "Off: no blur. Cutscenes: blur only during cutscenes.",
        target: Target::ScreenEffect(ScreenEffect::DepthOfField),
        choices: DEPTH_OF_FIELD,
        when: When::Now,
        env: Some("LARP_DEPTH_OF_FIELD"),
    },
    Setting {
        key: "first_person",
        page: Page::Picture,
        label: "First-person view",
        about: "Switches to the character's view on foot and while driving. F7 also toggles it. Game build 1.0.2.1 only.",
        target: Target::FirstPerson,
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_FIRST_PERSON"),
    },
    Setting {
        key: "first_person_fov",
        page: Page::Picture,
        label: "First-person FOV",
        about: "Base horizontal field of view at 16:9. Zoom still works.",
        target: Target::FirstPersonFov,
        choices: degrees![
            70, 71, 72, 73, 74, 75, 76, 77, 78, 79,
            80, 81, 82, 83, 84, 85, 86, 87, 88, 89,
            90, 91, 92, 93, 94, 95, 96, 97, 98, 99,
            100, 101, 102, 103, 104, 105, 106, 107, 108, 109,
            110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120,
        ],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "third_person_fov",
        page: Page::Picture,
        label: "Third-person FOV",
        about: "Horizontal field of view at 16:9 on foot and in vehicles. Zoom still works.",
        target: Target::ThirdPersonFov,
        choices: degrees![
            70, 71, 72, 73, 74, 75, 76, 77, 78, 79,
            80, 81, 82, 83, 84, 85, 86, 87, 88, 89,
            90, 91, 92, 93, 94, 95, 96, 97, 98, 99,
            100, 101, 102, 103, 104, 105, 106, 107, 108, 109,
            110, 111, 112, 113, 114, 115, 116, 117, 118, 119, 120,
        ],
        when: When::Now,
        env: Some("LARP_THIRD_PERSON_FOV"),
    },
    Setting {
        key: "pause_idle",
        page: Page::Picture,
        label: "Idle power saver",
        about: "Paused and untouched for this long, drops to 5 FPS until you move or press.",
        target: Target::PauseIdle,
        choices: &[c("off", 0.0), c("1 min", 60.0), c("5 min", 300.0)],
        when: When::Now,
        env: Some("LARP_PAUSE_IDLE_SECS"),
    },
    Setting {
        key: "vignette",
        page: Page::Picture,
        label: "Vignette",
        about: "Off: the corners of the picture are not darkened.",
        target: Target::ScreenEffect(ScreenEffect::Vignette),
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_VIGNETTE"),
    },
    Setting {
        key: "aim_vignette",
        page: Page::Picture,
        label: "Aim and speed vignette",
        about: "Experimental, game build 1.0.2.1 only. Off: no dark vignette when aiming or moving fast; the exposure then stays as it is too.",
        target: Target::ScreenEffect(ScreenEffect::AimVignette),
        choices: SWITCH,
        when: When::Start("the title's code is patched for it once, before it runs"),
        env: Some("LARP_AIM_VIGNETTE"),
    },
    Setting {
        key: "dark_edges",
        page: Page::Picture,
        label: "Dark screen edges",
        about: "Off: the top, the bottom and the sides of the picture are not darkened.",
        target: Target::ScreenEffect(ScreenEffect::DarkEdges),
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_DARK_EDGES"),
    },
    Setting {
        key: "heat_haze",
        page: Page::Picture,
        label: "Heat haze",
        about: "Off: the air over hot ground does not shimmer.",
        target: Target::ScreenEffect(ScreenEffect::HeatHaze),
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_HEAT_HAZE"),
    },
    Setting {
        key: "yellow_filter",
        page: Page::Picture,
        label: "Yellow filter",
        about: "How much of the game's warm yellow-green tint stays. 100% is the game's own look, 0% has none. (1.0.2.1)",
        target: Target::ColorFilter,
        choices: PERCENT,
        when: When::Now,
        env: Some("LARP_YELLOW_FILTER"),
    },
    Setting {
        key: "draw_scale",
        page: Page::Picture,
        label: "Draw distance scale",
        about: "Scales object and grass detail distances and raises small-object culling below 100% to cut CPU draw calls live.",
        target: Target::DrawScale,
        choices: DRAW_SCALE,
        when: When::Now,
        env: Some("LARP_DRAW_SCALE"),
    },
    Setting {
        key: "crowd_density",
        page: Page::Picture,
        label: "Crowd density",
        about: "Scales ambient pedestrian and scenario spawn density live (0% to 150%) to cut CPU AI and draw load (1.0.2.1).",
        target: Target::CrowdDensity,
        choices: DENSITY_SCALE,
        when: When::Now,
        env: Some("LARP_CROWD_DENSITY"),
    },
    Setting {
        key: "traffic_density",
        page: Page::Picture,
        label: "Traffic density",
        about: "Scales road and parked vehicle spawn density live (0% to 150%) to cut CPU simulation and draw load (1.0.2.1).",
        target: Target::TrafficDensity,
        choices: DENSITY_SCALE,
        when: When::Now,
        env: Some("LARP_TRAFFIC_DENSITY"),
    },
    Setting {
        key: "scaling_mode",
        page: Page::Picture,
        label: "Render scale (title's)",
        about: "The title's own render size as a part of the output size; while DLSS upscales its size is used instead.",
        // advancedGraphics.scalingMode: frame_render_ratio_by_mode_q.
        target: field(0x594, Kind::I32),
        choices: &[
            c("1/1", 0.0),
            c("1/2", 1.0),
            c("2/3", 2.0),
            c("3/4", 3.0),
            c("4/5", 4.0),
            c("5/6", 5.0),
            c("7/8", 6.0),
            c("9/10", 7.0),
            c("11/12", 8.0),
            c("14/15", 9.0),
            c("29/30", 10.0),
        ],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "taa",
        page: Page::Picture,
        label: "Temporal anti-aliasing",
        about: "The title's temporal anti-aliasing: 0 turns it off, above 0 on (1 is the title's default).",
        // graphics.taa: frame_settings_apply_sharpen_taa_fsr (> 0, == 1).
        target: field(0x4CC, Kind::I32),
        choices: &[c("0", 0.0), c("1", 1.0), c("2", 2.0)],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "motion_blur",
        page: Page::Picture,
        label: "Motion blur",
        about: "The title's motion blur.",
        // advancedGraphics.motionBlur: frame_settings_apply_motion_blur.
        target: field(0x56C, Kind::Bool),
        choices: SWITCH,
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "motion_blur_limit",
        page: Page::Picture,
        label: "Motion blur limit",
        about: "Longest blur, the limit of the motion blur's length (the title's default is 16).",
        // advancedGraphics.motionBlurLimit: read every frame by
        // frame_settings_apply_motion_blur.
        target: field(0x570, Kind::F32),
        choices: &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "motion_blur_scale",
        page: Page::Picture,
        label: "Motion blur scale",
        about: "Strength of the motion blur, a factor on its length (the title's default is 1).",
        target: field(0x574, Kind::F32),
        choices: &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0)],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "gamma",
        page: Page::Picture,
        label: "Gamma",
        about: "The picture's gamma, 2.4 at the title's default of 15 (gamma x 0.0533 + 1.6).",
        // graphics.gamma: frame_render_settings_init_q at the renderer's
        // start, and frame_settings_listener_gamma_q, a listener of the
        // settings manager's, at every apply that changes it.
        target: field(0x490, Kind::U32),
        choices: &[
            c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("5", 5.0), c("6", 6.0), c("7", 7.0),
            c("8", 8.0), c("9", 9.0), c("10", 10.0), c("11", 11.0), c("12", 12.0), c("13", 13.0), c("14", 14.0),
            c("15", 15.0), c("16", 16.0), c("17", 17.0), c("18", 18.0), c("19", 19.0), c("20", 20.0), c("21", 21.0),
            c("22", 22.0), c("23", 23.0), c("24", 24.0), c("25", 25.0), c("26", 26.0), c("27", 27.0), c("28", 28.0),
            c("29", 29.0), c("30", 30.0),
        ],
        when: When::Now,
        env: None,
    },
    Setting {
        key: "sync_interval",
        page: Page::Picture,
        label: "Sync interval",
        about: "Display refreshes a frame; it sets the frame rate only while the frame-rate cap is 0.",
        // video.vSync: frame_settings_target_fps.
        target: field(0x664, Kind::U32),
        choices: &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)],
        when: When::Reset,
        env: None,
    },
    Setting {
        key: "hud_placement",
        page: Page::Picture,
        label: "HUD placement",
        about: "Where the HUD, the menus and the HUD of the mini-games are on a picture wider than 16:9: in the 16:9 middle or at the screen's edges. Backgrounds, the map and fades fill the screen either way.",
        target: Target::HudPlacement,
        choices: &[c("centered", 0.0), c("screen edges", 1.0)],
        when: When::Start("the interface is laid out for one place, before the game begins"),
        env: Some("LARP_HUD_PLACEMENT"),
    },
    Setting {
        key: "panel_scale",
        page: Page::Picture,
        label: "Performance overlay size",
        about: "Resize the F9 performance overlay and its text. Large sizes shrink to fit the screen.",
        target: Target::PanelScale,
        choices: PANEL_SCALES,
        when: When::Now,
        env: Some("LARP_PANEL_SCALE"),
    },
    Setting {
        key: "panel_side",
        page: Page::Picture,
        label: "F9 panel side",
        about: "Put the F9 performance overlay in the top right (the default) or the top left corner of the screen.",
        target: Target::PanelSide,
        choices: PANEL_SIDES,
        when: When::Now,
        env: Some("LARP_HUD_SIDE"),
    },
    Setting {
        key: "exit_game_menu",
        page: Page::Picture,
        label: "Exit Game in pause menu",
        about: "Shows the pause menu's Exit Game item; choosing it ends the title. Built in; no mod DLL needed.",
        target: Target::ExitGameMenu,
        choices: SWITCH,
        when: When::Now,
        env: Some("LARP_EXIT_GAME"),
    },
    Setting {
        key: "rain_fix",
        page: Page::Picture,
        label: "Rain fix",
        about: "Rain falls whenever the weather is a rainy one, with a sky that fits. Missions and cutscenes keep their own rain.",
        target: Target::RainFix,
        choices: SWITCH,
        when: When::Now,
        env: None,
    },
    Setting {
        key: "vibration_strength",
        page: Page::Controls,
        label: "Vibration strength",
        about: "Grip vibration (0% off, 100% game default, up to 200% boosts weak rumble; DualSense haptics cap at 100%).",
        target: Target::VibrationStrength,
        choices: STRENGTH_0_200,
        when: When::Now,
        env: Some("LARP_VIBRATION_STRENGTH"),
    },
    Setting {
        key: "trigger_vibration_strength",
        page: Page::Controls,
        label: "Trigger vibration strength",
        about: "How strongly Xbox impulse triggers and trigger motors vibrate. 0% turns it off; DualSense resistance has its own row.",
        target: Target::TriggerVibrationStrength,
        choices: STRENGTH_0_100,
        when: When::Now,
        env: Some("LARP_TRIGGER_VIBRATION_STRENGTH"),
    },
    Setting {
        key: "lt_strength",
        page: Page::Controls,
        label: "Left trigger key strength",
        about: "How hard keyboard and mouse buttons press the left trigger (aim, brake). Controllers are unchanged.",
        target: Target::LtStrength,
        choices: STRENGTH_5_100,
        when: When::Now,
        env: Some("LARP_LT_STRENGTH"),
    },
    Setting {
        key: "rt_strength",
        page: Page::Controls,
        label: "Right trigger key strength",
        about: "How hard keyboard and mouse buttons press the right trigger (shoot, gas). Controllers are unchanged.",
        target: Target::RtStrength,
        choices: STRENGTH_5_100,
        when: When::Now,
        env: Some("LARP_RT_STRENGTH"),
    },
    untested("desired_fps", "Desired frame rate", "A frame rate the title keeps beside the cap; no reader of it was found.", 0x49c, Kind::U32, &[c("30", 30.0), c("40", 40.0), c("60", 60.0)], When::Now),
    untested("directional_shadow_quality", "Sun shadow quality", "Quality of the sun's shadows.", 0x4a0, Kind::I32, QUALITY, When::Reset),
    untested("global_illumination_quality", "Global illumination quality", "Quality of the global illumination.", 0x4a8, Kind::I32, QUALITY, When::Reset),
    untested("graphics_quality_preset", "Graphics quality preset", "The title's graphics preset number; no reader of it was found.", 0x4ac, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("lighting_quality", "Lighting quality", "Quality of the lighting.", 0x4b4, Kind::I32, QUALITY, When::Now),
    untested("local_shadow_quality", "Local shadow quality", "Quality of the shadows of local lights.", 0x4b8, Kind::I32, QUALITY, When::Reset),
    untested("mirror_quality", "Mirror quality", "Quality of mirror reflections.", 0x4bc, Kind::I32, QUALITY, When::Reset),
    untested("particle_quality", "Particle quality", "Quality of particles.", 0x4c0, Kind::I32, QUALITY, When::Now),
    untested("reflection_quality", "Reflection quality", "Quality of reflections.", 0x4c4, Kind::I32, QUALITY, When::Start("a crash was reported after changing reflections during play")),
    untested("subsurface_scatter_quality", "Subsurface scattering", "Quality of subsurface scattering (skin and the like).", 0x4c8, Kind::I32, QUALITY, When::Reset),
    untested("tessellation", "Tessellation", "Tessellation level.", 0x4d0, Kind::I32, QUALITY, When::Now),
    untested("texture_quality", "Texture quality", "Texture quality; no reader of it was found.", 0x4d4, Kind::I32, QUALITY, When::Now),
    untested("volumetrics_quality", "Volumetrics quality", "Quality of volumetric effects (fog, light shafts).", 0x4d8, Kind::I32, QUALITY, When::Now),
    untested("water_quality", "Water quality", "Quality of water.", 0x4dc, Kind::I32, QUALITY, When::Now),
    untested("async_compute_enabled", "Asynchronous compute", "Lets the title run work on its asynchronous compute queue.", 0x4f0, Kind::Bool, SWITCH, When::Now),
    untested("alpha_transmission", "Light through thin surfaces", "Quality of light through thin surfaces (leaves, cloth).", 0x4f4, Kind::I32, QUALITY, When::Now),
    untested("bvh_quality", "Ray-tracing structure quality", "Quality of the ray-tracing structures.", 0x4f8, Kind::I32, QUALITY, When::Now),
    untested("damage_models_enabled", "Damage models", "Damage models of vehicles and objects.", 0x4fc, Kind::Bool, SWITCH, When::Now),
    untested("decal_quality", "Decal quality", "Quality of decals.", 0x500, Kind::I32, QUALITY, When::Now),
    untested("decoration_resolution_shift", "Decoration texture shift", "Resolution of decoration textures, as a power-of-two shift down.", 0x504, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Reset),
    untested("deepsurface_quality", "Deep surface quality", "Quality of deep surfaces (snow, mud, sand that deforms).", 0x508, Kind::I32, QUALITY, When::Reset),
    untested("directional_screen_space_shadow_quality", "Sun screen-space shadows", "Quality of the sun's screen-space shadows.", 0x50c, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("fur_display_quality", "Fur display quality", "Quality of fur.", 0x514, Kind::I32, QUALITY, When::Now),
    untested("grass_lod", "Grass detail distance", "Distance scale of grass detail.", 0x518, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("hair_gpu_memory_budget", "Hair memory budget", "Memory budget of hair on the card.", 0x51c, Kind::I32, QUALITY, When::Now),
    untested("hair_simulation_quality", "Hair simulation quality", "Quality of the hair simulation.", 0x520, Kind::I32, QUALITY, When::Now),
    untested("lod_scale", "Object detail distance", "Distance scale of object detail.", 0x524, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_global", "Texture distance, all", "Texture detail distance scale, all textures.", 0x528, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_mat_high", "Texture distance, high mat.", "Texture detail distance scale, high-detail materials.", 0x52c, Kind::F32, &[c("0.0625", 0.0625), c("0.125", 0.125), c("0.1875", 0.1875), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("1", 1.0)], When::Now),
    untested("tex_lod_scale_mat_med", "Texture distance, medium mat.", "Texture detail distance scale, medium-detail materials.", 0x530, Kind::F32, &[c("0.125", 0.125), c("0.25", 0.25), c("0.375", 0.375), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("2", 2.0)], When::Now),
    untested("tex_lod_scale_mat_low", "Texture distance, low mat.", "Texture detail distance scale, low-detail materials.", 0x534, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_buildings", "Texture distance, buildings", "Texture detail distance scale, buildings.", 0x538, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_objects", "Texture distance, objects", "Texture detail distance scale, objects.", 0x53c, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_hd", "Texture distance, HD models", "Texture detail distance scale, high-detail models.", 0x540, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_orphan_hd", "Texture distance, lone HD", "Texture detail distance scale, high-detail models without a parent.", 0x544, Kind::F32, &[c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("tex_lod_scale_lod", "Texture distance, distant", "Texture detail distance scale, distant models.", 0x548, Kind::F32, &[c("0.5", 0.5), c("1", 1.0), c("1.5", 1.5), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("8", 8.0)], When::Now),
    untested("tex_lod_scale_slod1", "Texture distance, far 1", "Texture detail distance scale, far models, level 1.", 0x54c, Kind::F32, &[c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("16", 16.0)], When::Now),
    untested("tex_lod_scale_slod2", "Texture distance, far 2", "Texture detail distance scale, far models, level 2.", 0x550, Kind::F32, &[c("2", 2.0), c("4", 4.0), c("6", 6.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("32", 32.0)], When::Now),
    untested("tex_lod_scale_slod3", "Texture distance, far 3", "Texture detail distance scale, far models, level 3.", 0x554, Kind::F32, &[c("4", 4.0), c("8", 8.0), c("12", 12.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("64", 64.0)], When::Now),
    untested("tex_lod_scale_slod4", "Texture distance, far 4", "Texture detail distance scale, far models, level 4.", 0x558, Kind::F32, &[c("8", 8.0), c("16", 16.0), c("24", 24.0), c("32", 32.0), c("48", 48.0), c("64", 64.0), c("128", 128.0)], When::Now),
    untested("small_cull_threshold", "Small object cull size", "Size under which small objects are not drawn.", 0x55c, Kind::F32, &[c("0", 0.0), c("0.5", 0.5), c("1", 1.0), c("2", 2.0), c("4", 4.0)], When::Now),
    untested("max_tex_upgrades_per_frame", "Texture upgrades a frame", "Texture detail upgrades the streamer makes a frame at most.", 0x560, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("5", 5.0), c("10", 10.0), c("20", 20.0), c("40", 40.0)], When::Now),
    untested("texture_streaming_quality", "Texture streaming quality", "Quality of texture streaming.", 0x564, Kind::I32, QUALITY, When::Now),
    untested("lens_flares_screen_res_div_exponent", "Lens flare resolution shift", "Resolution of lens flares, as a power-of-two division of the screen.", 0x568, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0)], When::Now),
    untested("ped_max_texture_quality", "People texture limit", "Highest texture quality of people.", 0x57c, Kind::I32, QUALITY, When::Now),
    untested("ped_prop_max_texture_quality", "People props texture limit", "Highest texture quality of people's props.", 0x580, Kind::I32, QUALITY, When::Now),
    untested("pom_quality", "Parallax occlusion quality", "Quality of parallax occlusion mapping.", 0x584, Kind::I32, QUALITY, When::Now),
    untested("rt_directional_shadows", "Ray-traced sun shadows", "Ray-traced shadows of the sun.", 0x588, Kind::I32, QUALITY, When::Now),
    untested("rt_local_shadows", "Ray-traced local shadows", "Ray-traced shadows of local lights.", 0x58c, Kind::I32, QUALITY, When::Now),
    untested("rt_lod_light_shadows", "Ray-traced distant lights", "Ray-traced shadows of distant lights.", 0x590, Kind::Bool, SWITCH, When::Now),
    untested("rt_dynamic_shadows", "Ray-traced moving shadows", "Ray-traced shadows of moving objects.", 0x591, Kind::Bool, SWITCH, When::Now),
    untested("shadow_alpha_shadow_quality", "See-through shadow quality", "Quality of shadows of see-through surfaces.", 0x59c, Kind::I32, QUALITY, When::Now),
    untested("shadow_alpha_tinted_shadows", "Tinted see-through shadows", "Tinted shadows of see-through surfaces.", 0x5a0, Kind::Bool, SWITCH, When::Now),
    untested("shadow_grass_shadows", "Grass shadows", "Quality of grass shadows.", 0x5a4, Kind::I32, QUALITY, When::Now),
    untested("shadow_long_shadows", "Long shadows", "Long shadows.", 0x5a8, Kind::Bool, SWITCH, When::Now),
    untested("shadow_particle_shadows", "Particle shadows", "Shadows of particles.", 0x5a9, Kind::Bool, SWITCH, When::Now),
    untested("shadow_soft_shadows", "Soft shadows", "Soft shadows.", 0x5ac, Kind::I32, QUALITY, When::Reset),
    untested("sharpen_intensity", "Sharpening strength (adv.)", "A second sharpening strength, of the advanced part; no reader of it was found.", 0x5b4, Kind::F32, &[c("0", 0.0), c("0.25", 0.25), c("0.5", 0.5), c("0.75", 0.75), c("1", 1.0), c("1.25", 1.25), c("1.5", 1.5), c("2", 2.0)], When::Now),
    untested("ssro_sample_count", "Screen-space samples", "Samples of the screen-space reflection and occlusion.", 0x5b8, Kind::I32, &[c("1", 1.0), c("2", 2.0), c("4", 4.0), c("8", 8.0)], When::Now),
    untested("transfer_queues_enabled", "Transfer queues", "Lets the title use its transfer queues.", 0x5c4, Kind::Bool, SWITCH, When::Now),
    untested("tree_quality", "Tree quality", "Quality of trees.", 0x5c8, Kind::I32, QUALITY, When::Now),
    untested("tree_tessellation_enabled", "Tree tessellation", "Tessellation of trees.", 0x5cc, Kind::Bool, SWITCH, When::Now),
    untested("imposter_quality", "Imposter quality", "Quality of imposters (flat stand-ins for distant objects).", 0x5d0, Kind::I32, QUALITY, When::Now),
    untested("vehicle_lod_bias", "Vehicle detail bias", "Detail bias of vehicles.", 0x5d4, Kind::F32, &[c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
    untested("vehicle_max_texture_quality", "Vehicle texture limit", "Highest texture quality of vehicles.", 0x5d8, Kind::I32, QUALITY, When::Now),
    untested("vehicle_hd_count", "High-detail vehicles", "Vehicles in high detail at once.", 0x5dc, Kind::I32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0), c("4", 4.0), c("6", 6.0), c("8", 8.0)], When::Now),
    untested("volumetrics_lighting_quality", "Volumetric lighting quality", "Quality of the lighting of volumetric effects.", 0x5e0, Kind::I32, QUALITY, When::Reset),
    untested("volumetrics_raymarch_resolution_unclamped", "Volumetric full resolution", "Ray marching of volumetric effects at an unclamped resolution.", 0x5e8, Kind::Bool, SWITCH, When::Reset),
    untested("water_lighting_quality", "Water lighting quality", "Quality of the lighting of water.", 0x5ec, Kind::I32, QUALITY, When::Reset),
    untested("water_reflection_res_x", "Water reflection width", "Width of the water reflection.", 0x5f0, Kind::I32, &[c("256", 256.0), c("512", 512.0), c("1024", 1024.0), c("2048", 2048.0)], When::Now),
    untested("water_reflection_res_y", "Water reflection height", "Height of the water reflection.", 0x5f4, Kind::I32, &[c("128", 128.0), c("256", 256.0), c("512", 512.0), c("1024", 1024.0)], When::Now),
    untested("water_reflection_ssr", "Water screen-space reflection", "Screen-space reflections on water.", 0x5f8, Kind::Bool, SWITCH, When::Now),
    untested("water_simulation_quality", "Water simulation quality", "Quality of the water simulation.", 0x604, Kind::I32, QUALITY, When::Reset),
    untested("water_surface_wave_sim_quality", "Water wave simulation", "Quality of the water surface wave simulation.", 0x608, Kind::I32, QUALITY, When::Now),
    untested("water_tessellation_quality", "Water tessellation", "Tessellation of water.", 0x60c, Kind::I32, QUALITY, When::Now),
    untested("weapon_max_texture_quality", "Weapon texture limit", "Highest texture quality of weapons.", 0x610, Kind::I32, QUALITY, When::Now),
    untested("world_height_shadow_quality", "Height-map shadow quality", "Quality of the world height-map shadows.", 0x614, Kind::F32, &[c("0", 0.0), c("1", 1.0), c("2", 2.0), c("3", 3.0)], When::Now),
    untested("map_msaa", "Map multisampling", "Multisampling of the map.", 0x618, Kind::Bool, SWITCH, When::Now),
    untested("vrs_enabled", "Variable-rate shading", "Variable-rate shading.", 0x619, Kind::Bool, SWITCH, When::Now),
    untested("timecycle_quality", "Time-of-day quality", "Quality of the time-of-day effects.", 0x61c, Kind::I32, QUALITY, When::Now),
    untested("manual_mip_bias", "Texture level bias", "Texture level bias added by hand (below 0 sharper, above 0 blurrier).", 0x620, Kind::F32, &[c("-2", -2.0), c("-1", -1.0), c("-0.5", -0.5), c("0", 0.0), c("0.5", 0.5), c("1", 1.0)], When::Now),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str, width: usize) -> usize {
        let mut lines = 1;
        let mut col = 0;
        for word in text.split_whitespace() {
            let w = word.chars().count();
            if col > 0 && col + 1 + w <= width {
                col += 1 + w;
            } else {
                if col > 0 {
                    lines += 1;
                }
                col = w;
            }
        }
        lines
    }

    #[test]
    fn resolution_offers_listed_and_patched_sizes_in_descending_order() {
        let def = SETTINGS.iter().find(|s| s.key == "resolution").unwrap();
        let sizes: Vec<(u32, u32)> = def.choices.iter().map(|c| size_of(c.value)).collect();
        assert_eq!(sizes.len(), 26);
        assert!(sizes.windows(2).all(|pair| pair[0] > pair[1]));
        for (w, h) in TITLE_SIZES {
            assert!(sizes.contains(&(w, h)), "{w}x{h}");
            assert!(title_lists(w, h));
        }
        let aspect_name = |w: u32, h: u32| {
            [("16:9", 16u64, 9u64), ("16:10", 16, 10), ("21:9", 21, 9), ("32:10", 32, 10), ("32:9", 32, 9), ("3:2", 3, 2), ("4:3", 4, 3)]
                .into_iter()
                .find_map(|(name, x, y)| {
                    let (a, b) = (u64::from(w) * y, u64::from(h) * x);
                    (a.max(b) * 100 <= a.min(b) * 103).then_some(name)
                })
        };
        for c in def.choices {
            let (w, h) = size_of(c.value);
            assert_eq!(c.text, format!("{w}x{h}"));
            assert_eq!(output_choice(&c.text.to_uppercase()), Some((w, h)));
            // Only offer unlisted sizes covered by the hosted patches.
            if !title_lists(w, h) {
                assert!(aspect_name(w, h).is_some(), "{w}x{h}");
                assert!((640..=7680).contains(&w) && (360..=4320).contains(&h));
            }
        }
        assert_eq!(aspect_name(3840, 1200), Some("32:10"));
        assert_eq!(ui_plane(2560, 1600), (3840, 2400));
        assert_eq!(ui_plane(1920, 1200), (3840, 2400));
        assert_eq!(ui_plane(3840, 2400), (3878, 2424));
        assert_eq!(ui_plane(5120, 2160), (5171, 2182));
        assert_eq!(ui_plane(1920, 1080), (3840, 2160));
        assert_eq!(output_choice(" 2560x1600 "), Some((2560, 1600)));
        assert_eq!(output_choice("3840x1200"), Some((3840, 1200)));
        assert_eq!(output_choice("640x360"), Some((640, 360)));
        assert_eq!(output_choice("2880x1620"), Some((2880, 1620)));
        assert_eq!(output_choice("7680x4320"), Some((7680, 4320)));
        assert!(!title_lists(2560, 1600));
        assert_eq!(output_choice("3441x1440"), None);
        assert_eq!(output_choice("638x360"), None);
        assert_eq!(output_choice("7682x4320"), None);
        assert_eq!(output_choice("2560x1441"), None);
        assert_eq!(output_choice("0x0"), None);
    }

    #[test]
    fn hud_placement_offers_centered_and_screen_edges() {
        let def = SETTINGS.iter().find(|s| s.key == "hud_placement").unwrap();
        assert_eq!(def.page, Page::Picture);
        assert_eq!(def.target, Target::HudPlacement);
        assert_eq!(def.target.layer_default(), Some("centered"));
        assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only());
        assert_eq!(def.env, Some("LARP_HUD_PLACEMENT"));
        let choices: Vec<_> = def.choices.iter().map(|c| (c.text, c.value)).collect();
        assert_eq!(choices, [("centered", 0.0), ("screen edges", 1.0)]);
    }

    #[test]
    fn ultrawide_preset_requests_the_any_resolution_patches_at_launch() {
        let def = SETTINGS.iter().find(|s| s.key == "resolution").unwrap();
        assert!(def.at_launch());
        assert_eq!(def.env, Some("LARP_RESOLUTION"));
        let (w, h) = output_choice(" 3440X1440 ").unwrap();
        assert_eq!((w, h), (3440, 1440));
        assert!(!title_lists(w, h));
        assert_eq!(ui_plane(w, h), (5160, 2160));
    }

    #[test]
    fn native_mode_help_fits_the_menu() {
        let mode = SETTINGS.iter().find(|s| s.key == "upscaler_mode").unwrap();
        assert!(lines(mode.about, 74) <= 2);
        assert!(mode.about.contains("1920x1080") && output_choice("1920x1080").is_some());
        assert!(mode.choices.iter().any(|c| c.text == "native" && c.value == 1.0));
        assert!(mode.choices.iter().any(|c| c.text == "quality" && c.value == 2.0 / 3.0));
    }

    #[test]
    fn the_upscaler_is_dlss_or_the_titles_own() {
        let def = SETTINGS.iter().find(|s| s.target == Target::Upscaler).unwrap();
        let choices: Vec<_> = def.choices.iter().map(|c| (c.text, c.value)).collect();
        assert_eq!(choices, [("off", 0.0), ("dlss", 1.0)]);
        assert_eq!(def.target.layer_default(), Some("dlss"));
        assert!(lines(def.about, 74) <= 2);
    }

    #[test]
    fn panel_scale_is_a_live_picture_setting() {
        let def = SETTINGS.iter().find(|s| s.key == "panel_scale").unwrap();
        assert_eq!(def.page, Page::Picture);
        assert_eq!(def.target, Target::PanelScale);
        assert_eq!(def.target.layer_default(), Some("100%"));
        assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only());
        assert_eq!(def.when, When::Now);
        assert_eq!(def.env, Some("LARP_PANEL_SCALE"));
        assert!(def.label.len() < 32 && lines(def.about, 74) <= 2);
        assert_eq!(def.choices.len(), 7);
        for (choice, percent) in def.choices.iter().zip([50, 75, 100, 125, 150, 200, 250]) {
            assert_eq!(choice.text, format!("{percent}%"));
            assert_eq!(choice.value, f64::from(percent) / 100.0);
        }
    }

    /// RenoDX.4 PhotopicDRT live controls (20 `Target::Reno4` + `hdr_ui_nits`),
    /// independent NEAT overlay brightness (`hdr_paper_white`), and opt-in Windows Dolby Vision.
    #[test]
    fn the_hdr_tonemap_keys_take_their_words_on_the_picture_page() {
        let want: [(&str, usize); 20] = [
            ("hdr_tonemap", 0),
            ("hdr_peak_nits", 1),
            ("hdr_game_nits", 2),
            ("hdr_gamut_target", 12),
            ("hdr_exposure", 4),
            ("hdr_highlights", 5),
            ("hdr_shadows", 6),
            ("hdr_contrast", 7),
            ("hdr_saturation", 8),
            ("hdr_blowout", 9),
            ("hdr_black_floor", 10),
            ("hdr_grade_strength", 11),
            ("hdr_scotopic_shift", 27),
            ("hdr_local_exposure_shadow", 31),
            ("hdr_local_exposure_highlight", 32),
            ("hdr_local_exposure_detail", 33),
            ("hdr_bloom", 28),
            ("hdr_lens_flares", 29),
            ("hdr_dynamic_gradient", 30),
            ("hdr_vignette", 14),
        ];
        // 20 Reno4 controls + hdr_ui_nits + hdr_paper_white = 22 `hdr_*` keys.
        assert_eq!(SETTINGS.iter().filter(|s| s.key.starts_with("hdr_")).count(), want.len() + 2);
        for (key, field) in want {
            let def = SETTINGS.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("no {key}"));
            assert_eq!(def.page, Page::Picture, "{key}");
            assert_eq!(def.target, Target::Reno4(field), "{key}");
            assert_eq!(def.when, When::Now, "{key}");
            assert!(!def.target.in_block() && def.env.is_some(), "{key}");
        }
        let ui = SETTINGS.iter().find(|s| s.key == "hdr_ui_nits").unwrap();
        assert_eq!((ui.page, ui.target, ui.when), (Page::Picture, Target::HdrUiNits, When::Now));
        assert_eq!(ui.target.layer_default(), Some("203"));
        let paper = SETTINGS.iter().find(|s| s.key == "hdr_paper_white").unwrap();
        assert_eq!((paper.page, paper.target, paper.when), (Page::Picture, Target::HdrPaperWhite, When::Now));
        assert_eq!(paper.target.layer_default(), Some("150"));
        let dv = SETTINGS.iter().find(|s| s.key == "dolby_vision").unwrap();
        assert_eq!((dv.page, dv.target, dv.when), (Page::Picture, Target::DolbyVision, When::Now));
        assert_eq!(dv.target.layer_default(), Some("off"));
        assert_eq!(dv.env, Some("LARP_DOLBY_VISION"));
        let mapper = SETTINGS.iter().find(|s| s.key == "hdr_tonemap").unwrap();
        let mappers: Vec<_> = mapper.choices.iter().map(|c| (c.text, c.value)).collect();
        assert_eq!(mappers, [("vanilla", 0.0), ("vanilla_plus", 1.0), ("photopic_drt", 2.0), ("psychov", 3.0), ("sdr", 4.0)]);
        assert_eq!(Target::Reno4(0).layer_default(), Some("photopic_drt"));
        assert_eq!(Target::Reno4(1).layer_default(), Some("auto"));
        assert_eq!(Target::Reno4(2).layer_default(), Some("203"));
        assert_eq!(Target::Reno4(12).layer_default(), Some("auto"));
        let peak = SETTINGS.iter().find(|s| s.key == "hdr_peak_nits").unwrap();
        assert_eq!(peak.choices.first().map(|c| (c.text, c.value)), Some(("48", 48.0)));
        assert_eq!(peak.choices.last().map(|c| (c.text, c.value)), Some(("10000", 10000.0)));
        assert_eq!(reno4_env(0, "photopic_drt"), Some(2.0));
        assert_eq!(reno4_env(12, "bt2020"), Some(2.0));
        assert_eq!(reno4_env(5, "1.5"), Some(1.5));
    }

    #[test]
    fn panel_side_is_a_live_picture_setting_beside_the_size() {
        let at = |key| SETTINGS.iter().position(|s| s.key == key).unwrap();
        assert_eq!(at("panel_side"), at("panel_scale") + 1);
        let def = &SETTINGS[at("panel_side")];
        assert_eq!(def.page, Page::Picture);
        assert_eq!(def.target, Target::PanelSide);
        assert_eq!(def.target.layer_default(), Some("right"));
        assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only());
        assert_eq!(def.when, When::Now);
        assert_eq!(def.env, Some("LARP_HUD_SIDE"));
        assert!(def.label.len() < 32 && lines(def.about, 74) <= 2);
        let choices: Vec<_> = def.choices.iter().map(|c| (c.text, c.value)).collect();
        assert_eq!(choices, [("left", 0.0), ("right", 1.0)]);
    }

    #[test]
    fn beer_rr_keys_match_the_lmb_names_on_the_picture_page() {
        for (key, target, label, env) in [
            ("beer_rr", Target::BeerRr, "Beer RR (Crisp Reflections)", "LARP_BEER_RR"),
            ("rr_raw", Target::RrRaw, "Raw reflections", "LARP_RR_RAW"),
            ("rr_rt_blend", Target::RrRtBlend, "RR ray tracing blend", "LARP_RR_RT_BLEND"),
            ("rt_ultra", Target::RtUltra, "Ray tracing quality", "LARP_RT_ULTRA"),
        ] {
            let def = SETTINGS.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("{key}"));
            assert_eq!(def.page, Page::Picture, "{key}");
            assert_eq!(def.target, target, "{key}");
            assert_eq!(def.label, label, "{key}");
            assert_eq!(def.env, Some(env), "{key}");
            assert_eq!(def.choices, SWITCH, "{key}");
            assert_eq!(def.target.layer_default(), Some(if key == "rr_raw" { "on" } else { "off" }), "{key}");
            assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only(), "{key}");
            assert_eq!(def.when, When::Now, "{key}");
            assert!(lines(def.about, 74) <= 3, "{key}: {}", def.about);
        }
        // (Beside Ray Reconstruction, which Beer RR composes.)
        let at = |key: &str| SETTINGS.iter().position(|s| s.key == key).unwrap();
        assert_eq!(at("beer_rr"), at("ray_reconstruction") + 1);
        assert_eq!(at("rr_raw"), at("beer_rr") + 1);
        assert_eq!(at("rr_rt_blend"), at("rr_raw") + 1);
        assert_eq!(at("rt_ultra"), at("rr_rt_blend") + 1);
        // (The Reflection rays choice sits with them, after Ray tracing quality.)
        assert_eq!(at("reflection_rays"), at("rt_ultra") + 1);
        let def = SETTINGS.iter().find(|s| s.key == "reflection_rays").unwrap();
        assert_eq!(def.page, Page::Picture);
        assert_eq!(def.target, Target::ReflectionRays);
        assert_eq!(def.label, "Reflection rays");
        assert_eq!(def.env, None);
        let choices: Vec<_> = def.choices.iter().map(|c| (c.text, c.value)).collect();
        assert_eq!(choices, [("game", 0.0), ("full", 1.0)]);
        assert_eq!(def.target.layer_default(), Some("full"));
        assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only());
        assert_eq!(def.when, When::Now);
        assert!(lines(def.about, 74) <= 3, "{}", def.about);
    }

    #[test]
    fn path_tracing_is_a_live_picture_choice_in_front_of_ray_reconstruction() {
        let at = |key: &str| SETTINGS.iter().position(|s| s.key == key).unwrap();
        assert_eq!(at("path_tracing") + 1, at("ray_reconstruction"));
        let def = &SETTINGS[at("path_tracing")];
        assert_eq!((def.page, def.target, def.when), (Page::Picture, Target::PathTracing, When::Now));
        assert_eq!(def.target.layer_default(), Some("normal with DLSS"));
        assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only());
        let choices: Vec<_> = def.choices.iter().map(|c| (c.text, c.value)).collect();
        assert_eq!(choices, [("off", 0.0), ("light", 1.0), ("normal", 2.0), ("high", 3.0), ("max", 4.0)]);
        assert!(lines(def.about, 74) <= 3, "{}", def.about);
    }

    #[test]
    fn graphics_preset_is_a_picture_choice_after_the_rr_keys() {
        let at = |key: &str| SETTINGS.iter().position(|s| s.key == key).unwrap();
        // (After Reflection rays, so the Beer RR keys stay next to Ray Reconstruction.)
        assert_eq!(at("graphics_preset"), at("reflection_rays") + 1);
        let def = SETTINGS.iter().find(|s| s.key == "graphics_preset").unwrap();
        assert_eq!(def.page, Page::Picture);
        assert_eq!(def.target, Target::GraphicsPreset);
        assert_eq!(def.label, "Graphics preset");
        assert_eq!(def.env, None);
        let choices: Vec<_> = def.choices.iter().map(|c| (c.text, c.value)).collect();
        assert_eq!(choices, [("off", 0.0), ("ps5-pro", 1.0), ("series-x", 2.0)]);
        assert_eq!(def.target.layer_default(), Some("off"));
        assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only());
        assert_eq!(def.when, When::Now);
        assert!(def.label.len() < 32 && lines(def.about, 74) <= 2, "{}", def.about);
    }

    #[test]
    fn every_key_is_in_the_table_once() {
        for (n, s) in SETTINGS.iter().enumerate() {
            assert!(SETTINGS[n + 1..].iter().all(|o| o.key != s.key), "{}", s.key);
            if let Some(env) = s.env {
                assert!(SETTINGS[n + 1..].iter().all(|o| o.env != Some(env)), "{env}");
            }
        }
    }

    #[test]
    fn the_screen_effects_keep_the_titles_look_unless_asked() {
        let keys = ["depth_of_field", "vignette", "aim_vignette", "dark_edges", "heat_haze"];
        for key in keys {
            let s = SETTINGS.iter().find(|s| s.key == key).expect(key);
            assert!(matches!(s.target, Target::ScreenEffect(_)), "{key}");
            assert_eq!(s.page, Page::Picture, "{key}");
            assert_eq!(s.choices, if key == "depth_of_field" { DEPTH_OF_FIELD } else { SWITCH }, "{key}");
            assert_eq!(s.target.layer_default(), Some("on"), "{key}");
            assert!(!s.target.in_block(), "{key}");
            assert!(!s.at_launch(), "{key}");
            // (The one of them that is a jump in the engine's code is changed before that runs.)
            assert_eq!(matches!(s.when, When::Start(_)), key == "aim_vignette", "{key}");
            assert_eq!(s.env, Some(format!("LARP_{}", key.to_ascii_uppercase()).as_str()), "{key}");
            assert!(lines(s.about, 74) <= 2, "{key}: {}", s.about);
        }
    }

    #[test]
    fn exit_game_is_on_unless_asked_off() {
        for (key, target, env, at_start) in [
            ("exit_game_menu", Target::ExitGameMenu, "LARP_EXIT_GAME", false),
        ] {
            let def = SETTINGS.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("{key}"));
            assert_eq!(def.page, Page::Picture, "{key}");
            assert_eq!(def.target, target, "{key}");
            assert_eq!(def.choices, SWITCH, "{key}");
            assert_eq!(def.target.layer_default(), Some("on"), "{key}");
            assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only(), "{key}");
            // (Its hook asks this switch as it runs.)
            assert_eq!(matches!(def.when, When::Start(_)), at_start, "{key}");
            assert_eq!(def.env, Some(env), "{key}");
            assert!(lines(def.about, 74) <= 2, "{key}: {}", def.about);
        }
    }

    #[test]
    fn vibration_and_trigger_strength_settings_are_live_controls() {
        for (key, target, env, min_text, max_text) in [
            ("vibration_strength", Target::VibrationStrength, "LARP_VIBRATION_STRENGTH", "0%", "200%"),
            ("trigger_vibration_strength", Target::TriggerVibrationStrength, "LARP_TRIGGER_VIBRATION_STRENGTH", "0%", "100%"),
            ("lt_strength", Target::LtStrength, "LARP_LT_STRENGTH", "5%", "100%"),
            ("rt_strength", Target::RtStrength, "LARP_RT_STRENGTH", "5%", "100%"),
        ] {
            let def = SETTINGS.iter().find(|s| s.key == key).unwrap_or_else(|| panic!("{key}"));
            assert_eq!(def.page, Page::Controls, "{key}");
            assert_eq!(def.target, target, "{key}");
            assert_eq!(def.when, When::Now, "{key}");
            assert_eq!(def.env, Some(env), "{key}");
            assert_eq!(def.target.layer_default(), Some("100%"), "{key}");
            assert_eq!(def.choices.first().unwrap().text, min_text, "{key}");
            assert_eq!(def.choices.last().unwrap().text, max_text, "{key}");
            assert!(!def.target.in_block() && !def.at_launch() && !def.ini_only(), "{key}");
            assert!(lines(def.about, 74) <= 2, "{key}: {}", def.about);
        }
    }
}
