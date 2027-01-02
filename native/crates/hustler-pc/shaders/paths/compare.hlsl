// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Full-Path-Tracing | https://git.gtahub.st/clemthohere/NEAT-Full-Path-Tracing
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// Builds on path.hlsl / trace.hlsl from VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
//
// Compares the rays' world against the picture (`set path_compare on`, PHOTOREALISM_PLAN.md Point 0 step 2).
// One primary ray goes through the middle of each non-sky pixel. For each material number (0..511, plus 512 for misses)
// it accumulates into `dump` (u3, 513 * 32 bytes = 16,416 bytes):
//   +0  pixels      total pixels hitting this material (or missing into slot 512)
//   +4  missing     pixels with nothing in the rays' world within 3 cm of the picture's depth
//   +8  matched     pixels with a ray hit within 3 cm of the picture's depth
//   +12 colour_err  sum of length(rayAlbedo - picAlbedo) * 256 over matched pixels
//   +16 normal_err  sum of (1 - saturate(dot(rayN, picN))) * 256 over matched pixels
//   +20 metal_err   sum of abs(rayMetal - picMetal) * 256 over matched pixels
//   +24 rough_err   sum of abs(rayRough - picRough) * 256 over matched pixels
//   +28 flags       bit 0: has colour rule (ruleOf(mat) != 0); bit 1: has finish rule (gFinished)
#define FACTS
#include "path.hlsl"

#define COMPARE_MISS 512u
#define COMPARE_STRIDE 32u
#define COMPARE_TOL 0.03

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void compare(uint3 id : SV_DispatchThreadID)
{
    header();
    if (any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x;
    uint4 g = world.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    if (!(z > 0.0 && z < FAR_FADE)) return;

    float3 vr = viewRay(id.xy);
    float vrLen = length(vr);
    if (!(vrLen > 1e-6)) return;
    float3 d = vr / vrLen;
    float picDist = z * vrLen;

    gSees = LIGHT_SEES | MIRROR_SEES;
    gSeed = hash32(index + 0x434f4d50u) ^ hash32(gTick >> 10u);
    gDiceTick = gTick;
    gDimension = 0u;

    Hit h = intersect(0.0, d, 0.01, min(picDist + 1.0, reach));
    uint unused;
    if (h.kind == 0u)
    {
        uint base = COMPARE_MISS * COMPARE_STRIDE;
        dump.InterlockedAdd(base + 0u, 1u, unused);
        dump.InterlockedAdd(base + 4u, 1u, unused);
        return;
    }

    gAsks = true;
    uint what = 0u;
    float3 rayCol = albedo(h, max(h.t * 0.002, 0.001), what);
    uint mat = min(gHead >> 22, 511u);
    uint base = mat * COMPARE_STRIDE;
    dump.InterlockedAdd(base + 0u, 1u, unused);

    bool within = abs(h.t - picDist) <= COMPARE_TOL;
    if (!within)
    {
        dump.InterlockedAdd(base + 4u, 1u, unused);
    }
    else
    {
        float3 picN = unpackNormal(g.y);
        float picRough = float(g.z & 127u) / 127.0;
        uint packed = world.Load(OFF_THRU + index * 4u);
        float3 picCol = float3(packed & 255u, (packed >> 8) & 255u, (packed >> 16) & 255u) / 255.0;
        picCol *= picCol;
        float picMetal = float(packed >> 24) / 255.0;

        float3 rayN = rounded(h, d);
        float rayMetal = gFinished ? gFinish.x : 0.0;
        float rayRough = gFinished ? gFinish.y : 0.75;

        uint colErr = uint(round(min(length(rayCol - picCol), 4.0) * 256.0));
        uint normErr = uint(round(saturate(1.0 - dot(rayN, picN)) * 256.0));
        uint metErr = uint(round(abs(rayMetal - picMetal) * 256.0));
        uint rghErr = uint(round(abs(rayRough - picRough) * 256.0));

        dump.InterlockedAdd(base + 8u, 1u, unused);
        dump.InterlockedAdd(base + 12u, colErr, unused);
        dump.InterlockedAdd(base + 16u, normErr, unused);
        dump.InterlockedAdd(base + 20u, metErr, unused);
        dump.InterlockedAdd(base + 24u, rghErr, unused);
    }

    uint fl = (ruleOf(mat) != 0u ? 1u : 0u) | (gFinished ? 2u : 0u);
    if (fl != 0u) dump.InterlockedOr(base + 28u, fl, unused);
}
