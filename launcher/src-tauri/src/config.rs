use std::{
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::settings::{self, DEFAULT};

pub const GAME_EXE: &str = "game_scarlett_master.exe";
/// The languages of the game, as Windows names them (from the package's own list of those it has texts in).
pub const GAME_LANGUAGES: &[&str] = &[
    "en-US", "fr-FR", "de-DE", "it-IT", "es-ES", "es-MX", "pt-BR", "pl-PL", "ru-RU", "ko-KR", "zh-TW", "zh-CN",
];
pub const THEME_TOKENS: &[&str] = &[
    "bg",
    "bg-elevated",
    "surface",
    "surface-hover",
    "border",
    "border-strong",
    "fg",
    "fg-muted",
    "fg-subtle",
    "accent",
    "accent-fg",
    "ok",
    "warn",
    "danger",
];

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Paths {
    pub game_dir: PathBuf,
    pub larp_exe: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub bindings: PathBuf,
    pub shader_replace: PathBuf,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
// Serde's remote derive combines the legacy numeric `mipBias` field and the
// named mip-bias modes into a single wire key (`mipBias`).
#[serde(remote = "Self", default, rename_all = "camelCase")]
pub struct LaunchOptions {
    pub resolution: String,
    /// Target monitor for `LARP_DISPLAY`: `"default"` (primary) or a 1-based monitor index (`"1"`..`"32"`).
    pub display: String,
    pub skip_intro: bool,
    pub close_on_launch: bool,
    pub stream_budget: Option<u64>,
    pub card_budget: Option<u64>,
    pub ultimate_edition: bool,
    pub vice_city_pack: bool,
    pub dlss_preset: String,
    pub dlss_int8: String,
    pub rt: String,
    pub gi_ultra_range: String,
    #[serde(skip)]
    pub mip_bias: Option<f32>,
    #[serde(
        rename = "mipBias",
        deserialize_with = "deserialize_mip_bias",
        getter = "LaunchOptions::mip_bias_value"
    )]
    pub mip_bias_mode: String,
    pub prepare_mode: String,
    pub texture_policy: String,
    pub quad_prewarm: String,
    pub subrender_workers: u8,
    pub lazy_pipelines: bool,
    pub perf_overlay: bool,
    pub ultrawide: bool,
    pub allow_tearing: bool,
    pub vsync: bool,
    pub async_compute: bool,
    pub weather_fix: bool,
    pub rain_fix: bool,
    pub district_logos: bool,
    pub ds_triggers: bool,
    /// `ps5` or `enhanced` (`LARP_DS_TRIGGER_STYLE`, default `enhanced`).
    pub ds_trigger_style: String,
    pub ds_trigger_strength: String,
    /// "Better car feeling": what the car does, in the DualSense's triggers (`LARP_DS_CAR_FEEL=1`). Opt-in.
    pub ds_car_feel: bool,
    pub ds_lightbar: String,
    pub ds_haptics: bool,
    /// How strong the haptics are: `light`, `normal` or `strong` ([`LaunchOptions::haptics_gain_db`]).
    pub ds_haptics_strength: String,
    /// `off`, `normal` or `strong` (`LARP_DS_ROAD_FEEL`, default `normal`).
    pub ds_road_feel: String,
    /// Hits taken and the car's door in the grips; off is `LARP_DS_KNOCKS=0`.
    pub ds_knocks: bool,
    /// At how many percent of its way a trigger of any pad counts as pulled whole (`LARP_TRIGGER_FULL_AT=left,right`).
    pub trigger_full_left: String,
    pub trigger_full_right: String,
    /// What the touchpad does besides its click: `off`, `map`, `swipes`, `on`, or `split`.
    pub ds_touchpad: String,
    /// Xbox impulse trigger motors (Windows.Gaming.Input + vehicle telemetry).
    pub xbox_impulse_triggers: bool,
    pub mouse_keyboard: bool,
    /// Samples for surfaces seen at a slant; 0 is the game's own.
    pub anisotropy: u8,
    /// Also on the surfaces that only mix two levels of detail.
    pub anisotropy_all: bool,
    /// How many times as far as in the game mirrors show real trees.
    pub mirror_trees: u8,
    /// Which shadows Ray Reconstruction gets unsmoothed: `all`, `sun` or `off`.
    pub raw_shadows: String,
    pub leaf_shadows: bool,
    /// Which lamps throw shadows that the game leaves out: `on` for all but those of vehicles, `cars` for these too, `off` for none.
    pub lamp_shadows: String,
    /// While Ray Reconstruction makes the picture: the light from all around keeps its history beside things.
    pub steady_light: bool,
    /// The same for strand hair: noise without a pattern in the place of the title's.
    pub hair_noise: bool,
    /// And for its guides: they say how much the haze lets through.
    pub haze_guides: bool,
    /// Then too: what smooth things mirror from near has its light from the picture, not from the title's quick means.
    pub near_mirrors: bool,
    /// Ray Reconstruction's model: `auto` for the newest the driver runs, or its letter.
    pub rr_model: String,
    /// How much of the picture the game draws with the upscaler off, from 0.2 to 1.
    pub render_scale: String,
    /// Turn Windows' HDR on for as long as the game runs.
    pub hdr_auto: bool,
    /// The figures' size at the start: `full` or `small`.
    pub perf_overlay_size: String,
    pub shader_toast: bool,
    /// `auto` for Windows' language, or one the game has ([`GAME_LANGUAGES`]).
    pub game_language: String,
    pub high_priority: bool,
    pub mods: bool,
    /// The game says when a trophy is got, and how loud: `off`, `low`, `normal` or `high`.
    pub trophy_notice: bool,
    pub trophy_sound: String,
    pub parachute_guard: bool,
    pub dstorage_cache_gb: Option<u64>,
    pub cache_max_gb: Option<u64>,
    pub disable_d3d_implicit_cache: bool,
    /// Finer strand hair when an upscaler is on (`LARP_PC_RENDER_HAIR=0` when off; default on).
    pub fine_hair: bool,
    /// Console-level detail: disables NEAT's extended LOD and draw-distance boosts.
    pub console_detail: bool,
    pub use_mfg_unlocker: bool,
    pub mfg_unlocker: PathBuf,
}

