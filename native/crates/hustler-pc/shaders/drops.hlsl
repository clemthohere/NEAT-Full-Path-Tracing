// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// The drops of rain and DLSS (render/drops.rs). It is given the picture without them (`drops_apart`), and they fall into what it made of that (`drops_fall`).
// Where they can not be had apart, their motion goes into the motion vectors it is given, and their depth does not go into its depth.
cbuffer Constants : register(b0)
{
    uint2 size;   // of the picture DLSS is given
    uint2 whole;  // of the one it makes
    float2 scale; // from a motion vector to pixels
    uint flags;   // bit 0: the depth can be read; bit 1: the nearer, the larger it is; bit 2: the picture without the drops is there; bit 3: "then" is known
    uint unused;
    float4 then[4]; // from this picture to the last one, for what stands still: rows, for a place (-1 to 1, depth, 1) before them
};

#ifdef APART
Texture2D<float> depth_in : register(t0);
Texture2D<float4> vectors_in : register(t1);
Texture2D<float4> picture : register(t2);
// The picture as it was before the first drop was drawn into it.
Texture2D<float4> before : register(t3);
// What the drops left: their motion as two halves in x, the depth of the nearest in y (0: none was there). Whoever has read it empties it.
RWTexture2D<uint2> drops : register(u0);
RWTexture2D<float2> vectors_out : register(u1);
RWTexture2D<float4> dry : register(u2);
// What the drops add to each pixel, and in alpha how much of what is behind them they hide: never 0 where there are some (rr_mask.hlsl).
RWTexture2D<float4> fallen : register(u3);
// Of each 8 x 8 pixels: how far the drops there fall, in pixels, and how much of them there is.
RWTexture2D<float4> tiles : register(u4);

groupshared uint gsSame[64];
groupshared float3 gsFall[64];

// How far a drop has fallen on the screen, by how far it has moved there: without what the camera did. The title draws a streak along the way the drop falls through
// the world, wherever the camera goes. From a car the two are far apart, and each dot of a near streak drawn out along its motion was a rung of a ladder.
float2 fell(uint2 pixel, float depth, float2 moved)
{
    if ((flags & 8u) == 0u)
        return moved;
    float2 at = (float2(pixel) + 0.5) / float2(size) * float2(2.0, -2.0) + float2(-1.0, 1.0);
    float4 was = at.x * then[0] + at.y * then[1] + depth * then[2] + then[3];
    float2 stood = (was.xy / was.w - at) * float2(0.5, -0.5) * float2(size), fall = moved - stood;
    return was.w > 0.0 && all(abs(fall) < 65000.0) ? fall : moved;
}

[numthreads(8, 8, 1)]
void drops_apart(uint3 id : SV_DispatchThreadID, uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    bool inside = all(id.xy < size), there = inside && (flags & 4u) != 0u;
    uint2 drop = 0u;
    float4 now = 0.0, was = 0.0;
    [branch] if (inside)
    {
        drop = drops[id.xy];
        [branch] if (drop.y != 0u)
        {
            drops[id.xy] = 0u;
            // (A pane that is drawn later may be in front of it.)
            float away = asfloat(drop.y), scene = depth_in.Load(int3(id.xy, 0));
            if ((flags & 1u) != 0u && ((flags & 2u) != 0u ? away < scene : away > scene))
                drop = 0u;
        }
        [branch] if (there)
        {
            now = picture.Load(int3(id.xy, 0));
            was = before.Load(int3(id.xy, 0));
        }
    }
    // Something else may have been drawn there after the drops, or it was another picture they fell into: then the pixels beside them are not what they were.
    bool same = all(abs(now.rgb - was.rgb) <= 0.02 * max(now.rgb, was.rgb) + 1e-6);
    gsSame[lane] = there && drop.y == 0u ? (same ? 1u : 0x10000u) : 0u;
    GroupMemoryBarrierWithGroupSync();
    uint counted = 0u, i;
    [unroll] for (i = 0u; i < 64u; ++i)
        counted += gsSame[i];
    bool known = (counted & 0xffffu) > (counted >> 16);
    float2 motion = inside ? vectors_in.Load(int3(id.xy, 0)).xy : (float2)0.0;
    float4 fall = 0.0;
    gsFall[lane] = 0.0;
    [branch] if (drop.y != 0u)
    {
        float2 falls = float2(f16tof32(drop.x), f16tof32(drop.x >> 16u));
        [branch] if (known)
        {
            // They hide as little as can be, so that what they add is nowhere less than nothing. (The picture is noise here, and at night one spark in it is a hundred times
            // as light as what DLSS makes of the place. Taken from that, what a drop hides of a spark left dark strokes, or red and blue ones.)
            fall.a = saturate(1.0 - min(now.r / max(was.r, 1e-9), min(now.g / max(was.g, 1e-9), now.b / max(was.b, 1e-9))));
            fall.rgb = max(now.rgb - was.rgb * (1.0 - fall.a), 0.0);
            if (!all(fall < 65000.0))
                fall = 0.0;
            fall.a = max(fall.a, 1e-4);
            now = was;
            float much = fall.a + dot(fall.rgb, (float3)1.0) / (dot(abs(was.rgb), (float3)1.0) + 1e-6);
            if (all(abs(falls * scale) < 4096.0))
                gsFall[lane] = float3(clamp(fell(id.xy, asfloat(drop.y), falls * scale), -4096.0, 4096.0), 1.0) * min(much, 1.0);
        }
        else
            motion = falls;
    }
    [branch] if (inside)
    {
        vectors_out[id.xy] = motion;
        dry[id.xy] = now;
        fallen[id.xy] = fall;
    }
    GroupMemoryBarrierWithGroupSync();
    [branch] if (lane == 0u)
    {
        float3 sum = 0.0;
        [unroll] for (i = 0u; i < 64u; ++i)
            sum += gsFall[i];
        tiles[group.xy] = float4(sum.z > 0.0 ? sum.xy / sum.z : (float2)0.0, sum.z, 0.0);
    }
}
#endif

