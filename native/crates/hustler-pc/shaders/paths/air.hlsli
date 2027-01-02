// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//
// The title's haze on one way, by what "theirHaze" (theirs.hlsl) wrote down of it in this frame or a few before: for light ("airOn", trace.hlsl) and for the sky that
// mirrors see ("skyFine", lamps.hlsl).

bool airThere(uint tick)
{
    uint2 said = facts.Load2(OFF_THEIRS);
    return said.y == 1u && tick - said.x <= 8u;
}
// What is left of the light from the end of a way of "away" metres from "at" (in the world), or from the sky ("up"), and what the haze sends on of its own. (Two steps,
// 200 m and all behind that, each by what is in the air half way.)
void airWay(float3 at, float3 d, float away, bool up, out float3 left, out float3 own)
{
    left = 1.0; own = 0.0;
    float4 ends = asfloat(facts.Load4(OFF_THEIRS + 16u)), ball = asfloat(facts.Load4(OFF_THEIRS + 32u));
    float3 sun = asfloat(facts.Load3(OFF_THEIRS + 80u));
    float far = up ? ball.z : away;
    // (Heights above the ball's face, without the difference of two large numbers.)
    float3 v = float3(at.xy - ball.xy, at.z + ends.z);
    float round_ = dot(v.xy, v.xy), h = at.z + round_ / (length(v) + v.z), b = dot(v, d), c = h * (h + 2.0 * ends.z);
    float2 over = float2(h - ends.x, h - ends.y) * (h + ends.xy + 2.0 * ends.z), root = b * b - over;
    root = float2(root.x > 0.0 ? sqrt(root.x) : 0.0, root.y > 0.0 ? sqrt(root.y) : 0.0);
    float2 leaves = b > 0.0 ? -over / max(b + root, 1e-6) : root - b; // where the way gets out of either
    if (up && d.z < 0.0) far = max((ball.w - at.z) / d.z, 1e-4);
    if (b * b < over.y) leaves.y = 0.0;
    float end = min(leaves.x, far);
    if (h >= ends.x || !(end > 0.0)) return;
    float first = min(ends.w, min(end, max(leaves.y, 0.0))), faces = clamp(dot(d, sun), -1.0, 1.0);
    float2 long_ = float2(min(max(first / max(1.0, round(0.005 * first)), 1e-6), max(first, 0.01)), min(end - 200.0, max(first - 200.0, 0.01)));
    float2 mid = min(float2(0.0, 200.0) + 0.5 * long_, first);
    [unroll] for (uint i = 0u; i < 2u; i++)
    {
        if (!(long_[i] > 0.0)) break;
        float away2 = c + mid[i] * (2.0 * b + mid[i]), its = away2 / (sqrt(max(away2 + ends.z * ends.z, 0.0)) + ends.z);
        float place = sqrt(saturate(its / ends.x)) * float(THEIR_HEIGHTS - 1u), part = min(floor(place), float(THEIR_HEIGHTS - 2u));
        uint row = OFF_THEIRS + 256u + (i * THEIR_HEIGHTS + uint(part)) * 48u;
        float4 takes = lerp(asfloat(world.Load4(row)), asfloat(world.Load4(row + 48u)), place - part);
        float3 bySun = lerp(asfloat(world.Load3(row + 16u)), asfloat(world.Load3(row + 64u)), place - part);
        float3 byAll = lerp(asfloat(world.Load3(row + 32u)), asfloat(world.Load3(row + 80u)), place - part);
        float g = takes.w, wide = max(1.0 + g * g - 2.0 * g * faces, 1e-4);
        float phase = 0.0795775 * (1.0 - g * g) / (wide * sqrt(wide));
#ifdef FOG_AGAIN
        if (FOG_AGAIN) phase = miePhase(faces, g, mieDropletSize(lum(takes.rgb) * 1000.0, 0.0));
#endif
        float3 lets = exp(-long_[i] * takes.rgb);
        own += left * (1.0 - lets) * (bySun * phase + byAll) / max(takes.rgb, 1e-6);
        left *= lets;
    }
    if (!all(isfinite(left + own))) { left = 1.0; own = 0.0; }
}