fn deserialize_mip_bias<'de, D: serde::Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Bias {
        Text(String),
        Number(f32),
    }
    Ok(match Option::<Bias>::deserialize(input)? {
        Some(Bias::Text(value)) => value.trim().to_owned(),
        Some(Bias::Number(value)) => value.to_string(),
        None => "stable".into(),
    })
}

impl<'de> Deserialize<'de> for LaunchOptions {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        let mut options = LaunchOptions::deserialize(input)?;
        if let Ok(offset) = options.mip_bias_mode.parse::<f32>() {
            options.mip_bias = Some(offset);
            options.mip_bias_mode = "stable".into();
        }
        Ok(options)
    }
}

impl Serialize for LaunchOptions {
    fn serialize<S: serde::Serializer>(&self, output: S) -> Result<S::Ok, S::Error> {
        LaunchOptions::serialize(self, output)
    }
}

impl LaunchOptions {
    pub fn mip_bias_value(&self) -> String {
        self.mip_bias
            .map_or_else(|| self.mip_bias_mode.clone(), |v| v.to_string())
    }

    /// The gain the program is told; none: its own, +8 dB. (+14 dB is the game's own for this controller on a PC. It clips the loudest effects.)
    pub fn haptics_gain_db(&self) -> Option<i8> {
        match self.ds_haptics_strength.as_str() {
            "light" => Some(2),
            "strong" => Some(14),
            _ => None,
        }
    }

