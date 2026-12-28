// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// The motion of the drops of rain goes into the motion vectors DLSS is given, and their depth does not go into its depth (render/drops.rs).
cbuffer Constants : register(b0)
{
    uint width;
    uint height;
    uint flags; // bit 0: the depth can be read; bit 1: the nearer, the larger it is
};

Texture2D<float> depth_in : register(t0);
Texture2D<float4> vectors_in : register(t1);
// What the drops left: their motion as two halves in x, the depth of the nearest in y (0: none was there). Whoever has read it empties it.
RWTexture2D<uint2> drops : register(u0);
RWTexture2D<float2> vectors_out : register(u1);

[numthreads(8, 8, 1)]
void drops_motion(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= width || id.y >= height)
        return;
    float2 motion = vectors_in.Load(int3(id.xy, 0)).xy;
    uint2 drop = drops[id.xy];
    [branch] if (drop.y != 0u)
    {
        drops[id.xy] = 0u;
        // (A pane that is drawn later may be in front of it.)
        float away = asfloat(drop.y), scene = depth_in.Load(int3(id.xy, 0));
        if ((flags & 1u) == 0u || ((flags & 2u) != 0u ? away >= scene : away <= scene))
            motion = float2(f16tof32(drop.x), f16tof32(drop.x >> 16u));
    }
    vectors_out[id.xy] = motion;
}