#ifdef FALL
Texture2D<float4> fallen : register(t0);
Texture2D<float4> tiles : register(t1);
SamplerState even : register(s0);
RWTexture2D<float4> made : register(u0);

// A drop is thinner than the pixels it is drawn in: only here and there one has its middle in it, so its streak is a row of dots, and DLSS made a ring of each.
// In a photograph it is a line, for it falls while the picture is taken. So it falls here too, for half of the time from one picture to the next, and the dots
// become the line whose light they are.
#define OPEN 0.25  // so much of its way to either side
#define LEAST 2.0  // pixels: dots lie that far apart in a steep line
#define MOST 12.0  // and up to 15 in a thin one near by
#define STEPS 8

groupshared float3 gsTile[16];

[numthreads(8, 8, 1)]
void drops_fall(uint3 id : SV_DispatchThreadID, uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    // (A tile is 8 pixels of the smaller picture. Around these 8 x 8 of the larger one the 4 x 4 are enough, for they are at most one tile wide.)
    float2 ratio = float2(size) / float2(whole);
    int2 all_ = int2((size + 7u) >> 3), first = int2(floor((float2(group.xy * 8u) + 0.5) * ratio / 8.0 - 0.5)) - 1;
    if (lane < 16u)
    {
        int2 q = first + int2(lane & 3u, lane >> 2);
        gsTile[lane] = all(q >= 0) && all(q < all_) ? tiles.Load(int3(q, 0)).xyz : (float3)0.0;
    }
    GroupMemoryBarrierWithGroupSync();
    float much = 0.0;
    uint i;
    [unroll] for (i = 0u; i < 16u; ++i)
        much += gsTile[i].z;
    if (!(much > 0.0) || any(id.xy >= whole))
        return;
    float2 at = (float2(id.xy) + 0.5) * ratio, tile = at / 8.0 - 0.5 - float2(first);
    float3 way = 0.0;
    [unroll] for (i = 0u; i < 16u; ++i)
    {
        float2 far = abs(tile - float2(i & 3u, i >> 2));
        way += float3(gsTile[i].xy, 1.0) * (gsTile[i].z * max(2.0 - far.x, 0.0) * max(2.0 - far.y, 0.0));
    }
    if (!(way.z > 0.0))
        return;
    way.xy /= way.z;
    float along = length(way.xy);
    float2 stride = (along > 1e-3 ? way.xy / along : float2(0.0, 1.0)) * (clamp(along * OPEN, LEAST, MOST) / float(STEPS));
    float4 sum = 0.0;
    float weights = 0.0;
    [unroll] for (int n = -STEPS; n <= STEPS; ++n)
    {
        float w = 1.0 - float(n * n) / float((STEPS + 1) * (STEPS + 1));
        sum += fallen.SampleLevel(even, (at + stride * float(n)) / float2(size), 0.0) * w;
        weights += w;
    }
    sum /= weights;
    [branch] if (any(sum != 0.0))
    {
        float4 light = made[id.xy];
        made[id.xy] = float4(max(light.rgb * (1.0 - sum.a) + sum.rgb, 0.0), light.a);
    }
}
#endif
