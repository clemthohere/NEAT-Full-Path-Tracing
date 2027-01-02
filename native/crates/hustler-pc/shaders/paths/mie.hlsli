// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//
// Approximate Mie droplet phase function for haze, mist and rain, written anew from:
//   Johannes Jendersie and Eugene d'Eon (2023), "An Approximate Mie Scattering Function for Fog and Cloud Rendering"
//   (SIGGRAPH 2023 Talks), blending Henyey-Greenstein (forward diffraction peak) with Draine (2003) (bulk & side/back scatter).
//
// Properties guaranteed for every droplet diameter d >= 5 um and every target mean asymmetry gTarget in [0, 0.90]:
//  - Exact unit normalization over the sphere: integral_{S^2} miePhase(c, gTarget, d) dOmega == 1.
//  - Exact mean cosine matching the engine's forward() anisotropy: <cos theta> == gTarget, so weather brightness stays invariant.
//  - Smoothly bounded forward peak as cos theta -> 1.0 (gHg <= 0.915 -> peak <= ~22.0), keeping pre-tonemap linear HDR halos
//    clean under T11 RenoDX.4 PhotopicDRT (b13 space50) and SDR pass-through (format 28).

#ifndef NEAT_MIE_HLSLI
#define NEAT_MIE_HLSLI

static const float MIE_INV_4PI = 0.0795774715;
static const float MIE_HDR_FLOOR = 0.085; // keeps (1 - gHg) >= 0.085 -> peak <= ~22.0 for T11 HDR halo safety

// Maps local extinction per km and wet-air aerosol strength to an effective water droplet diameter (microns):
//   dry haze ~ 5 um, mist/fog ~ 5..12 um, rain/wet mist ~ 12..25 um.
float mieDropletSize(float extinctionKm, float wetFactor)
{
    float d = lerp(5.0, 12.0, smoothstep(0.15, 0.80, max(extinctionKm, 0.0)));
    return lerp(d, 25.0, saturate(wetFactor));
}

// Henyey-Greenstein (1941) phase function, normalized over the sphere.
float mieHg(float c, float g)
{
    float denom = max(1.0 + g * g - 2.0 * g * c, 1e-5);
    float r = rsqrt(denom);
    return MIE_INV_4PI * (1.0 - g * g) * (r * r * r);
}

// Draine (2003) phase function, normalized over the sphere (Jendersie & d'Eon 2023 Eq. 2).
float mieDraine(float c, float g, float alpha)
{
    return mieHg(c, g) * (1.0 + alpha * c * c) / (1.0 + alpha * (1.0 + 2.0 * g * g) * (1.0 / 3.0));
}

// Exact first moment <cos theta> of the Draine phase function.
float mieDraineMean(float g, float alpha)
{
    float num = 1.0 + alpha * (3.0 + 2.0 * g * g) * 0.2;
    float den = 1.0 + alpha * (1.0 + 2.0 * g * g) * (1.0 / 3.0);
    return g * (num / max(den, 1e-6));
}

// Jendersie & d'Eon (2023) Eq. 4-7 HG + Draine Mie blend, mean-matched to gTarget and HDR-bounded as c -> 1.0.
float miePhase(float c, float gTarget, float dropletUm)
{
    c = clamp(c, -1.0, 1.0);
    float gt = clamp(gTarget, 0.0, 0.90);
    if (!(gt > 1e-4)) return MIE_INV_4PI;
    float d = max(dropletUm, 5.0);
    float gHgRaw = exp(-0.0990567 / (d - 1.67154));
    float oneMinus = 1.0 - gHgRaw;
    float gHg = max(1.0 - sqrt(oneMinus * oneMinus + MIE_HDR_FLOOR * MIE_HDR_FLOOR), gt);
    float gD = exp(-2.20679 / (d + 3.91029) - 0.428934);
    float alpha = exp(3.62489 - 8.29288 / (d + 5.52825));
    float wD = exp(-0.599085 / (d - 0.641583) - 0.665888);
    float meanD = mieDraineMean(gD, alpha);
    float meanRaw = (1.0 - wD) * gHg + wD * meanD;
    float pHg = mieHg(c, gHg);
    float pD = mieDraine(c, gD, alpha);
    if (gt <= meanRaw)
    {
        float beta = gt / max(meanRaw, 1e-6);
        float pRaw = (1.0 - wD) * pHg + wD * pD;
        return beta * pRaw + (1.0 - beta) * MIE_INV_4PI;
    }
    float wAdj = clamp((gHg - gt) / max(gHg - meanD, 1e-6), 0.0, wD);
    return (1.0 - wAdj) * pHg + wAdj * pD;
}

#endif