    /// Choices that are no more, or that did nothing, as what they came to.
    fn migrate(&mut self) -> bool {
        let before = self.clone();
        self.subrender_workers = match self.subrender_workers {
            0 => 0,
            n => n.clamp(5, 8),
        };
        self.rt = "hardware".into();
        // (Both were the game's own level of detail under another name.)
        if matches!(self.mip_bias_mode.as_str(), "auto" | "off") {
            self.mip_bias_mode = "stable".into();
        }
        if self.resolution != DEFAULT && !settings::offers_size(&self.resolution) {
            self.resolution = settings::size_shown_for(&self.resolution);
        }
        *self != before
    }
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            resolution: DEFAULT.into(),
            display: DEFAULT.into(),
            skip_intro: true,
            close_on_launch: true,
            stream_budget: None,
            card_budget: None,
            // (What the player bought: theirs to tick.)
            ultimate_edition: false,
            vice_city_pack: false,
            dlss_preset: DEFAULT.into(),
            dlss_int8: "off".into(),
            rt: "hardware".into(),
            gi_ultra_range: "medium".into(),
            mip_bias: None,
            mip_bias_mode: "stable".into(),
            prepare_mode: "fast".into(),
            texture_policy: "off".into(),
            quad_prewarm: "masked".into(),
            subrender_workers: 0,
            lazy_pipelines: false,
            perf_overlay: false,
            ultrawide: false,
            allow_tearing: true,
            vsync: false,
            async_compute: true,
            weather_fix: true,
            rain_fix: true,
            district_logos: true,
            ds_triggers: true,
            ds_trigger_style: "enhanced".into(),
            ds_trigger_strength: "strong".into(),
            ds_car_feel: false,
            ds_lightbar: "dynamic".into(),
            ds_haptics: true,
            ds_haptics_strength: "normal".into(),
            ds_road_feel: "normal".into(),
            ds_knocks: true,
            trigger_full_left: "100".into(),
            trigger_full_right: "100".into(),
            ds_touchpad: "on".into(),
            xbox_impulse_triggers: true,
            mouse_keyboard: true,
            anisotropy: 16,
            anisotropy_all: false,
            mirror_trees: 4,
            raw_shadows: "all".into(),
            leaf_shadows: true,
            lamp_shadows: "on".into(),
            steady_light: true,
            hair_noise: true,
            haze_guides: true,
            near_mirrors: true,
            rr_model: "auto".into(),
            render_scale: "1".into(),
            hdr_auto: true,
            perf_overlay_size: "full".into(),
            shader_toast: true,
            game_language: "auto".into(),
            high_priority: false,
            mods: true,
            trophy_notice: true,
            trophy_sound: "normal".into(),
            parachute_guard: false,
            dstorage_cache_gb: None,
            cache_max_gb: None,
            disable_d3d_implicit_cache: true,
            fine_hair: true,
            console_detail: false,
            use_mfg_unlocker: false,
            mfg_unlocker: PathBuf::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Theme {
    pub preset: String,
    pub colors: settings::Values,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            preset: "ember".into(),
            colors: Default::default(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Config {
    pub paths: Paths,
    pub launch: LaunchOptions,
    pub theme: Theme,
}

/// What [`Config::open`] found.
pub struct Opened {
    pub config: Config,
    /// What the player has to know of it.
    pub notice: Option<String>,
    /// The file that is there could be neither read nor copied: nothing may be written over it.
    pub unkept: bool,
}

/// Reads a file that a scanner or a backup may have open for a moment.
fn read_patiently(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match fs::read(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound && tries < 10 => std::thread::sleep(std::time::Duration::from_millis(50)),
            done => return done,
        }
        tries += 1;
    }
}

impl Config {
    pub fn initial(base: &Path) -> Self {
        let from_env = |key| {
            env::var_os(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        let cwd = env::current_dir().ok();
        let launcher = env::current_exe().ok();
        let beside = launcher.as_deref().and_then(Path::parent);
        let game_dir = from_env("LARP_GAME_DIR")
            .or_else(|| {
                [cwd.as_deref(), beside, beside.and_then(Path::parent)]
                    .into_iter()
                    .flatten()
                    .find(|dir| dir.join(GAME_EXE).is_file())
                    .map(Path::to_owned)
            })
            .unwrap_or_default();
        let larp_exe = [beside, cwd.as_deref(), Some(game_dir.as_path())]
            .into_iter()
            .flatten()
            .filter(|dir| !dir.as_os_str().is_empty())
            .flat_map(|dir| {
                [
                    dir.join("neat.exe"),
                    dir.join("bin").join("neat.exe"),
                    dir.join("whiskey.exe"),
                    dir.join("bin").join("whiskey.exe"),
                    dir.join("larp.exe"),
                    dir.join("bin").join("larp.exe"),
                ]
            })
            .find(|file| file.is_file())
            .unwrap_or_default();
        let data_dir = from_env("LARP_DATA_DIR").unwrap_or_else(|| {
            let packaged = game_dir.join("data");
            if packaged.is_absolute() && packaged.is_dir() {
                packaged
            } else {
                base.join("data")
            }
        });
        Self {
            paths: Paths {
                game_dir,
                larp_exe,
                data_dir,
                bindings: from_env("LARP_MNK_BINDINGS").unwrap_or_default(),
                cache_dir: from_env("LARP_CACHE_DIR").unwrap_or_else(|| base.join("cache")),
                shader_replace: from_env("LARP_SHADER_REPLACE").unwrap_or_default(),
            },
            ..Self::default()
        }
    }

    /// The config to begin with, whatever is in the file. One that cannot be read is kept first, for the next change is written in its place.
    pub fn open(base: &Path) -> Opened {
        let error = match Self::load(base) {
            Ok(config) => return Opened { config, notice: None, unkept: false },
            Err(error) => error,
        };
        let kept = Self::keep(base);
        let fate = match &kept {
            Ok(Some(copy)) => format!("What stood there is kept in {}.", copy.display()),
            Ok(None) => String::new(),
            Err(why) => format!("Nothing is saved for as long as it cannot be copied either ({why:#})."),
        };
        let notice = format!("{error:#}\nThe launcher begins with the paths and options of a new installation. {fate}");
        Opened { config: Self::initial(base), notice: Some(notice), unkept: kept.is_err() }
    }

    /// Keeps the file that is there beside it.
    pub fn keep(base: &Path) -> Result<Option<PathBuf>> {
        settings::keep_copy(&base.join("launcher-config.json"), "broken")
    }

    pub fn load(base: &Path) -> Result<Self> {
        let path = base.join("launcher-config.json");
        match read_patiently(&path) {
            Ok(bytes) => {
                let mut config: Self = serde_json::from_str(settings::text_of(bytes).trim_start_matches('\u{feff}'))
                    .with_context(|| format!("Reading {}", path.display()))?;
                let beside = env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(Path::to_owned));
                let mut dirty = migrate_core_exe(&mut config.paths, beside.as_deref());
                dirty |= forget_games_bindings(&mut config.paths);
                dirty |= config.launch.migrate();
                if dirty {
                    let _ = config.save(base);
                }
                Ok(config)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::initial(base)),
            Err(error) => Err(error).with_context(|| format!("Opening {}", path.display())),
        }
    }

    pub fn save(&self, base: &Path) -> Result<()> {
        self.validate()?;
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        settings::atomic_write(&base.join("launcher-config.json"), &bytes)
    }

    pub fn validate(&self) -> Result<()> {
        let options = &self.launch;
        ensure!(
            options.resolution == DEFAULT || settings::offers_size(&options.resolution),
            "Choose a supported resolution"
        );
        ensure!(
            matches!(
                options.dlss_preset.as_str(),
                "default" | "M" | "L" | "K" | "J" | "E" | "D" | "C" | "B" | "A"
            ),
            "Choose a supported DLSS preset"
        );
        ensure!(
            matches!(
                options.dlss_int8.as_str(),
                "off"
                    | "auto-precision"
                    | "auto-performance"
                    | "m-int8"
                    | "m-perf"
                    | "l-int8"
                    | "l-perf"
            ),
            "Choose a supported DLSS INT8 mode"
        );
        ensure!(
            matches!(options.rt.as_str(), "hardware" | "off"),
            "Choose a ray tracing mode"
        );
        ensure!(
            matches!(options.gi_ultra_range.as_str(), "medium" | "wide" | "max"),
            "Choose a supported Ultra GI reflection range"
        );
        ensure!(
            options.mip_bias.is_none_or(f32::is_finite),
            "Mip bias must be a finite number"
        );
        ensure!(
            matches!(
                options.mip_bias_mode.as_str(),
                "stable" | "auto" | "auto-soft" | "off"
            ),
            "Choose a supported texture mip bias mode"
        );
        ensure!(
            matches!(options.anisotropy, 0 | 2 | 4 | 8 | 16),
            "Choose 2, 4, 8 or 16 times anisotropic filtering, or the game's own"
        );
        ensure!(
            (1..=16).contains(&options.mirror_trees),
            "Choose 1 to 16 times the distance for trees in mirrors"
        );
        ensure!(
            matches!(options.raw_shadows.as_str(), "all" | "sun" | "off"),
            "Choose which shadows Ray Reconstruction cleans up"
        );
        ensure!(
            matches!(options.lamp_shadows.as_str(), "on" | "cars" | "off"),
            "Choose which lamps throw shadows"
        );
        ensure!(
            matches!(options.rr_model.as_str(), "auto" | "D" | "E" | "F"),
            "Choose a Ray Reconstruction model"
        );
        ensure!(
            options
                .render_scale
                .parse::<f32>()
                .is_ok_and(|scale| (0.2..=1.0).contains(&scale)),
            "Render scale is a number from 0.2 to 1"
        );
        ensure!(
            matches!(options.perf_overlay_size.as_str(), "full" | "small"),
            "Choose a size for the performance overlay"
        );
        ensure!(
            matches!(options.ds_haptics_strength.as_str(), "light" | "normal" | "strong"),
            "Choose how strong the haptics are"
        );
        ensure!(
            matches!(options.ds_trigger_style.as_str(), "ps5" | "enhanced"),
            "Choose a DualSense trigger style"
        );
        ensure!(
            matches!(options.ds_road_feel.as_str(), "off" | "normal" | "strong"),
            "Choose a DualSense road feel level"
        );
        ensure!(
            [&options.trigger_full_left, &options.trigger_full_right]
                .iter()
                .all(|at| at.parse::<u8>().is_ok_and(|pct| (20..=100).contains(&pct))),
            "Trigger full press percent must be between 20 and 100"
        );
        ensure!(
            matches!(options.ds_touchpad.as_str(), "off" | "map" | "swipes" | "on" | "split"),
            "Choose what the touchpad does"
        );
        ensure!(
            matches!(options.trophy_sound.as_str(), "off" | "low" | "normal" | "high"),
            "Choose how loud the sound of a trophy is"
        );
        ensure!(
            options.game_language == "auto" || GAME_LANGUAGES.contains(&options.game_language.as_str()),
            "Choose a language of the game"
        );
        ensure!(
            options.display == DEFAULT
                || options
                    .display
                    .parse::<usize>()
                    .is_ok_and(|n| (1..=32).contains(&n)),
            "Choose the primary display or a display number from 1 to 32"
        );
        ensure!(
            matches!(options.prepare_mode.as_str(), "fast" | "balanced" | "full"),
            "Choose a supported shader preparation mode"
        );
        ensure!(
            matches!(options.texture_policy.as_str(), "off" | "vram" | "full"),
            "Choose a supported texture memory policy"
        );
        ensure!(
            matches!(options.quad_prewarm.as_str(), "masked" | "mesh" | "off"),
            "Choose a supported quad mask prewarm mode"
        );
        ensure!(
            matches!(options.subrender_workers, 0 | 5..=8),
            "Choose Auto or 5 to 8 subrender workers"
        );
        for (label, value) in [
            ("Stream budget", options.stream_budget),
            ("Card budget", options.card_budget),
        ] {
            ensure!(
                value.is_none_or(|amount| (1..=(u64::MAX >> 20)).contains(&amount)),
                "{label} must be a positive number of MB"
            );
        }
        ensure!(
            options
                .dstorage_cache_gb
                .is_none_or(|amount| amount <= (u64::MAX >> 30)),
            "DirectStorage cache cap is too large"
        );
        ensure!(
            options
                .cache_max_gb
                .is_none_or(|amount| amount <= (u64::MAX >> 30)),
            "Shader & pipeline cache cap is too large"
        );
        ensure!(
            matches!(
                self.theme.preset.as_str(),
                "ember" | "obsidian" | "paper" | "zinc" | "chalk"
            ),
            "Unknown theme"
        );
        for (key, value) in &self.theme.colors {
            let digits = value.strip_prefix('#').unwrap_or("");
            ensure!(
                THEME_TOKENS.contains(&key.as_str())
                    && digits.len() == 6
                    && digits.bytes().all(|digit| digit.is_ascii_hexdigit()),
                "Invalid theme color {key}"
            );
        }
        Ok(())
    }
}

pub fn absolute(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "Choose an absolute path");
    // Keep the user-facing Windows path syntax for arguments and environment variables.
    Ok(path.to_owned())
}

fn is_in_source_tree(path: &Path) -> bool {
    path.ancestors().any(|dir| dir.join(".larp-root").is_file())
}

pub fn writable_dir(path: &Path) -> Result<PathBuf> {
    let path = absolute(path)?;
    let parent = path
        .ancestors()
        .find(|dir| dir.exists())
        .context("This drive does not exist")?;
    let resolved = parent.canonicalize()?;
    ensure!(resolved.is_dir(), "{} is a file", parent.display());
    ensure!(
        !is_in_source_tree(&resolved),
        "Choose a folder outside the LARP source tree"
    );
    Ok(path)
}

pub fn data_dir(path: &Path) -> Result<PathBuf> {
    let dir = writable_dir(path)?;
    writable_dir(&dir.join("7952987A"))?;
    Ok(dir)
}

pub fn is_launcher_exe(path: &Path) -> bool {
    let by_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| {
            n.eq_ignore_ascii_case("neat-launcher.exe")
                || n.eq_ignore_ascii_case("whiskey-launcher.exe")
                || n.eq_ignore_ascii_case("larp-launcher.exe")
                || n.eq_ignore_ascii_case("vodka-launcher.exe")
        });
    if by_name {
        return true;
    }
    if let (Ok(given), Ok(current)) = (path.canonicalize(), std::env::current_exe().and_then(|p| p.canonicalize())) {
        return given == current;
    }
    false
}

pub fn validate_path(key: &str, path: &Path) -> Result<()> {
    match key {
        "gameDir" => {
            ensure!(
                absolute(path)?.join(GAME_EXE).is_file(),
                "Select the folder containing {GAME_EXE}"
            );
        }
        "larpExe" => {
            ensure!(
                absolute(path)?.is_file()
                    && path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe")),
                "Select the NEAT executable (neat.exe)"
            );
            ensure!(
                !is_launcher_exe(path),
                "That is the launcher itself (neat-launcher.exe). Select neat.exe instead."
            );
        }
        "dataDir" => {
            data_dir(path)?;
        }
        "cacheDir" => {
            writable_dir(path)?;
        }
        "shaderReplace" => {
            ensure!(
                path.as_os_str().is_empty() || absolute(path)?.is_dir(),
                "Select a shader replacement folder"
            );
        }
        "bindings" | "mfgUnlocker" => {
            let ext = if key == "bindings" { "ini" } else { "dll" };
            ensure!(
                path.as_os_str().is_empty()
                    || (absolute(path)?.is_file()
                        && path
                            .extension()
                            .is_some_and(|given| given.eq_ignore_ascii_case(ext))),
                "Select an existing .{ext} file"
            );
        }
        _ => anyhow::bail!("Unknown path field"),
    }
    Ok(())
}

pub fn migrate_core_exe(paths: &mut Paths, beside: Option<&Path>) -> bool {
    let is_legacy_name = paths
        .larp_exe
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("larp.exe") || n.eq_ignore_ascii_case("whiskey.exe"));
    if is_legacy_name
        && let Some(parent) = paths.larp_exe.parent()
    {
        let sibling = parent.join("neat.exe");
        if sibling.is_file() {
            paths.larp_exe = sibling;
            return true;
        }
    }
    if is_legacy_name
        && let Some(dir) = beside
    {
        let beside_neat = dir.join("neat.exe");
        if beside_neat.is_file() {
            paths.larp_exe = beside_neat;
            return true;
        }
    }
    if (paths.larp_exe.as_os_str().is_empty() || !paths.larp_exe.is_file())
        && let Some(dir) = beside
    {
        for name in ["neat.exe", "whiskey.exe"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                paths.larp_exe = candidate;
                return true;
            }
        }
    }
    false
}

