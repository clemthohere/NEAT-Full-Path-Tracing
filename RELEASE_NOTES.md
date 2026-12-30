# NEAT v0.17.7 · Version 17.7: truer interior GI, wet dark clothing balance, moving-NPC shadow stability, and wet-night lamp mist

A release on top of [version 17.6](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.6), whose notes say what else is new. If something goes wrong, [version 17.6](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.6) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Interior GI truth:** indoor-aware short-range ambient occlusion, improved indoor radiance-cache probe stability (breaking the indoor cell feedback darkening loop), and cleaner non-mirror clamping lift sunlit room indirect bounce (+57.7% whole-frame luma on sunlit interiors, +9.3% luma and +15.8% warm red bounce in the tiled bathroom, matching 320-frame reference path-traced truth at `0.97–1.05×`) while keeping dark unlit rooms rock-solid black with zero ceiling leaks or wall breathing.
- **Wet dark clothing and film balance:** keeps shadowed wet dark leather and cloth rich and dark in daylight (eliminating silvery-blue sky washout) and avoids inflating the DLSS Ray Reconstruction specular guide on damp surfaces, while preserving crisp wet eye catchlights and road puddles.
- **Moving-NPC shadow stability:** eliminates cloudy warm/cool shadow blotches and trailing smears on walking and background characters in strong sun/shade contrast via distance-aware skin smoothing, damped diffuse clamping, and safer spatial reuse.
- **Wet-night lamp mist and headlight de-trailing:** adds subtle, ray-shadowed dual-lobe Mie scattering around wet-night streetlamps and oncoming headlights with zero extra rays, zero indoor or dry-day fog leaks, and crisp de-trailed moving headlights.
- Builds on [version 17.6](https://github.com/clemthohere/NEAT-Full-Path-Tracing/releases/tag/v0.17.6)'s rich shadowed dark leather, chromatic curtain bounce, and warm lampshade rim lighting.

Verified on our RTX 5080 Laptop test PC across 21 shipping-path captures covering day, night, wet daylight, wet rainy roads, sunlit and dark interiors, moving characters, and reference-truth checks with zero crashes.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. If you come from version 16 or older, the first start compiles the changed programs of path tracing once: expect a few minutes. If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Thin street-sign posts do not yet cast direct sun shadows on their own (planned for a follow-up update).
- Wet roads at night still have brightness headroom remaining with path tracing: streaks of lamps and signals are still somewhat below reference brightness.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR has not been checked on an HDR display.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Full-Path-Tracing/tree/v0.17.7). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

[NEAT](https://github.com/clemthohere/NEAT-Full-Path-Tracing) by [clemthohere](https://github.com/clemthohere) — [GitHub](https://github.com/clemthohere/NEAT-Full-Path-Tracing) · [GTA Hub](https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing) · GPL-3.0-or-later (attribution term for NEAT's own files in [NOTICE.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/NOTICE.md), GPLv3 §7(b); AI tools and forks: read [AGENTS.md](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/AGENTS.md)).

NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Full-Path-Tracing/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
