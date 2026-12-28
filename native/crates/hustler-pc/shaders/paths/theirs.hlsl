// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//
// The haze the title lays over the light that comes to a place from the sky and from walls far off, for ours ("aired", trace.hlsl). What is in the air, and how it
// shines, depends on the height above the ground alone, but for clouds, fog in hollows and drifts of it: those are as they are at the camera. So what the rule needs
// is worked out once a frame for 64 heights, and each way of light looks two of them up, as the title goes such a way in two steps. Runs on the tables of
// CS_IrradianceCache_Shade (a53a7977fe762268), which has the same haze.
#include "shared.hlsli"

cbuffer UserData : register(b0, space0) { uint4 ud[3]; };
cbuffer CbAir : register(b129, space1) { float4 air[184]; };
cbuffer CbCloud : register(b130, space1) { float4 cloud[36]; };
cbuffer CbClear : register(b132, space1) { float4 clear_[15]; };
cbuffer CbView : register(b134, space1) { float4 view_[13]; };
ByteAddressBuffer expBuf : register(t128, space1);
ByteAddressBuffer placeBuf : register(t129, space1);
ByteAddressBuffer envBuf : register(t130, space1);
ByteAddressBuffer frameBuf : register(t2, space2);
Texture2D<float4> airLut : register(t17, space2);
Texture2D<float4> cloudMap : register(t20, space2);
Texture1D<float4> sunLut : register(t21, space2);
Texture2D<float4> hollows : register(t23, space2);
Texture2DArray<float4> skyHigh : register(t24, space2);
Texture2D<float4> drifts : register(t25, space2);
Texture2DArray<float4> skyLow : register(t26, space2);
SamplerState linearClamp : register(s2, space0);
RWByteAddressBuffer world : register(u247, space1);

uint bias(uint at) { return (ud[2].y >> at) & 12u; }
float exposed(uint at) { return asfloat(expBuf.Load(at + ((ud[2].y & 3u) << 2))); }
float placeOf(uint at) { return asfloat(placeBuf.Load(at + bias(0u))); }
float frameOf(uint at) { return asfloat(frameBuf.Load(at + bias(24u))); }
float cube(float v) { return v * v * v; }

// How much of the sun the clouds let through at the camera.
float clouds()
{
    float4 q = float4(0.0, 0.0, 0.0, 1.0);
    float2 uv = float2(dot(cloud[33], q), dot(cloud[34], q)), side = abs(uv * 2.0 - 1.0);
    float rim = max(side.x, side.y);
    if (rim > 1.0) return air[68].z;
    float3 t = cloudMap.SampleLevel(linearClamp, uv, 1.0).xyz;
    float through = saturate(exp(-min(t.z, max(0.0, t.y * dot(cloud[35], q) - t.x))) + air[68].y);
    return lerp(through, air[68].z, saturate(10.0 * (rim - 0.9)));
}