/// Older versions stored the path of the bindings.ini in the game's folder as if it had been chosen. Without a path it is that file anyway, of whichever
/// folder the game is in, and there or not.
fn forget_games_bindings(paths: &mut Paths) -> bool {
    let own = !paths.game_dir.as_os_str().is_empty() && same_path(&paths.bindings, &paths.game_dir.join("bindings.ini"));
    if own {
        paths.bindings = PathBuf::new();
    }
    own
}

fn same_path(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    #[cfg(windows)]
    {
        let norm = |p: &Path| {
            p.to_string_lossy()
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_ascii_lowercase()
        };
        if !a.as_os_str().is_empty() && norm(a) == norm(b) {
            return true;
        }
    }
    matches!((a.canonicalize(), b.canonicalize()), (Ok(ca), Ok(cb)) if ca == cb)
}

fn copy_tree_missing(src: &Path, dst: &Path) -> Result<()> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst).with_context(|| format!("Creating {}", dst.display()))?;
    for entry in fs::read_dir(src).with_context(|| format!("Reading {}", src.display()))? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            continue;
        }
        if ty.is_dir() {
            copy_tree_missing(&from, &to)?;
        } else if ty.is_file() && !to.exists() {
            // (Under another name until it is whole: a part of a save would count as one that is there.)
            let mut part = entry.file_name();
            part.push(".part");
            let part = dst.join(part);
            fs::copy(&from, &part)
                .and_then(|_| fs::rename(&part, &to))
                .with_context(|| format!("Copying {} to {}", from.display(), to.display()))?;
        }
    }
    Ok(())
}

