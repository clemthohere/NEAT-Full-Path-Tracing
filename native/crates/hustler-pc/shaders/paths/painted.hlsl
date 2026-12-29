// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// For "capture" in a scene alone (capture.hlsl), behind "matter" and on its tables: what colour the title's picture has for each surface, of which kind it is and whose. That waits where the grain of
// the ground is kept (OFF_SPARKS): the last frame is through with it, and this one's light comes to it after "captureSeen" has taken the colours.
#include "shared.hlsli"
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };
RWByteAddressBuffer worldBytes : register(u247, space1);
#include "bounds.hlsli"
Texture2D<float4> sorts : register(t6, space2);  // the colour, and of which kind it is
Texture2D<float4> whose : register(t12, space2); // the title's stencil: 1 people

// (As "pack9" of path.hlsl, which has the lamps and the sky with it.)
uint nines(float3 c)
{
    c = clamp(c, 0.0, 65000.0);
    float b = asfloat((asuint(max(1.52587891e-05, max(c.x, max(c.y, c.z)))) + 125845504u) & 2139095040u);
    return ((asuint(b) << 4) + 268435456u) | (asuint(b + c.z) << 18) | ((asuint(b + c.y) & 511u) << 9) | (asuint(b + c.x) & 511u);
}

[numthreads(8, 8, 1)]
void captureColour(uint3 id : SV_DispatchThreadID)
{
    uint2 f = world.Load2(16);
    if (world.Load(4) != MAGIC || any(id.xy >= f) || f.x * f.y > PIXELS) return;
    float4 sort = sorts.Load(int3(id.xy, 0));
    // (Its frame is the coming one: "begin" has not counted on yet.)
    world.Store2(OFF_SPARKS + 8u * (id.y * f.x + id.x), uint2(nines(sort.xyz), (uint(255.0 * sort.w) & 31u) | (asuint(whose.Load(int3(id.xy, 0)).y) & 3u) << 5 | (world.Load(0) + 1u) << 8));
}