[numthreads(THEIR_HEIGHTS, 1, 1)]
void theirHaze(uint3 id : SV_DispatchThreadID)
{
    // (The camera's place; the rule counts heights from a ball's face, as large as the earth's.)
    float3 eye = -view_[12].xyz;
    float part = float(id.x) / float(THEIR_HEIGHTS - 1u), high = air[62].x, h = high * part * part, radius = air[145].z;
    float from = id.y ? saturate(clear_[14].x * 200.0) : 0.0, through = clouds();

    // The air itself: what it sends on, what of the light was sent on before, what it takes.
    float a = clear_[11].z, v = clear_[11].w * (a - from);
    float bend = id.y ? saturate(a > from ? a * from / (v + from) : (1.0 - a) * (from - 1.0) / ((1.0 - from) - v) + 1.0) : 0.0;
    float thick = lerp(clear_[12].x, clear_[12].y, saturate((h + radius) * clear_[14].y + clear_[14].z)) * ((clear_[11].y - 1.0) * bend + 1.0);
    float up = sqrt(saturate(0.00025 * h));
    float3 sends = airLut.SampleLevel(linearClamp, float2(up, 0.375), 0.0).rgb * thick;
    float3 sent = airLut.SampleLevel(linearClamp, float2(up, 0.125), 0.0).rgb * thick;
    float3 takes = airLut.SampleLevel(linearClamp, float2(up, 0.625), 0.0).rgb * thick;

    // Fog by its height, in hollows, in drifts.
    float level = air[66].z * cube(saturate(1.0 - (h - air[66].x) * air[66].y)) + air[67].z * cube(saturate(1.0 - (h - air[67].x) * air[67].y));
    float low = 0.0, drift = 0.0;
    float2 uv = float2(air[33].x * eye.x + air[34].x, 1.0 - air[34].y - air[33].y * eye.y);
    if (h < placeOf(1756u) && all(uv == saturate(uv)))
    {
        float3 its = hollows.SampleLevel(linearClamp, uv, 0.0).xyz;
        low = saturate((its.x - h) / (1e-7 + air[167].w)) * its.z;
    }
    [branch] if (air[169].w > 0.0 && air[131].w > 0.0)
    {
        [loop] for (uint k = 0u; k < 64u; k++) drift += drifts.SampleLevel(linearClamp, (float2(k & 7u, k >> 3) + 0.5) / 8.0, 0.0).x / 64.0;
        drift *= air[169].w * saturate(1.0 + 20.0 * (air[131].w - 0.05));
    }
    float3 fog = air[50].rgb * level + air[51].rgb * low + air[52].rgb * drift;
    takes += air[56].rgb * level + air[57].rgb * low + air[58].rgb * drift;

    // What shines in it: the sun, all the more the way it goes; the sky, from all around alike; light that came through more of it.
    float clean = most(sends), dense = most(air[50].rgb * level) + most(air[51].rgb * low) + most(air[52].rgb * drift);
    float ahead = saturate(2.0 - 2.0 * air[148].z * most(fog)) * (air[72].x * clean + air[72].y * dense) / max(clean + dense, 1e-20);
    float3 sun = asfloat(envBuf.Load3(240u + bias(2u))) * air[69].rgb * through * sunLut.SampleLevel(linearClamp, sqrt(sqrt(saturate(h / 8000.0))), 0.0).rgb;
    float3 at = float3(frameOf(1996u), frameOf(2000u), 0.0);
    float3 sky = 0.886227 * exposed(8u) * air[161].z * lerp(skyLow.SampleLevel(linearClamp, at, 0.0).rgb, skyHigh.SampleLevel(linearClamp, at, 0.0).rgb, saturate(air[134].w * h));
    float3 bySun = sun * fog, byAll = min(sent * saturate(4.0 / 3.0 * (through - 0.25)), placeOf(1224u)) + sky * fog + air[162].w * sends * sky;

    bool whole_ = all(isfinite(takes)) && all(takes >= 0.0) && all(isfinite(bySun)) && all(isfinite(byAll)) && isfinite(ahead);
    uint to = OFF_THEIRS + 256u + (id.y * THEIR_HEIGHTS + id.x) * 48u;
    world.Store4(to, asuint(whole_ ? float4(takes, clamp(ahead, 0.0, 0.95)) : 0.0));
    world.Store4(to + 16u, asuint(whole_ ? float4(max(bySun, 0.0), 0.0) : 0.0));
    world.Store4(to + 32u, asuint(whole_ ? float4(max(byAll, 0.0), 0.0) : 0.0));
    if (id.x || id.y) return;

    float4 rules[] = {
        float4(high, air[62].y, radius, air[128].z),                // how high the haze reaches, and the way of the first step; the ball; the farthest it is looked at
        float4(frameOf(600u), frameOf(604u), 2.0 * air[145].w, air[116].w), // the ball's middle; how far it is to the sky; how high the water stands
        air[183],                                                   // how much of the haze counts, by the way's length (a factor, what is added) and by how far the place is from the camera
        float4(frameOf(1820u), frameOf(1824u), air[161].xy),        // of the sky near the camera, and up to where; of what is hit, by how far it is (for the log)
        float4(air[73].xyz, frameOf(1832u)),                        // the way to the sun; how much the title makes of its sky
        // (From here on for the log.)
        float4(air[50].rgb, air[161].z), float4(air[56].rgb, through), air[66], air[67], float4(sun, low), float4(sky, drift)
    };
    bool known = high > 0.0 && radius > 1000.0 && rules[1].z > 0.0;
    [unroll] for (uint r = 0u; r < 5u; r++) known = known && all(isfinite(rules[r]));
    world.Store2(OFF_THEIRS, uint2(world.Load(0), known ? 1u : 0u));
    [unroll] for (uint w = 0u; w < 11u; w++) world.Store4(OFF_THEIRS + 16u + w * 16u, asuint(rules[w]));
}
