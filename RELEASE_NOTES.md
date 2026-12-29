# NEAT v0.17.4 · Version 17.4: tighter vehicle contact AO, firefly-free clearcoat, smooth wet puddles, and sharper glass

A release on top of [version 17.3](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.17.3), whose notes say what else is new. If something goes wrong, [version 17.3](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.17.3) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Tighter contact AO and vehicle grounding:** crisp tire-to-asphalt and under-chassis contact shadows, deeper crevice shade in awnings, window recesses, scaffolding, curbs, and street fixtures, plus `0x04` blocker visibility in lamp/light rays and ReSTIR contact improvements — verified with zero face/skin regressions.
- **Cleaner car clearcoat, wet night puddles, glass, and overcast skies:** eliminated noon clearcoat fireflies and motion crawling dots, smoothed oncoming headlight reflections in wet night puddles without HDR flash tiles, NaNs, or soffit orbs, sharper storefront glass reflections day and night, and smoother overcast sky fill without phantom sun discs.
- Builds on [version 17.3](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.17.3)'s 27 renderer stability fixes, crisp rain with DLSS Ray Reconstruction, and clean night vehicle reflections.

Verified on our RTX 5080 Laptop test PC with clean captures across day, night, wet roads, overcast skies, and camera motion with no crashes.

## Install

1. Extract `neat-win64.zip` into a writable folder **outside** your game folder.
2. Start `neat-launcher.exe`, choose your game folder, and click **Install Missing**.
3. Click **Play**. NEAT first builds its program and shaders from your copy, which takes a few minutes.

**The first session is slow and stutters** on a new installation, because pipelines are compiled as they appear. The screen stays black, with a loading circle that can stand still: about four minutes on our test PC with 16 processor cores, longer with fewer. That is the compiler at work, so let it finish. Path tracing is on as soon as the world is there. The second start compiles everything before play: allow 10 to 15 minutes with 16 processor cores and more with fewer. After that, starts are quick.

**You need** Windows 11 24H2 or newer, a processor with AVX2, 16 GB of RAM, an NVIDIA RTX card with a current driver and Resizable BAR on, about 20 GB of free storage for shaders, and a page file under Windows' control with room to grow.

**Updating:** the launcher offers this version by itself, and your settings and saves stay. If you come from version 16 or older, the first start compiles the changed programs of path tracing once: expect a few minutes. If you come from v0.2.0, a banner then says that NEAT's native program is missing: click **Install again & Restart** once.

## Known issues

- Wet roads at night are too dark with path tracing: the wide shine of headlights is mostly missing, and the streaks of lamps and signals are too weak.
- Wet ground at night can be too bright for a moment when the camera stops after moving fast.
- While you drive through rain, a single drop right in front of the camera can still look like a small ladder. We have seen this once.
- Skin looks too smooth from close by, hair in the shade is too dark, and bathrooms lack some red light.
- NEAT has only been tested on a card with 16 GB. Path tracing takes 646 MiB of graphics memory (1,364 MiB at higher render sizes), so on a card with 8 to 10 GB, try it off if textures stay blurry or the game slows down.
- HDR has not been checked on an HDR display.

## About the download

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/v0.17.4). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
