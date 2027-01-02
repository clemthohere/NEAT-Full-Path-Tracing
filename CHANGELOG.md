# NEAT changelog

> [NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later · see [NOTICE.md](NOTICE.md) and [AGENTS.md](AGENTS.md) for license and attribution terms.

## 0.18.7

- **Multithreaded RT scene gather & D3D12 / CPU throughput (`N3a`/`N3b`/`N4`/`N5`/`N14`):** adds multithreaded ray-tracing scene instance gather (`engine/rt_gather`, helper thread with AVX2/AVX-512 math and dynamic 4× `mirror_trees` preservation), `DYNAMIC_DEPTH_BIAS` shadow PSO collapse (`list_bias`), batched shared descriptor table fills (`desc_eh`), parallel NVAPI DRS startup profile reads (`driver_cache_eh`), `O(1)` `SlotIndex` & inline `fast::Sum`, 32-shard cache-line-padded `textures::live` RwLock, `pc-kin` sibling PSO background preloading, async `textures/spare` target reserve, dependency-ordered copy-queue list splitting (`eh_repairs`), runtime-detected `AVX-512F` / AVX2 / SSE2 CPU shadow-buffer diffing (`put_diffed`), empty projected-decal clear & tile-sort skip (`wide_clear`), AMD Zen 1–4 masked vector store replacement (`masked_stores`), zero-collision engine hot-loop optimizations (`tick_*`), plus `LARP_PC_BARRIER_CPU_OPT` (64-entry 2-way `Stamps` cache + `Spans::add` fast paths in `render/overlap.rs`) and `LARP_PC_VIEWS_TEX_OPT` (`SEEN_KEPT` sweep skip + cache-line-padded per-thread `ReadyWrites` counters in `render/views.rs`).
- **VRAM residency & budget upgrades (`N2`):** keeps the Max RT reflection hit list in VRAM (`rings.rs`, eliminating PCIe atomics and HDMI Dolby Atmos audio dropouts), raises `D3D12_RESIDENCY_PRIORITY_HIGH` on ≥8 MiB mapped GPU-upload lookup tables (`residency_priority`), adds event-driven DXGI memory budget notifications with a 50 ms `LookCache` (`budget_news`), and adds a stray upload-heap detector (`astray`).
- **Photo Mode, camera, controls, idle power saver & launcher UX (`N7`–`N10`):** preserves camera-centered shadows and still-frame RT/GI convergence in Photo Mode (`LARP_PHOTO_MODE_QUALITY`) while auto-hiding the passive F9 overlay (`LARP_PHOTO_MODE_HIDE_OVERLAY`), adds Third-Person FOV `70–120°` (`LARP_THIRD_PERSON_FOV`), Depth of Field `Cutscenes only` mode, Finer Hair default ON (`LARP_PC_RENDER_HAIR`), native `QUIT GAME?` dialog with last-autosave timestamp (`exit_game_menu`), customizable NEAT hotkeys (`F7`/`F8`/`F11`/`F12` in `bindings.ini` & launcher/F10, leaving `F5`/`F6` free for mods), Idle Power Saver (`pause_idle`, 5 FPS while paused/F10 untouched, Photo Mode exempt), continuous Render Scale `33–100%`, custom FPS cap `10–1000`, Console-level detail toggle, Auto-Resolution fitting the primary display up to 4K, and PC Setup warnings for MSI Afterburner / RivaTuner Statistics Server OSD and AMD Ryzen X3D CPUs with SMT disabled.
- **Mod Manager v2 (`N11`):** adds non-destructive `LCP1` binary patch & `RPF9` raw archive member virtual overlays (applied at read time without modifying any game file on disk), `.lua`/`.luau` script and companion sound folder routing, `VISE` package layout support, and a new Virtual Overlays (`LCP1` / `RPF9`) section in the launcher Mods page.
- **Measured verification:** Windows CI (`1,483/1,483` tests + `184/184` launcher + `programs`) and our RTX 5080 Laptop test PC across a 10-shot 1440p shipping-path suite (8 static scenes + 2-frame still outdoor cast-shadow check `0.5 s` apart with zero shimmer, zero shadow acne, zero peter-panning, and zero `list_bias` flicker) and controlled same-evening A/B 1440p noon 72 km/h drive benchmarks (**`+1.1 fps` median [`28.8 ms` vs `29.8 ms`, `-1.0 ms`]** and **`+0.5–0.8 fps` still [`36.8–37.4` vs `36.0–36.9 fps`]** with v0.18.7 optimizations ON vs OFF: **34.0 fps** avg / **34.7 fps** median, `24.9 fps` 1% low [`p99 40.1 ms`], `9.6 ms` PT GPU, `26,835 MiB` Peak Private Commit [`-2.0 GiB` vs v0.18.5], `12,529 MB` Max VRAM, `1,683–2,368 MiB` free VRAM, **0 MiB** WDDM demoted) with zero errors, zero fallbacks, clean shutdown, and zero shader-pack rebuild needed when updating from v0.18.6.
- Ported from [Tequila](https://github.com/recompdev/tequila) v1.1.0 (GPL-3.0-or-later) with RPF9 archive reading via [OpenRage `or-io`](https://github.com/ragetools/openrage) (MIT, no bundled keys; see `third-party/openrage-LICENSE.txt`) and upstream credits preserved: EngineHook, Rum, Suspect Native, Zlizz3R, Darner, VK / skuzadev, Sebastiannnnnnnnnnnnnnnn, Edward Nygma, johnshepherdxyz, freshdyn0, Jorge, SkullboyNL, kole07139, albiiced, Ememas07, and contributors.

## 0.18.6

- **Ultrawide & custom resolutions (`Q1`):** full ultrawide (`>16:9`) HUD, menus, cutscenes, scopes, and mini-games (`larp-wide`, `wide`, `wide_options`, `wide_interface`, `hud_width`, `shapes`, plus 13 ultrawide-only shader rules with identity no-op at 16:9), HUD placement options, 26 resolution presets including `3840×1200`, and custom even `W×H` resolutions.
- **Native mod compatibility suite & Launcher QoL (`Q9`/`Q11`):** native mod compatibility layer (`mods` suite, `title_size`, `title_watch`, `homestead`, `host_name`, `late_plugins`, `truekeys`, `bbc`, `gameinput_shim`, Opus subtitle hook, `redirect_jmp_chain` parity), `Ctrl+K` accent-folded ranked settings search, 1-click anonymized bug-report bundler, `LARP_DISPLAY` monitor selector, non-blocking Resizable BAR guidance, `--play` desktop shortcut creator, and hardened GitHub version rollback.
- **RTX 50 breaking-glass TDR guard, engine crash guards (`N1`) & 10 Tequila `v1.1.0` hotfixes:** automatically skips the breaking-glass pass on RTX 50 GPUs to prevent TDR hangs (`LARP_BROKEN_GLASS=1` overrides), doubles the engine record pool to 40,000 (`record_room`, `release_lists`), adds `s_ff1_i32_b32` count-zero guard (`FIRST_BITS_OF_NOTHING`), adds `vehcontacts`, `junctionguard`, `wheelguard`, `aim_selection`, `job_room`, and `saves` guards, and merges 10 Tequila `v1.1.0` hotfixes across mip-fade / `texture_distance`, one-shot PSO wait (`LARP_PC_NO_DROP_ONCE`), RenoDX.4 LUT & HDR constants, 4-slot FG copy ring / 15-FPS lock / RTX 50 MFG tick hold, VRAM governor / `files_card`, `view_guard` / `PART` + `PED_FIELD_AT` crash guards, `pipelines.bin` AV fallback, Faster Startup camera flight, and DualSense phone/KBM/scopelook/pad-camera polish.
- **World visual polish (`N6`), 14 PT-active shader fixes (`N12`) & zero-overhead diagnostics (`N13`):** 64-frame `long_noise` dither, 850 m distant `street_lamps`, frame-rate-independent shallow water (`water_step`), `drawn_steps` anti-flicker, negative-bloom clamp shader replacements (eliminating black bloom squares), smooth rain dry-edge blend, opt-in chromatic aberration removal, 14 PT-active shader fixes (`untraced_rays_opt` reflection/water-blur patches, `07c93bfb77fecebb` compute wave-counter fix, negative-bloom clamps, and `FIRST_BITS_OF_NOTHING`), plus 7-site watchdog `STOOD_STILL` stack dumps and opt-in `LARP_PC_HITCH_CHAIN`, `LARP_UPDATE_PROFILE`, and `LARP_PC_SUBMIT_WARM`.
- **Measured verification:** Windows CI (`1,268/1,268` tests + `166/166` launcher + `programs`) and our RTX 5080 Laptop test PC across an 8-shot static + 4-shot 0.5 s in-motion 1440p shipping-path suite and noon 72 km/h drive benchmark (**35.7 fps** avg / **36.0 fps** median, **38.3 fps** still, **all-time best 1% low 27.5 fps** [`p99 36.3 ms`, `max 48.9 ms`], **9.2 ms** PT GPU, **26,452 MiB** Peak Private Commit [**-2.3 GiB** vs v0.18.5], `12,430 MB` Max VRAM, **0 MiB** WDDM demoted) with zero errors, zero motion artifacts, and clean shutdown.
- Ported from [Tequila](https://github.com/recompdev/tequila) v1.0.0 / v1.1.0 (GPL-3.0-or-later) with upstream credits preserved: UnknownSafe, sikrohytv125, EngineHook, Rum, Suspect Native, Darner, crsN, PsyX84, ka1qux, Zlizz3R (`faster-startup` v1.2.5, MIT), PengVIn, Coroq, LarpSandwich Native (MochaMishu), FiveNine, TibixDev, iceboerg00, r3d, Ranyery Coutinho, Marc Mas, Ememas07, Kole, albiiced, and contributors.

## 0.18.5

- **No bright rim at the foot of walls, mats and boxes:** light ways that start a few centimetres under the ray-traced floor are lifted above it, so neither the sky nor the room below shines in.
- **Sea, rivers and pools in reflections:** wet floors, cars and windows show the water's surface, its colour and the sun's glitter on it, where they showed the bottom of the bay or a black hole.
- **Steadier bounced light:** what is learned about the light of a place follows the picture's brightness, so walls no longer breathe when something bright comes into view, and the faint line that travelled across facades 10, 20 and 40 m away is gone.
- **Cleaner mirrors:** no black dots where relief leans a mirror into its own surface, truer distances for DLSS Ray Reconstruction, and no black pixels in frames that ask for more rays than there is room for.
- **Right colours in reflections:** signs, screens and tubes that stand in series each have their own light and colour, mass-placed props their own paint, and people their own hair colour.
- **Horizon and shore:** no dark band just above the horizon in reflections and bounced light, and no hard edges of the simplified ground in shallow water.
- **Curtains, blinds and plants right beside a lamp or a light tube** are lit as a whole, no longer cut into squares of 8 pixels, and let as much of each lamp through as the game means them to.
- **Crisp shadows of lamps:** each lamp casts its shadows with the size the game gives it for that. Before, they were made with the size for its brightness, up to twenty times as large, and many shadows indoors were a blur or missing.
- **Shadows begin right where things touch:** no thin line of light between an object and its shadow on a table or a floor.
- **Metal beside a light tube** shines along the whole tube instead of showing one bright spot at its middle.
- **Walls right beside a lamp or a light tube** get all of its light. They had little more than half of it.
- **Dark water** has no lone bright dots from lit places far away.
- **Less work in the ray programs:** sky misses skip unused hit records, `cellsFind` and `hints` add up by wave instead of per thread or per bin, `weigh` skips highlights on tubes that lie behind the surface, and `glow` reuses the record header read by `albedo`.
- **Measured verification:** verified across all 11 WARP path-tracing reference scenes (200–300 `truth` samples, zero stalls, zero NaNs), Windows CI (`1,102/1,102` tests + `155/155` launcher), and our RTX 5080 Laptop test PC across an 8-shot static + 4-shot 0.5 s in-motion 1440p shipping-path suite and noon 72 km/h drive benchmark (**36.7 fps** avg / **37.2 fps** median, **39.3–39.9 fps** still, `9.3 ms` PT GPU, `12,361 MB` Max VRAM, **0 MiB** WDDM demoted — `+1.1 fps` avg / `+2.0 fps` med faster than v0.18.4 with zero errors and zero shader-pack rebuild needed when updating from v0.18.4).
- Partly from [VIPT](https://github.com/noasden/VIPT) 0.4.2 by noasden (GPL-3.0-or-later), including shader optimizations from VIPT #12 by tikD1337.

## 0.18.4

- **Faster Startup (`Q2`):** adds first-load startup acceleration (`engine/fast_startup`, `render/startup_profiles.rs`) with automatic account-screen confirmation via direct virtual pad claim, `shaders.rpf` snapshot, reduced file-polling sleeps, shortened opening flight, and NVAPI DRS startup profile reuse (automatically skipped on scripted `LARP_SCENE` runs).
- **Streamline DLSS-G camera-cut continuity & FG tick-hold pacing (`Q3`):** prevents Streamline Frame Generation from dropping or stuttering across camera cuts (`LARP_PC_SL_KEEP_ON_CUT`, `render/skodar.rs`), and adds RTX 40 3×/4× cap-clock hold and 2× halved-rate driver fallback pacing (`reflex.rs`, `tickpace.rs`, `pace.rs`, `driver_profile.rs`).
- **Full-res sun shadow / CSM dynamic half-res fix (`Q8`):** disables the title's blocky dynamic half-resolution sun-shadow fallback (`2048 -> 1024`) by default (`LARP_CSM_NO_HALFRES`, `0x03282450`) and adds opt-in `LARP_SHADOW_FIX=1` sharp sun + nighttime local shadow tuning (`engine/csm_tuning.rs`).
- **DualSense/Xbox input, prompts, haptics, impulse triggers & live F10 controls (`Q6`):** adds DualSense Bluetooth `0x32` low-CPU haptics wait (`LARP_DS_BT_WAIT_OPT`), `-6 dB` driving soft-knee limiter, PS5 feel & 385-tap Kaiser 1.3 kHz low-pass filter (`feel.rs`, `band.rs`), opt-in `gin_feel.rs`, 1-finger touchpad map pan & 2-finger pinch-zoom (`touchpad.rs`), Create tap-to-View (`create_tap.rs`), Xbox impulse triggers via `Windows.Gaming.Input` + live vehicle/wheel-slip telemetry through unified `scripthook.rs`, SDL3 pad host bridge with Steam Input virtual pad fix (`28DE:11FF`), idle pad poll backoff, pause-map cursor markers (`mapmark.rs`), aircraft flight key prompts, right-stick car radio prompts, and live **F10 → Controls** + launcher vibration/trigger/touchpad settings.
- **Measured verification:** verified on our RTX 5080 Laptop test PC across a 6-shot 1440p shipping-path suite (7,849 frames) and two noon 72 km/h drive benchmarks (open-road windows **35.5–35.7 fps**, median **35.2 fps**, `28.4 ms`, **0 MiB** WDDM demoted) with zero errors, zero D3D12/TDR faults, single clean `script update: hooked`, and zero shader-pack rebuild needed when updating from v0.18.3.
- Tier-2 Batch A1 and A2 ports credited to [Tequila](https://github.com/recompdev/tequila) v1.0.0 (GPL-3.0-or-later) and original upstream contributors: Zlizz3R (`faster-startup` v1.2.0, MIT), jorjanion (`Ememas07/tequila` #18), Peacerabbit (`lmb-sun-shadow-fix` v0.8.1-shadowfix-3, GPL-3.0-or-later), larp-more-better v0.8.1, GIN TONIC AMERICA / Chris346logo, Darner, okone1995 (`ImpulseTriggersVI`), Ememas07, schema-naps, and VK / skuzadev v0.9.2.

## 0.18.3

- **3D trees & smooth 100 m tree crossfades (`T6`):** keeps trees in full 3D farther out with paired imposter-handoff timing (`tree_quality`, `tree_change`), widens the flat-to-far tree crossfade to 50 m and the imposter-to-3D crossfade from 5 m to 10 m (`tree_fade`), and keeps real 3D trees up to 4× farther in reflections (`mirror_trees`).
- **Smooth LOD & 250 ms texture mip-fade anti-pop-in overhaul (`T6`):** replaces harsh 2×2 LOD pop-in with 16-step rotating dither masks, 400 ms standalone transitions, 25% group bands, and 3% hysteresis (`gradient`), adds 15-frame streamed geometry fade-in (`fade_in`), scales pedestrian and model LOD distances to output height (`1.33×` at 1440p, `people`, `model_detail`), fades newly streamed texture mips smoothly over 250 ms via `ResourceMinLODClamp` (`render/fade`), and adds 3.86× upscaler-aware texture streaming distance (`texture_distance`) plus driving texture detail retention (`at_speed`).
- **RenoDX.4 PhotopicDRT HDR & opt-in Windows Dolby Vision (`T11`):** integrates the RenoDX.4 / PhotopicDRT HDR tone-mapping and live grading pipeline across 160 shader hooks (`hdr_join`, `b13 space50`) with 21 live **F10 → Picture** controls (exposure, gamma, contrast, saturation, shadows, highlights, highlight dechroma, bloom, film grain, vignette, presets), independent game HUD vs overlay paper-white controls, exact SDR pass-through (`+0.5%` luma vs v0.18.2), and opt-in Windows Dolby Vision DisplayConfig/WinRT detection with HDR10 static metadata isolation (`dolby.rs`).
- **Measured performance:** delivered **35.6 fps** avg / **35.7 fps** med (`28.1 ms`, p99 `37.9 ms`, **9.1 ms** PT GPU pass — +0.7 fps faster than v0.18.2 — and **0 MiB** WDDM demoted across 12,471 MB VRAM) on the 1440p noon 72 km/h drive with zero errors or crashes across 13,605 verified frames.
- Batch 3A and 3B ports credited to [Tequila](https://github.com/recompdev/tequila) v1.0.0 (GPL-3.0-or-later) and original upstream contributors: PhotopicDRT (Musa Haji / mqhaji, MIT shader math), RenoDX (clshortfuse, MIT), larp-more-better (`v0.8.1-renodx.4` / PR 1128 by brunofgmag), LarpSandwich Native (MochaMishu), VODKA (0xcreate0), VK (v0.9.1 / ToLIManl, v0.9.2), and Coroq v1.5.1 / albiiced.

## 0.18.2

- **20 engine crash & 30 s watchdog deadlock guards:** adds 12 core engine guards covering concurrent visible-list overflow (`visible`), startup zero frame-heap retry (`early`), infinite hash-probe loop watchdog protection (`view_guard`), motion-task lock pairing and sleep watchdog (`node_lock`, `node_wait`), empty upload-queue stack guard (`uploads`), vehicle buffer-pool freelist walk cap and serialization (`vehlock`, `vehfree`), null vehicle model-info guard (`vehicleguard`), freed child-entity vtable guard (`crashguard`), and O(n) indexed render-target page overlap checks (`shared_pages`), plus 8 toggleable game null/bounds guards (`LARP_PC_GAME_GUARDS`: `model_check`, `kind_lookup`, `interior_bounds`, `entity_components`, `page_transitions`, `event_pool`, `vehicle_lod_distances`, `addon_records`).
- **WDDM `D3DKMT` VRAM governor & 8–12 GB stability pack:** adds live WDDM local-residency telemetry and proactive eviction (`LARP_MEMORY_GOVERNOR`, `residency`, `governor`), dedicated + shared PDH eviction tracking with UMA adapter skip (`strayed`), completed DLSS/NGX handle retirement on reset (`LARP_PC_DLSS_RESET_RETIRE`), 5 s spare file-texture heap retention with urgent-pressure drop (`files_card`), lazy depth twins with early first-eviction under VRAM pressure (`textures`), low-RAM compute pipeline retention (`LARP_PC_KEEP_COMPUTE`), and a shared 8 ms per-frame pipeline wait budget (`LARP_PIPELINE_WAIT_MS`) with opt-in graphics pipeline residency (`LARP_KEEP_GRAPHICS_PIPELINES`).
- **RT-BVH dynamic BLAS cache (`LARP_PC_RT_V2`):** caches device-local prebuild info, reusable dynamic BLAS update scratch, a 128 MiB unpacked 16-bit index buffer cache (hardened with destination-buffer filtering and bounds checks so Opacity Micromap bench copies never collide with `ib_cache`), batch-local decode sharing, and narrower unpack barriers.
- **D3D12 command recording, DMA & worker throughput pack:** adds in-place barrier emission (`LARP_PC_BARRIER_V2`), a 4-way cache-line transient buffer SRV cache and batched stale-view sweep (`LARP_PC_VIEWS_V2`, `LARP_PC_VIEW_SWEEP_OPT`), bitmask-tracked root-slot command recording (`LARP_PC_RECORDER_V2`), early 8+ graphics command-list batch hand-over (`LARP_PC_HAND_OVER`), inline DMA read coalescing and 4 KiB thread-local small-upload sub-allocation (`LARP_PC_DMA_FILES_V2`), coalesced adjacent streamed-memory page commit/decommit runs (`LARP_PC_STREAM_SMOOTH`), RAM-scaled `mimalloc` purge delay, and `ABOVE_NORMAL` process priority on 14+ CPU systems with `NtGetNextThread` enumeration.
- **6 path-tracing-active optimized native shader overrides:** embeds 6 BLAKE3-verified native DXIL shader overrides (clouds/volumetrics, tiled lighting, and the road normal bias fix) directly inside `hustler_game.dll`.
- **Measured memory reduction:** cuts Peak Private Commit by **2.6 GB** (`24,768 MiB` vs `27,355 MiB` in `v0.17.8`) and Max VRAM by **686 MB** (`10,707 MB` vs `11,393 MB`, `0` demoted via WDDM residency) on the 1440p noon 72 km/h drive with zero errors or crashes.
- Batch 2A and 2B ports credited to [Tequila](https://github.com/recompdev/tequila) v1.0.0 (GPL-3.0-or-later) and original upstream contributors: LarpSandwich Native (MochaMishu), Suspect Native 3.1.1 (PengVIn, Clancy / ka1qux, Polka / tomk134, Kelvaroq-Resurrectum), Darner (TrustNo1), VK / skuzadev, grosterr, sanleesam, onydhserf, MagdalenaBaie, larp-more-better (v0.6.3), and mayathaim-hue.

## 0.18.1

- **Path-traced shrub/fern shadows & 48 m wind-swaying tree-leaf shadows:** restores small bushes and ferns to the ray-tracing acceleration structure and animates tree-leaf sun shadows in the wind (`LARP_PT_PLANT_SHADOWS`, default on when path tracing is active).
- **Clean overhead power cables under DLSS/RR/FSR/XeSS:** removes console-TAA widening and dither across 4 shaders so overhead cables render as crisp, unbroken wires instead of frayed dashed lines.
- **RTX 50 Blackwell sky, cloud, and fog fix:** guards `cloudShadow` sampling under `[branch]` in `gather_classified.hlsli` to prevent dark square sky/cloud blocks on RTX 50 GPUs.
- **DLSS Ray Reconstruction ≥32 jitter phases:** doubles the Ray Reconstruction jitter floor from 16 to 32 phases for cleaner subpixel convergence on hair, thin geometry, and glass.
- **Windows Developer Mode `D3DSCache` stutter fix:** stops disabling Windows' `D3DSCache` alongside the driver-managed cache and probes cache health cleanly before device wake, eliminating 40–540 ms first-draw stalls on Developer-Mode Windows PCs.
- **Steady reflected objects hysteresis:** keeps edge-of-threshold parked cars and props stable in wet-road and storefront reflections (`LARP_RT_STEADY_OBJECTS`).
- **`fast-bcpack 0.2.1` & broadcast-black skipped Bink movie frames:** restores fast BC7 decoding and initializes skipped startup/TV Bink movie buffers to broadcast black (never solid green), skipping only the first startup film.
- **Hardened small-prop sun-shadow merging:** adds a queue-safe 4-slot cross-batch GPU snapshot ring fallback for `SCENES[1] -> OF_SUN`, a `0x59` exclusion mask (blocking hair shells, room blockers, water, and distant tree proxies while admitting safe `0x04` combinations), and one-shot `sun_merge_check` telemetry (`result="merged"`).
- Batch 1 ports credited to [Tequila](https://github.com/recompdev/tequila) v1.0.0 (GPL-3.0-or-later) and original upstream contributors: larp-more-better (v0.8.0/v0.9.0), jorjanion, xalow, Kole, Darner (TrustNo1 / C-GDev), and PengVIn.

## 0.17.8

- **Vehicle wear, dirt, and 3-coat clearcoat reflections:** reflections now preserve vehicle dirt, mud, wear, rust, and three-coat clearcoat roughness alongside energy-conserving GGX VNDF clearcoat bounce, keeping glossy and weathered vehicles rich, crisp, and firefly-free.
- **Distant night lamps and sharper storefront glass:** distant and off-screen night lamps stay stably lit and reflected down wet streets without popping, paired with lamp identity fingerprinting, seamless window-behind-lamp continuity, and crisper near-mirror reflections across storefront glass and chrome.
- **Zenith sky-openness interior GI and cache robustness:** zenith sky-openness indoor detection and stronger radiance-cache cell fallbacks bring tiled bathroom indirect lighting to `1.01×` of 320-frame path-traced truth while keeping unlit dark rooms cleaner and darker with zero ceiling leaks.
- **Zero-ghosting matte skin and clothing specular smoothing:** smooths daytime specular grain on matte skin and fabrics while keeping wet eyes, metal hardware, and backlit hair strands razor-sharp with zero motion ghosting.
- **Curved shadow terminators and grazing terrain contact:** reduces shadow-terminator banding on curved vehicle surfaces and cleans up grazing terrain shadow seams.
- Wave-3 path-tracing adaptations credited to [VIPT](https://github.com/noasden/VIPT) 0.4.0 by noasden (GPL-3.0-or-later); builds on 0.17.7's interior GI truth, wet dark clothing balance, moving-NPC shadow stability, and wet-night lamp mist.

## 0.17.7

- **Interior GI truth:** indoor-aware short-range ambient occlusion, improved indoor radiance-cache probe stability (breaking the indoor cell feedback
  darkening loop), and cleaner non-mirror clamping lift sunlit room indirect bounce (+57.7% whole-frame luma on sunlit interiors, +9.3% luma and +15.8%
  warm red bounce in the tiled bathroom, matching 320-frame reference path-traced truth at `0.97–1.05×`) while keeping dark unlit rooms rock-solid black
  with zero ceiling leaks or wall breathing.
- **Wet dark clothing and film balance:** keeps shadowed wet dark leather and cloth rich and dark in daylight (eliminating silvery-blue sky washout) and
  avoids inflating the DLSS Ray Reconstruction specular guide on damp surfaces, while preserving crisp wet eye catchlights and road puddles.
- **Moving-NPC shadow stability:** eliminates cloudy warm/cool shadow blotches and trailing smears on walking and background characters in strong
  sun/shade contrast via distance-aware skin smoothing, damped diffuse clamping, and safer spatial reuse.
- **Wet-night lamp mist and headlight de-trailing:** adds subtle, ray-shadowed dual-lobe Mie scattering around wet-night streetlamps and oncoming
  headlights with zero extra rays, zero indoor or dry-day fog leaks, and crisp de-trailed moving headlights.
- Builds on 0.17.6's rich shadowed dark leather, chromatic curtain bounce, and warm lampshade rim lighting.

## 0.17.6

- **Natural shadowed dark leather and two-layer clothing:** honors velvet sheen and coated clothing top layers on characters with tighter fold
  self-occlusion, eliminating chalky metallic blue-white specular washout on shadowed dark leather while keeping eyes, skin, hair, and wet mirrors
  untouched.
- **Chromatic curtain bounce and safe air-gap translucency:** preserves full RGB cloth transmission tint so sunlit colored curtains cast true colored
  indirect bounce onto nearby walls, while keeping solid architectural walls and ceiling cavities 100% opaque with zero light leaks.
- **Cleaner translucent lampshade rim lighting:** prevents close bulbs from being clipped near lampshade rims for smooth, warm translucent glow.
- Builds on 0.17.5's strand-lit hair, truer sunlit room bounce, crisp fabric weave, and grounded wet-road crevices.

## 0.17.5

- **Strand-lit hair, skin relief, and cleaner hair denoiser guides:** anisotropic hair lighting eliminates the grey streetlamp veil and pale outline seams,
  adds warm backlit translucency and natural strand separation, restores fine skin relief and close character self-shadowing, and skips hair albedo relief
  modulation for cleaner strands under DLSS Ray Reconstruction.
- **Truer sunlit interior color bounce:** lifted RMS radiance-hint range, cut-EMA stability, and finer bounce albedo footprints remove artificial red cast in
  sunlit rooms — closing ~69% of the color gap toward the reference path tracer — and brighten shadowed bathroom corners without affecting dark rooms.
- **Crisper fabric and carpet weave:** tighter geometric-plane relief preservation and ReSTIR reuse retain sofa, pillow, bedding, and carpet micro-weave even
  in shadow folds.
- **Grounded dry and wet vehicle crevices:** depth-bilateral contact shade and wet-road crevice specular occlusion eliminate glowing specular leaks under wet
  tires, axles, and bumpers while keeping open puddles at full brightness and preserving character skin and hair, alongside brighter wet-road headlight fill
  and cleaner road-stud reflections.
- Builds on 0.17.4's tighter vehicle contact AO, firefly-free clearcoat, smooth wet puddles, and sharper glass.

## 0.17.4

- **Tighter contact AO and vehicle grounding:** crisp tire-to-asphalt and under-chassis contact shadows, deeper crevice shade in awnings, window recesses,
  scaffolding, curbs, and street fixtures, `0x04` blocker visibility in lamp and light rays, and ReSTIR contact improvements, verified with zero face or skin
  regressions.
- **Cleaner car clearcoat, wet night puddles, glass, and overcast skies:** eliminated noon clearcoat fireflies and motion crawling dots, smoothed oncoming
  headlight reflections in wet night puddles without HDR flash tiles, NaNs, or soffit orbs, sharpened storefront glass reflections day and night, and smoothed
  overcast sky fill without phantom sun discs.
- Builds on 0.17.3's 27 renderer stability fixes, crisp rain with DLSS Ray Reconstruction, and clean night vehicle reflections.

## 0.17.3

- **Renderer stability, synchronization and memory:** 27 fixes across deferred ray-tracing acceleration structure and overlap-twin teardown, lock-free resource
  publication, precompiled SDR and HDR tone-map shaders, enhanced layout barriers, queue fences, swapchain resize and HDR state handling, Opacity Micromap
  bounds and dynamic frame-retention tracking, stalled file-read and zero-byte read guards, NVIDIA Reflex boost, and DRED diagnostic settings. Verified on our
  test PC across Alt-Tab, live window resizing, heavy rain traffic and indoor/outdoor transitions with no crashes or device removals and lower peak RAM commit.
- **Rain with DLSS Ray Reconstruction:** fixed async DLSS and rain pass overlap and fallback reuse, removing dark-bordered diagonal streak artifacts at night
  while keeping falling rain streaks sharp.
- **Night headlights, wet car paint and emissives:** fixed self-shadowing from angled vehicle headlights on bumpers, balanced Fresnel clearcoat reflections on
  wet and varnished car paint, fixed bright emissive and spark silhouette halos and non-finite `RGBA16F` values, and added partial-fit handling when lamp
  acceleration-structure slots exceed the per-frame budget.

## 0.17.2

- **Wet roads at night:** traffic lights and street lamps are mirrored brighter and with the grain of the wet stones, and no longer as a dim, smooth sheet. They
  still have only about half to three quarters of their right brightness.

## 0.17.1

- **Rain seen from a car:** drops close to the camera are single, clean streaks with soft ends, and no longer ladders of short strokes or lines with a saw edge.
  A streak now takes the wind into account, which blows a drop towards the camera or away from it, and the light of a drop before a lamp is bounded.

## 0.17.0

Released before all of its long tests had ended: its light beside the exact light has not been measured yet. It is about as fast as 0.16.0. Path tracing takes as long
by day, and 0.5 to 0.9 ms a frame more on a rainy night.

- **Wet ground at night** that has just come into view is calmer. In our test scenes its small squares of light are gone, and it is far less too bright after the camera
  has moved backwards.
- **Lamps and signals far down a wet road** keep their reflection on a rainy night: glints of the road close by no longer push them out. Their streaks are still too
  weak.
- **Rain from a car:** a streak lies the way its drop falls, wherever the camera goes. Farther drops are clean streaks instead of ladders of dots. Drops close to
  the camera still look like small ladders.

## 0.16.0

- **Path tracing is on by default**, on Normal, with DLSS on. Whoever chose Off or another level keeps it. The launcher has a table of what the levels do, and F10
  says it too. Where path tracing cannot run, the game keeps its own light and F10 says why.
- **Path tracing beside the exact light:** by day a street is within 1 % of the same picture computed for many seconds. Curtains with the day behind them have
  their colour, no line of light is left where a wall meets the ceiling, and dark bathroom corners are no longer too bright (now somewhat too dark).
- **Wet roads at night:** signs, signals and street lamps stand in them as streaks, a signal that changes colour changes it there at once, and they stay calm while you
  drive. They are still too weak (see Known issues in the README). A lamp is known again when the engine makes its list of lamps anew, so a light that comes on
  leaves no round spots.
- **Rain** falls into the finished picture as whole, soft streaks, and no drop stays on a sign's letters. Fog and rain have the engine's own light and haze with
  path tracing too, also under cover and in what mirrors show.
- **Thin letters on distant signs** no longer flicker in rain at night.
- **Path tracing costs less:** in the same test drives at 2560 x 1440 with DLSS Performance 7.7 ms a frame by day (version 15: 9.1) and 10.2 to 10.6 on a rainy night
  (11.2). All four drives, with path tracing and without, were as fast as with version 15 or faster.
- **First starts:** the engine's watchdog knows when the graphics driver compiles, so a long first picture does not end the game, and work beside the drawing waits
  for its turn instead of going on without it. The launcher says before a slow start how long it takes and that it is normal.
- **The launcher** has a new design, and takes next to no computing power while it is open.

## 0.15.0

NEAT is now based on Hustler: a native Windows program (`native/`) in the place of the compatibility layer. The launcher uses it wherever it is installed, and
the older layer stays available beside it.

- **Path tracing** (off, light, normal, high, max): bounced light, reflections, lamps, sun shadows, glass, water and haze from real rays.
- **Reflections** meet real trees four times as far away and show textures as sharp as the finished picture. Leaves and fences keep their holes in them.
- **Rain** falls, wets the ground and leaves puddles, and the ground stays wet when graphics settings change. By day it is grey daylight, not dusk.
- **Path tracing is there at once:** its programs are compiled before play with the game's. Until now the first minute after turning it on had the game's own
  light, with every version that changed them and again at a larger picture.
- **Pace:** pipelines are compiled before play and kept, and the engine's threads are spread over the processor's cores by their work.
- **Less wear on the drive:** compiled pipelines that are the same are kept once, the files that grow get their room in large pieces, so Windows does not have to
  tidy them up, and what Windows kept of an older version's programs goes when a new version makes it useless. A lower limit for unpacked textures frees the room
  at the next start, and those of files that have changed go.
- **Always Xbox Series X:** the launcher no longer offers Series S as the console, and neither it nor the F10 menu has a preset for it. Profiles, setups and codes
  that said Series S run as Series X and keep all their other settings. For cards with 8 to 10 GB, PC Setup recommends textures one level down in its place.
- **The launcher** has every option of the native program: anisotropic filtering, texture sharpness, trees in mirrors, lamp shadows, first person, HDR grading,
  Ray Reconstruction's model, shadows, steady light, hair, chrome and haze, render scale, game language, controller and mod options, and presets of the
  consoles. Options that did nothing are gone, the Cache page shows what the native program keeps, and an About has the version, the license and the credits.
- **Trophies:** the game's 54 are kept on the PC, with a notice and a chime when you get one. The launcher's Trophies page and a page in the F10 menu show how far
  you are with each.
- **Mods:** the launcher has a Mods page: drop a .zip, a folder or a file on it, set the order, turn single mods off, and read why one cannot load.
- **Farther reflections:** cars and people show in reflections up to about 150 m away, not 75 to 100.
- **Yellow filter:** a setting takes away as much of the game's warm yellow-green tint as you like. It is untouched at 100%.
- **5.1 and 7.1 sound:** a receiver with loudspeakers gets all of its channels. Until now every output was mixed for headphones.
- **Smoother:** textures you are about to see no longer wait behind scenery, and no frame waits for the log, for old memory to go, or for a pipeline the
  graphics driver is stuck with. Upload memory goes back to Windows while you play.
- **The weather** no longer stands still in a session in which a cheat was used, and a PlayStation controller's triggers are free on the map.
- **`neat-launcher.exe --play`** starts the game with the saved settings and without the launcher's window, for a shortcut or Steam. PC Setup no longer says
  that GPU scheduling is off where Windows 11 has it on by default.
- What stands from "Farther reflections" to here came by way of [Tequila](https://github.com/recompdev/tequila) 0.8. The farther reflections, textures sooner on the card and the
  triggers on the map are by Ememas07 there, the yellow filter is from Beer by Beer-XOF, that no frame waits for a stuck pipeline is from Darner by TrustNo1,
  and how the memory of textures is counted is from Fidelity by 808squigg.
- **A driver that crashes on one shader no longer stops the preparation before play:** it goes on by itself, finds the one pipeline and leaves it out until the driver
  changes. The preparation also ends before it takes all of the PC's memory, and goes on from there.
- **Fewer crashes in full places:** two of the game's own lists that end it when they are full have more room.
- **Cards under 10 GB:** cars that stand still keep their reflection in puddles at the lowest ray tracing quality when others are near.
- **Cards that run out of memory recover:** textures that Windows moved out of the graphics card's memory come back once there is room, so the frame rate does, too. This is
  for cards with 8 to 12 GB and has not been measured on one yet. The figures in the corner show how much is outside.
- These four came by way of Tequila 0.8.1. The room for cars is by Ememas07 there, the others are from Darner by TrustNo1.
- **Things missing from rooms:** in some starts all things of one kind stayed out of a room, such as the motel's nightstands, while what lay on them hung in the
  air. The game waited for a file it no longer needed, and now it goes on without it. Where the title keeps its models is from
  [VISE](https://github.com/letilav0/vise) by letilav0 (MIT), how it says that a file is loaded from [whibwhi](https://github.com/excorvus/whibwhi-own) by excorvus
  (GPL-3.0-or-later).
- **The launcher's journal** shows how each session ran, from the game's own log: frame rate, 1% lows, memory, how busy the card was, what was changed since
  the session before and what that brought, with suggestions to apply in one click. The log no longer grows without end.
- **Setups** keep all graphics settings under a name and share them as a short code. A street that the launcher draws shows texture filtering and sharpness
  live, a controller works the whole launcher from the couch, and Home has a bay under the sky of the present hour.
- **The front page** describes the native program. The older layer's page is now `docs/LAYER.md`.

## 0.2.0

Major smoothness, correctness, shader, and launcher update for **NEAT** (`neat.exe` + `neat-launcher.exe`), integrating vetted improvements from `recompdev/tequila` v0.3.0 (many of them originating in `larp-more-better`, GPL-3.0-or-later) with independent multi-pass bug auditing and NEAT's RTX ray-tracing stack preserved intact.

**Upgrade note:** launcher profiles from v0.1.6 carry over, but the shader translator changed, so the shader cache is rebuilt: run **Prepare Shaders** once after upgrading, and **Compile Pipelines** after your first session.

### Frame pacing, Reflex, DLSS FG & input

- **DLSS Frame Generation cap & Reflex fixes:** Fixed DLSS FG output cap clamping when a frame-rate cap is active (including single-snapshot TOCTOU safety and FSR FG guarding), split Reflex origin/submit markers, added an adaptive frame-limiter spin tail (starts at 1.5 ms, then 0.5–2 ms from measured sleep overshoot; `LARP_ADAPTIVE_SPIN`) and frame-limiter phase rebasing after a missed tick (`LARP_FLIP_REBASE`), and cleared stale frame limits when uncapped.
- **DualSense / PlayStation 250 Hz HID fix:** Eliminated 16–32 ms AutoHid button/trigger lag with a dedicated 250 Hz `Ticker`, exact centered `stick_axis(128) = 0.0`, lone-pad deadzone bypass in `Mode::Auto`, and disconnect state reset.
- **F9 Performance HUD improvements:** Added `StallFilter` (skipping `>= 500 ms` stalls, `< 20`-draw loading/menu frames, and 2 s post-stall warm-up from 1% / 0.1% lows) and a dedicated frame-gen multiplier & presented-FPS row while keeping NEAT's `NtQuerySystemInformation` busiest-thread readout.

### Visual correctness, mirrors, flicker & shaders

- **Split-lighting planar/interior mirrors (`#22`, `#125`):** Rebound deferred mirror UAV and flags/blend CBVs (with null & `MAX_GLOBAL_CBV_SLOTS` bounds guards) and snapshotted 4-way A2 `dil` on the Render thread before fan-out.
- **Alias-pool & bindless-slot flicker core:** Added exact-page `poolheap` tile isolation, compute-aware W5A alias-copy Enhanced Barriers, two-phase `slotfree`/`Lingering` retirement, rotating `LackingWatch`, `BUFFER_SEQ` buffer/texture invalidation isolation, and direct `Dispatch` 65,535 TDR clamping.
- **Verified `larp-shader` & HLSL fixes:** Ported 6 verified W2E compiler passes (`LARP_VS_ROOT_PACK`, `LARP_PS_UNIFORM_SKIP` with derivative `83..=86` fences, `LARP_DEAD_CHAN_NARROW`, `LARP_F16_EXPAND`, `LARP_GFX10_IDIOMS`, `LARP_DEDUP_QUAD_LANES`), plus W5D fixes for submerged volume column partitioning (`926c46bab3b86bd6.compute.hlsl` + DXIL), D16 typed buffer load packing, exact normalized channel rounding, rounded point sampling for sun shadow atlas, Wave32 entry-barrier reconvergence (`Reg::Scc` safe) + EXECZ/vote fallback retries, 14 Wave32 whole-wave rules (preserving NEAT `WaveWide` entries), and foliage/terrain derivative-preserving HLSL updates (`prop_foliage_gbuffer.hlsli`, `43fc2af1f70920f1.pixel.hlsl`).
- **Mip bias & defaults:** Set `mip_bias` default to `Mode::Stable` (crisp at native, clean `log2(ratio)` scaling under upscaling), the engine's host-upscaler (DLSS/FSR/XeSS) default scale to Quality (2/3) on Series X as well as Series S when `upscaler_mode` is unset or `default` (new launcher profiles and the Medium/High presets keep Performance; the launcher now shows an unset/`default` Upscaler Mode as Quality to match), `tree_tessellation_enabled` to `When::Start`, and opt-in `LARP_INDIRECT_HEADROOM` (`0` default).

### CPU, memory, streaming & cache speed

- **Lock-free descriptors, parallel watch/shadow & BG pager:** Added Boehm-sound lock-free `ViewSlots` seqlock, parallel `watch`/`shadow` scanning (keeping NEAT's `ownedslab` `stale` flag), bounded background `pager` decommit with RAII drain guard, 64 MiB `wcdemand` LRU, W2D off-lock `xmem` remap + 32 MiB scatter coalescing, and safe `dstorage` prefetch/IO-priority/off-lock inflate cache.
- **Paced mips, RT parallel builds & lower RAM/VRAM footprint:** Added 48 MiB per-drain `mips` upload pacing (`LARP_MIPS_FRAME_BUDGET_MB`) + idle read-pool trimming, a `detile_gpu` scratch pool that grows from 4 to up to 8 arenas while ≥ 4 GiB of VRAM headroom remains (`LARP_GPU_DETILE_SCRATCH_AMPLE`, keeping GPU detile default), RT `prebuild_info` cache + pooled parallel BLAS scratch + `completeness` reporting (keeping NEAT's 64 MiB packed octahedral normal pool), W1D lazy command-allocator reset, `passes.rs` bounded weak table, `dlssfg`/`texevents` lifetime leak fixes, driver-keyed Windows pipeline blobs (`blobs-<vendor>-<device>-<umd>` with automatic old-driver pruning + `cache_space` accounting), pressure-gated DXCache trimming + post-startup trim, `LARP_QUAD_PREWARM=masked` default, `LARP_IN_WORLD_WORKERS_WIDE`, 3 GiB VRAM floor on extra PSO retention, and `heaps.rs` card-heap prefill + idle reaper (preserving `UPLOAD_LIMIT = 8`).
- **Faster `prepare-shaders`:** Parallel ordered file discovery (`read_ordered`), streaming `CacheKey::for_version_parts`, and per-bucket cache-dir creation while keeping NEAT's `cache_space` budget pruning and standalone `prepare-pipelines`.
- **Audio & scheduling defaults:** XMA decoder threads now run at `THREAD_PRIORITY_HIGHEST` instead of `TIME_CRITICAL` by default (`LARP_XMA_PRIORITY=time_critical|highest|above_normal|normal`; `LARP_AUDIO_PRIORITY=0` still disables the boost), and parallel RT acceleration-structure builds (`LARP_RT_PARALLEL`) and D3D12 residency priorities (`LARP_RESIDENCY_PRIORITY`) are on by default (`=0` turns either off).

### Launcher parity

- **Prepare Shaders now defaults to Fast (shaders only):** v0.1.6 always compiled a pipeline for every shader as well; profiles carried over from v0.1.6 also get Fast. Pick `Full` under Advanced → Shader Preparation Mode (or run `neat.exe prepare-shaders "<game-folder>" --pipelines`) for the old behaviour.
- **Controls & runtimes:** Added `Shader Preparation Mode` (`Fast` / `Balanced` / `Full`), a named `Texture Mip Bias` list (`Stable` / `Auto` / `Auto · Soft` / `Off`; an existing numeric bias is kept and shown as Custom, but new numeric values can no longer be typed in), `Texture Memory Policy` (`Default` / `VRAM Headroom` / `Full`), `Quad Mask Prewarming` (`Masked` / `Mesh + Masked` / `Off`), experimental DLSS 5 Neural Rendering (`dlss-nr` / `dlss-nr-compat`) with reparse-point & directory-isolation guards, and recursive symlink-safe `shader-replace/nvidia-od/` pruning in the updater.

## 0.1.6

First public release of **NEAT** (`neat.exe` + `neat-launcher.exe`), built on VODKA v0.7.6 and Whiskey.

### RTX ray tracing reimplementation, raw shadows & visual fixes

- **Reimplemented ray tracing for NVIDIA RTX hardware:** Replaced console-style non-opaque per-triangle shader callback walks across 18 RT shaders (V-buffer, gather, and screen-probe programs) with two opaque hardware `RayQuery` traversals on RTX RT cores (`facing_walk.hlsli`, with exact fallback for two-sided surfaces and boundary ties), and reimplemented the RT geometric normal pool (`u254`) across `rt.rs` and all 6 `RaytraceVBuffer_*` shaders using packed 16-bit octahedral unit normals (`4 B/tri` vs `36 B/tri` raw vertices, cutting the default pool **9× from `512 MiB` to `64 MiB`**, 1-dword unpack, `-3,288` HLSL lines).
- **Raw shadows straight into DLSS Ray Reconstruction (`-12` passes/frame):** Compact, hand-written RTX Wave32 raw sun (`~23 KB`) and lamp (`~27 KB`) `RayQuery` traces replace the 260–350 KB console-translated traces and skip 5 sun + 7 unpacked lamp blur/dilate passes while RR is active, with zero-restart live fallback when toggling RR or switching to FSR/XeSS.
- **Foliage, skin & moving-shadow fidelity:** Per-triangle vertex-UV alpha-tested leaf sun shadows on Near Shadow TLAS (`0xE5`) and Far TLAS (`0xA0`), Cranley-Patterson Sobol16 single-slice STBN with 16-spp skin penumbrae and skin/SSS-only bilateral sun pre-filter before pre-RR SSSS (`001cc92`), 8-spp moving/glossy sun edges, 4-spp lamp penumbrae, and removal of dark-tile ramp ghosting and silhouette halos.
- **Reflection, RR & barrier stability fixes:** Fixed RR/SR shadow flashing caused by stale cross-list `layout_of_now` G-buffer rejections (`c551434`), fixed 8×8 reflection squares by flushing queued barriers before indirect clamp dispatches (`f4a371c`), stopped zeroing non-discard `UNDEFINED->UAV` transitions while syncing `around_copy` (`7fb9fc1`), hardened RR material specular/layout guides and poolheap live-switch isolation (`0b50429`), and fixed DXC `#9221` wave ballots, Wave32 hair/tiling/volumetric siblings, Ultra `TemporalResolve1` LDS caches, and `NaN -> 9.22e18` firefly finiteness bounds (`c460325`–`326e4a7`).
- **Configurable Ultra GI reflection range:** Choose `Medium` (`0.75–1.0`), `Wide` (`0.90–1.0`), `Max` (`0.95–1.0`), or a custom range directly from the launcher (`LARP_GI_ULTRA_RANGE`).

### CPU, frame pacing & streaming

- **Full VODKA v0.7.6 foundation (zero shader cache rebuild from VODKA v0.7.2+ / Whiskey):** PIX-driven CPU prep & frame-pacing overhaul (bounded async logger, 256 KiB staging, pooled queries, batched GPU detile, coalesced `CopyBatch` with narrow per-resource tile fences, deferred command-list close, 64-set MRU `PromotedStageCache`, startup NVIDIA DXCache warm-mapping), driving texture streaming fix (`#1896`), subrender lighting/P11 split fixes (`#2784`), SMT/hybrid audio placement (`#416`), high-ASLR ultrawide (`#2830`), and idle DLSS SR release on `<= 10 GiB` GPUs.
- **Multithreaded topology & PCIe delivery:** Topology-aware CCD split (`LARP_CORES=split`), ordered async submit-ahead (`larp-submit-ahead`), direct ReBAR VRAM upload heap (`LARP_HEAP_DIRECT`), and opt-in `LARP_QUAD_PREWARM` and `LARP_TEXTURE_POLICY`.

### Launcher, HDR & diagnostics

- **Live HDR calibration & overlays:** Live HDR peak brightness (`400–4000 nits`), black level, brightness, and HUD paper white (`80–500 nits`) inside the 4-tab **F10** menu (`Picture`, `HDR & FX`, `Untested`, `Controls`), **F9** FPS/limiter overlay, and **F11** Auto Perf Alerts.
- **NEAT launcher (`neat-launcher.exe`):** 1-click Series X `Medium` / `High` / `Ultra` presets, 81-setting **Quality** tab with real `Console default (<value>)` readouts, separate offline **Prepare Shaders** & RAM-scaled **Compile Pipelines** (`512 MiB/worker`), **12 GiB** default cache cap & auto-pruning, **Close Launcher on Play**, exact DXGI device-removal HRESULT reporting, verified GitHub HTTPS `SHA256SUMS.txt` updater, and 1-click runtime installer.

---

*Earlier entries below are inherited from upstream Whiskey.*

## 0.1.2

- Fixed flickering and color-stippling artifacts on glossy store doors, metal frames, and reflective surfaces under DLSS/tiled aliasing (`AliasPolicy` `R11G11B10_FLOAT` isolation on both placed and tiled alias pools, `ACCESS_COMMON` barrier preservation, DLSS bias mask, and full-res reflection temporal resolve updates from VODKA v0.7.1).
- Fixed neon green and orange-red colorful edge fringes at night along shorelines, islands, docks, and water (`CS_TemporalResolve2_Water` guards + zero-clearing discarded pooled `R11G11B10_FLOAT` RT/UAV targets, PR #1596).
- Improved open-world, shoreline, close-up, and driving smoothness by prewarming 23 verified first-visit G-buffer and shoreline/street/evening pipelines by default, reusing freed VRAM slab ranges for small buffer copies (PR #1441), running `CS_GenerateShadowMasks*` bodies wave-local on NVIDIA Wave32 (PR #1850), and padding fed graphics/window alias heaps by 128 KiB for low `element=12` typed SRVs (PR #302).
- Updated the engine foundation to VODKA v0.7.1 while preserving Whiskey's native promoted shader ABI, Ada compiler optimizations, Bourbon launcher, isolated settings, and signed GitHub Releases updater.

## 0.1.1

- Fixed flickering black squares on sunlit railings, docks and foliage by preserving the shadow flags for each tile.
- Updated the engine to the VODKA v0.7.0 foundation while retaining Whiskey’s launcher and signed updates.
- Kept translated shaders available on disk write failures, corrected masked pipeline fallback and expanded pipeline preloading.
- Added a link to [Spotify Radio v2.0.1](https://github.com/alexguale0508/LARP-SpotifyRadio/releases/tag/v2.0.1) in PC Setup. This optional add-on is distributed separately.

## 0.1.0

- Verify new releases against the publisher key and archive checksum before installation.
- First Whiskey preview for Windows x64 with the Bourbon launcher and @frizzynero creator credit.
- Includes the native UHD lighting dispatch correction, shader replacement set and hardware ray tracing support from the playtested renderer.
- The release ships source and a separate archive of performance research. Frame drops in gunfights and texture flicker near trees remain open.

Earlier version numbers belong to the upstream project. See the historical changelog in the research archive.