/// First-run read-only copy migration from a legacy `app.whiskey.launcher` (or
/// `whiskey-launcher`) config directory into `new_base` (`app.neat.launcher`).
/// Never modifies or deletes anything in `legacy_base`, and keeps existing
/// multi-GB shader/pipeline cache folders in place to avoid slow duplication.
/// Saves that cannot be copied stay in use where they are: the error says so.
pub fn migrate_legacy_base(new_base: &Path, legacy_base: Option<&Path>) -> Result<bool> {
    if new_base.join("launcher-config.json").is_file() {
        return Ok(false);
    }
    let Some(old_base) = legacy_base.filter(|p| !same_path(p, new_base) && p.join("launcher-config.json").is_file()) else {
        return Ok(false);
    };
    fs::create_dir_all(new_base).with_context(|| format!("Creating {}", new_base.display()))?;
    let raw = fs::read(old_base.join("launcher-config.json"))
        .with_context(|| format!("Reading legacy {}", old_base.display()))?;
    let Ok(mut config) = serde_json::from_slice::<Config>(&raw) else {
        settings::atomic_write(&new_base.join("launcher-config.json"), &raw)?;
        return Ok(true);
    };

    let old_data = old_base.join("data");
    let new_data = if same_path(&config.paths.data_dir, old_base) {
        Some(new_base.to_path_buf())
    } else if same_path(&config.paths.data_dir, &old_data) {
        Some(new_base.join("data"))
    } else {
        None
    };
    let mut saves = Ok(());
    if let Some(new_data) = new_data {
        let old_data = &config.paths.data_dir;
        saves = copy_tree_missing(&old_data.join("7952987A"), &new_data.join("7952987A"))
            .with_context(|| format!("The saves of the older launcher could not be copied. The game goes on using them in {}", old_data.display()));
        if saves.is_ok() {
            config.paths.data_dir = new_data;
        }
    }

    let old_cache = old_base.join("cache");
    if same_path(&config.paths.cache_dir, &old_cache) && !old_cache.is_dir() {
        config.paths.cache_dir = new_base.join("cache");
    }

    let mut bytes = serde_json::to_vec_pretty(&config)?;
    bytes.push(b'\n');
    settings::atomic_write(&new_base.join("launcher-config.json"), &bytes)?;
    saves.map(|()| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_launch_options_match_get27_defaults_and_preserve_existing_profiles() {
        let mut config: Config = serde_json::from_str(r#"{"launch":{}}"#).unwrap();
        assert!(config.launch.close_on_launch);
        assert!(!config.launch.ultimate_edition && !config.launch.vice_city_pack, "an add-on is owned only when the player ticks it");
        assert_eq!(config.launch.subrender_workers, 0);
        assert!(config.launch.async_compute);
        assert!(config.launch.weather_fix);
        assert!(config.launch.rain_fix);
        assert!(config.launch.district_logos);
        assert!(config.launch.disable_d3d_implicit_cache);
        assert!(!config.launch.use_mfg_unlocker);
        for n in 0..=9 {
            config.launch.subrender_workers = n;
            assert_eq!(config.validate().is_ok(), matches!(n, 0 | 5..=8));
        }
        // (A profile from when there was a Series S to choose loses that, and nothing else.)
        let existing: Config = serde_json::from_str(r#"{"launch":{"subrenderWorkers":8,"console":"series-s"}}"#).unwrap();
        assert_eq!(existing.launch.subrender_workers, 8);
        assert!(!serde_json::to_string(&existing).unwrap().contains("series-s"));
    }

    #[test]
    fn dlss_int8_defaults_to_off_and_validates_modes() {
        let mut config: Config =
            serde_json::from_str(r#"{"launch": {"dlssPreset": "K"}}"#).unwrap();
        assert_eq!(config.launch.dlss_int8, "off");
        for mode in [
            "off",
            "auto-precision",
            "auto-performance",
            "m-int8",
            "m-perf",
            "l-int8",
            "l-perf",
        ] {
            config.launch.dlss_int8 = mode.into();
            config.validate().unwrap();
        }
        config.launch.dlss_int8 = "unsupported".into();
        assert_eq!(
            config.validate().unwrap_err().to_string(),
            "Choose a supported DLSS INT8 mode"
        );
    }

    #[test]
    fn gi_ultra_range_defaults_to_medium_and_validates_modes() {
        let mut config: Config =
            serde_json::from_str(r#"{"launch": {"dlssPreset": "K"}}"#).unwrap();
        assert_eq!(config.launch.gi_ultra_range, "medium");
        for mode in ["medium", "wide", "max"] {
            config.launch.gi_ultra_range = mode.into();
            config.validate().unwrap();
        }
        config.launch.gi_ultra_range = "unsupported".into();
        assert_eq!(
            config.validate().unwrap_err().to_string(),
            "Choose a supported Ultra GI reflection range"
        );
    }

    #[test]
    fn choices_that_are_gone_become_what_they_came_to() {
        for (saved, shown) in [
            ("default", "default"),
            ("2560x1440", "2560x1440"),
            ("3440x1440", "3440x1440"),
            ("3840x1200", "3840x1200"),
            ("1600x900", "1600x900"),
            ("2880x1620", "2880x1620"),
            ("2560x1441", "2560x1440"),
            ("320x240", "1280x720"),
        ] {
            let mut launch = LaunchOptions { resolution: saved.into(), ..Default::default() };
            assert_eq!(launch.migrate(), saved != shown, "{saved}");
            assert_eq!(launch.resolution, shown, "{saved}");
        }
        for (saved, same) in [("auto", "stable"), ("off", "stable"), ("auto-soft", "auto-soft")] {
            let mut launch = LaunchOptions { mip_bias_mode: saved.into(), ..Default::default() };
            launch.migrate();
            assert_eq!(launch.mip_bias_mode, same);
        }
    }

    #[test]
    fn a_saved_32_10_resolution_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("launcher-config.json"), r#"{"launch":{"resolution":"3840x1200"}}"#).unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        loaded.validate().unwrap();
        assert_eq!(loaded.launch.resolution, "3840x1200");
    }

    #[test]
    fn custom_resolutions_accept_even_bounds_and_reject_invalid() {
        for valid in [DEFAULT, "640x360", "1600x900", "2560x1080", "2880x1620", "3840x1200", "3840x1600", "7680x4320"] {
            let mut cfg = Config::default();
            cfg.launch.resolution = valid.into();
            cfg.validate().unwrap_or_else(|e| panic!("{valid} should be valid: {e}"));
        }
        for invalid in [
            "",
            "0x0",
            "638x360",
            "640x358",
            "7682x4320",
            "7680x4322",
            "9999x9999",
            "2560x1441",
            "2561x1440",
            "01920x1080",
            "1920X1080",
            "1920x1080x60",
            "abc",
        ] {
            let mut cfg = Config::default();
            cfg.launch.resolution = invalid.into();
            assert!(cfg.validate().is_err(), "{invalid} should be rejected");
        }
    }

    #[test]
    fn migrates_legacy_rt_off_to_hardware() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("launcher-config.json"),
            r#"{"launch": {"rt": "off"}}"#,
        )
        .unwrap();
        let loaded = Config::load(dir.path()).unwrap();
        assert_eq!(loaded.launch.rt, "hardware");
    }

    #[test]
    fn migrates_legacy_larp_and_whiskey_exe_to_neat_exe() {
        let dir = tempfile::tempdir().unwrap();
        let legacy_larp = dir.path().join("larp.exe");
        let legacy_whiskey = dir.path().join("whiskey.exe");
        let neat = dir.path().join("neat.exe");
        fs::write(&legacy_larp, b"old").unwrap();
        fs::write(&legacy_whiskey, b"old2").unwrap();
        fs::write(&neat, b"new").unwrap();
        for old in [legacy_larp, legacy_whiskey] {
            let mut paths = Paths {
                larp_exe: old,
                ..Paths::default()
            };
            assert!(migrate_core_exe(&mut paths, None));
            assert_eq!(paths.larp_exe, neat);
        }
    }

    #[test]
    fn the_bindings_of_the_games_folder_are_no_chosen_file() {
        let dir = tempfile::tempdir().unwrap();
        let (game, other) = (dir.path().join("game"), dir.path().join("mine.ini"));
        fs::create_dir(&game).unwrap();
        // (There or not: it was deleted to begin anew.)
        for (bindings, kept) in [(game.join("bindings.ini"), PathBuf::new()), (other.clone(), other), (PathBuf::new(), PathBuf::new())] {
            let paths = Paths { game_dir: game.clone(), bindings, ..Default::default() };
            Config { paths, ..Default::default() }.save(dir.path()).unwrap();
            assert_eq!(Config::load(dir.path()).unwrap().paths.bindings, kept);
        }
    }

    #[test]
    fn migrates_legacy_whiskey_base_without_modifying_source() {
        let root = tempfile::tempdir().unwrap();
        let old_base = root.path().join("app.whiskey.launcher");
        let new_base = root.path().join("app.neat.launcher");
        let old_title = old_base.join("7952987A");
        let old_cache = old_base.join("cache");
        fs::create_dir_all(old_title.join("saves")).unwrap();
        fs::create_dir_all(&old_cache).unwrap();
        fs::write(old_title.join("settings.ini"), "frame_rate = 60\n").unwrap();
        fs::write(old_title.join("saves").join("slot1.bin"), b"save-data").unwrap();
        fs::write(old_cache.join("big.blob"), b"cached").unwrap();

        let mut old_cfg = Config::default();
        old_cfg.paths.data_dir = old_base.clone();
        old_cfg.paths.cache_dir = old_cache.clone();
        old_cfg.launch.skip_intro = !old_cfg.launch.skip_intro;
        old_cfg.save(&old_base).unwrap();

        assert!(migrate_legacy_base(&new_base, Some(&old_base)).unwrap());
        // Running a second time is a no-op.
        assert!(!migrate_legacy_base(&new_base, Some(&old_base)).unwrap());

        let migrated = Config::load(&new_base).unwrap();
        assert_eq!(migrated.launch.skip_intro, old_cfg.launch.skip_intro);
        assert_eq!(migrated.paths.data_dir, new_base);
        // Existing cache dir stays in place instead of duplicating GBs of blobs.
        assert_eq!(migrated.paths.cache_dir, old_cache);
        assert_eq!(
            fs::read_to_string(new_base.join("7952987A").join("settings.ini")).unwrap(),
            "frame_rate = 60\n"
        );
        assert_eq!(
            fs::read(new_base.join("7952987A").join("saves").join("slot1.bin")).unwrap(),
            b"save-data"
        );
        // Legacy source remains completely untouched (read-only).
        assert!(old_base.join("launcher-config.json").is_file());
        assert_eq!(
            fs::read(old_title.join("saves").join("slot1.bin")).unwrap(),
            b"save-data"
        );
    }

    #[test]
    fn saves_that_cannot_be_copied_stay_in_use_where_they_are() {
        for inner in ["", "data"] {
            let root = tempfile::tempdir().unwrap();
            let old_base = root.path().join("app.whiskey.launcher");
            let new_base = root.path().join("app.neat.launcher");
            let old_data = if inner.is_empty() { old_base.clone() } else { old_base.join(inner) };
            let saves = old_data.join("7952987A").join("saves");
            fs::create_dir_all(&saves).unwrap();
            fs::write(saves.join("slot1.bin"), b"save-data").unwrap();
            let mut old = Config::default();
            old.paths.data_dir = old_data.clone();
            old.save(&old_base).unwrap();
            // (A file where the folder has to be is as good as a full disk.)
            fs::create_dir_all(&new_base).unwrap();
            let new_data = if inner.is_empty() { new_base.clone() } else { new_base.join(inner) };
            fs::create_dir_all(&new_data).unwrap();
            fs::write(new_data.join("7952987A"), b"").unwrap();

            let told = format!("{:#}", migrate_legacy_base(&new_base, Some(&old_base)).unwrap_err());
            assert!(told.contains(old_data.to_str().unwrap()), "{told}");
            assert_eq!(Config::load(&new_base).unwrap().paths.data_dir, old_data);
            assert!(!migrate_legacy_base(&new_base, Some(&old_base)).unwrap());
        }
    }

    #[test]
    fn a_config_that_cannot_be_read_is_kept_before_another_takes_its_place() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("launcher-config.json");
        let mut config = Config::default();
        config.paths.data_dir = dir.path().join("größer");
        config.save(dir.path()).unwrap();
        let good = fs::read_to_string(&file).unwrap();
        // As Notepad may save it, that is no other text.
        for bytes in [format!("\u{feff}{good}").into_bytes(), good.chars().map(|c| c as u8).collect()] {
            fs::write(&file, bytes).unwrap();
            let opened = Config::open(dir.path());
            assert!(opened.config == config && opened.notice.is_none() && !opened.unkept);
        }
        // In use for a moment is no reason to begin anew.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let held = fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
            assert!(fs::read(&file).is_err());
            let holder = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(120));
                drop(held);
            });
            assert_eq!(Config::load(dir.path()).unwrap(), config);
            holder.join().unwrap();
        }

        let broken = good.replace("\"closeOnLaunch\": true", "\"closeOnLaunch\": \"yes\"");
        assert_ne!(broken, good);
        fs::write(&file, &broken).unwrap();
        let copy = dir.path().join("launcher-config.json.broken");
        for _ in 0..2 {
            let opened = Config::open(dir.path());
            assert!(opened.notice.unwrap().contains(copy.to_str().unwrap()) && !opened.unkept);
            assert_eq!(opened.config.paths.data_dir, Config::initial(dir.path()).paths.data_dir);
        }
        Config::open(dir.path()).config.save(dir.path()).unwrap();
        assert_eq!(fs::read_to_string(&copy).unwrap(), broken);
        assert!(!dir.path().join("launcher-config.json.broken2").exists());

        // What cannot be copied either is not written over. (A folder is as good as a file that is not ours to read.)
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(Config::open(dir.path()).unkept);
    }

    #[test]
    fn config_round_trips_paths_launch_and_palette() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::initial(dir.path());
        config.launch.resolution = "2560x1440".into();
        config.launch.card_budget = Some(6144);
        config.theme.preset = "paper".into();
        config
            .theme
            .colors
            .insert("accent".into(), "#333333".into());
        config.save(dir.path()).unwrap();
        assert_eq!(Config::load(dir.path()).unwrap(), config);
        config
            .theme
            .colors
            .insert("accent".into(), "#xyzxyz".into());
        assert!(config.save(dir.path()).is_err());
        assert_eq!(
            Config::load(dir.path()).unwrap().theme.colors["accent"],
            "#333333"
        );
    }
}
