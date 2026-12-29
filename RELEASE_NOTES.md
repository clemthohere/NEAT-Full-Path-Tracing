# NEAT v0.17.3 · Version 17.3: renderer stability, crisp rain with DLSS-RR, and clean night vehicle reflections

A release on top of [version 17.2](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.17.2), whose notes say what else is new. If something goes wrong, [version 17.2](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/releases/tag/v0.17.2) stays available.

**NVIDIA RTX only.** Bring your own legally obtained game files: none are included here.

## What is better

- **Renderer stability, synchronization and memory:** 27 fixes across deferred ray-tracing acceleration structure and overlap-twin teardown, lock-free resource publication, precompiled SDR and HDR tone-map shaders, enhanced layout barriers, queue fences, swapchain resize and HDR state handling, Opacity Micromap bounds and dynamic frame-retention tracking, stalled file-read and zero-byte read guards, NVIDIA Reflex boost, and DRED diagnostic settings.
- **Crisper rain with DLSS Ray Reconstruction:** fixed async DLSS and rain pass overlap and fallback reuse, removing dark-bordered diagonal streak artifacts at night while keeping falling rain streaks sharp.
- **Cleaner night headlights, wet car paint and emissives:** fixed self-shadowing from angled vehicle headlights on bumpers, balanced Fresnel clearcoat reflections on wet and varnished car paint, fixed bright emissive and spark silhouette halos and non-finite `RGBA16F` values, and added partial-fit handling when lamp slots exceed the per-frame budget.

Verified on our RTX 5080 Laptop test PC across Alt-Tab, live window resizing, heavy rain traffic and indoor/outdoor transitions with no crashes or device removals and lower peak RAM commit.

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

GitHub built these files from the [public source](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/tree/v0.17.3). They are not signed, so Windows may warn you. Compare the ZIP with `SHA256SUMS.txt` if you want to be sure.

NEAT stands on the work of Hustler, VODKA, larp, VIPT, Tequila, larp-more-better, Darner, VISE, whibwhi, Beer, Fidelity and Whiskey. See [License and credits](https://github.com/clemthohere/NEAT-Xbox-compatibility-layer/blob/hustler-NEAT-path-tracing/README.md#license-and-credits).
