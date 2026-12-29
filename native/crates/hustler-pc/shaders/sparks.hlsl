// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// The grain of ground in the finished picture (render/sparks.rs). In a wet street at night each stone of the asphalt mirrors a lamp as a dot of its own or not at all, and
// Ray Reconstruction takes such dots for noise. So it is given what ground without grain would mirror ("grained", paths/stages.hlsl), and beside that goes how many times as
// much each pixel's own stone has of it. Here that comes back into the picture it made, as large as that is: what a pixel gets is what it has, times the mean of that over
// the frames, each of which looks at another spot of it. While the picture stands still that is many frames; while it moves the dots go with the ground, and as in a
// photograph they run into streaks the faster it goes.
// Ray Reconstruction also loses some of the smooth light itself. Where all of a pixel's light is worked out by formula there is no noise in what it was given, so that it is
// known how much there should be, and what is missing comes back the same way ("given", LOST_MOST).
cbuffer Constants : register(b0)
{
    uint2 size;   // of the picture that Ray Reconstruction is given
    uint2 whole;  // of the one it makes
    float2 scale; // from a motion vector to pixels of the smaller one
    float2 shift; // by how much that one is moved in this frame, in its pixels
    uint tick;    // 1 more than in the last frame; more than that: what was kept is of another view
    float still;  // over how many frames the mean goes while nothing moves
    float whole_; // 1: what Ray Reconstruction lost of light that is known by formula comes back too
};
Texture2D<float2> vectors : register(t0);
Texture2D<float4> given : register(t1); // the picture that it was given
// For each pixel of the smaller picture by how much more its stone mirrors than ground without grain, and that ground's part of the picture ("pack9"); twice 0: none.
RWTexture2D<uint2> sparks : register(u0);
RWTexture2D<float4> made : register(u1);
// By how much more or less light each pixel of the larger one has than was made of it, of the last frame and of this one; 0: it is no such ground.
RWTexture2D<uint> had : register(u2);
RWTexture2D<uint> kept : register(u3);
// And of each 8 x 8 of them when that was written.
RWTexture2D<uint> had_at : register(u4);
RWTexture2D<uint> kept_at : register(u5);

#define SLOW 24.0    // over so many frames while it moves slowly
#define FAST 10.0    // and quickly,
#define FASTEST 4.0  // so many pixels a frame
#define FADES 0.25   // how much they fade with each pixel a frame
#define MOST 256.0
// Where so much of a pixel's light is that of ground without grain, there is no noise in what Ray Reconstruction was given, and the mean of that is the picture: what it made
// of it less than this is loss, and more than it is none of the light's. (0: none of it, 1: all.)
#define KNOWN_FROM 0.5
#define KNOWN_TO 0.85
#define LOST_MOST 6.0 // times

groupshared uint gsAny;

float3 unpack9(uint v) { return float3(v & 511u, (v >> 9) & 511u, (v >> 18) & 511u) * exp2(float(v >> 27) - 24.0); }
// Rounded up or down by chance: a mean over a hundred frames stood still far from where it belongs else. Never 0.
uint pack9(float3 c, float chance)
{
    c = clamp(c, 0.0, 65000.0);
    float most = max(max(c.x, max(c.y, c.z)), 6e-5);
    int e = int(floor(log2(most))) + 1;
    float ulp = exp2(float(e) - 9.0);
    if (most / ulp + chance >= 511.5) { e++; ulp *= 2.0; }
    uint3 m = min(uint3(c / ulp + chance), 511u);
    return m.x | m.y << 9 | m.z << 18 | uint(e + 15) << 27;
}
uint hash(uint v) { v ^= v >> 16; v *= 0x7feb352du; v ^= v >> 15; v *= 0x846ca68bu; return v ^ (v >> 16); }
// Catmull and Rom's curve: what is taken over from frame to frame stays sharp.
float4 curve(float f) { float g = f * f, h = g * f; return float4(-0.5 * f + g - 0.5 * h, 1.0 - 2.5 * g + 1.5 * h, 0.5 * f + 2.0 * g - 1.5 * h, 0.5 * (h - g)); }
bool there(int2 q, out float3 its)
{
    its = 1.0;
    if (any(q < 0) || any(q >= int2(whole)) || had_at[uint2(q) >> 3] != tick - 1u) return false;
    uint v = had[uint2(q)];
    if (v == 0u) return false;
    its = unpack9(v);
    return true;
}
// What was kept where "at" is, in pixels.
float3 before(float2 at)
{
    float2 near = round(at);
    int2 b = int2(floor(at));
    float3 its, sum = 0.0;
    float weights = 0.0;
    [branch] if (all(abs(at - near) < 0.02))
    {
        if (there(int2(near), its)) { sum = its; weights = 1.0; }
    }
    else
    {
        float4 x = curve(at.x - float(b.x)), y = curve(at.y - float(b.y));
        [loop] for (uint k = 0u; k < 16u; k++)
        {
            float w = x[k & 3u] * y[k >> 2];
            if (there(b + int2(k & 3u, k >> 2) - 1, its)) { sum += its * w; weights += w; }
        }
    }
    [branch] if (!(weights > 0.5))
    {
        // Somebody stood before it: what the ground around has, on the mean. (Whoever walked through a light in the wet street left a dimmer trail.) As it was made
        // where nothing was.
        sum = 0.0; weights = 0.0;
        [loop] for (uint n = 0u; n < 16u; n++)
        {
            float turn = 2.4 * float(n);
            if (there(b + int2(float2(cos(turn), sin(turn)) * (4.0 + 2.5 * float(n))), its)) { sum += its; weights += 1.0; }
        }
        if (weights < 3.5) { sum = 1.0; weights = 1.0; }
    }
    return max(sum / weights, 0.0);
}

[numthreads(8, 8, 1)]
void sparks_back(uint3 id : SV_DispatchThreadID, uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    if (lane == 0u) gsAny = 0u;
    float2 ratio = float2(whole) / float2(size), at = (float2(id.xy) + 0.5) / ratio;
    // (The pixel of the smaller picture whose spot lies nearest, and how far from here that is.)
    int2 from = clamp(int2(floor(at + shift)), 0, int2(size) - 1);
    float2 far = abs(at - (float2(from) + 0.5 - shift)) * ratio;
    uint2 v = all(id.xy < whole) ? sparks[uint2(from)] : 0u;
    // Beside the ground's edge that spot is in some frames another thing's, and so far away then that it says nothing of this pixel: it keeps what it has.
    float2 moved = vectors.Load(int3(from, 0)) * scale * ratio;
    float speed = length(moved), near = max(1.0 - far.x, 0.0) * max(1.0 - far.y, 0.0);
    uint keeps = v.y == 0u && near < 0.25 && speed < 0.02 && all(id.xy < whole) && had_at[group.xy] == tick - 1u ? had[id.xy] : 0u;
    GroupMemoryBarrierWithGroupSync();
    if ((v.y | keeps) != 0u) InterlockedOr(gsAny, 1u);
    GroupMemoryBarrierWithGroupSync();
    // (Where a tile has none nothing is written, not even that: the next frame sees that by when it was.)
    if (gsAny == 0u) return;
    if (lane == 0u) kept_at[group.xy] = tick;
    if (any(id.xy >= whole)) return;
    float4 light = made[id.xy];
    [branch] if (v.y == 0u)
    {
        kept[id.xy] = keeps;
        if (keeps != 0u) made[id.xy] = float4(min(light.rgb * unpack9(keeps), 65000.0), light.a);
        return;
    }
    if (!(speed < 4096.0)) { moved = 1e6; speed = 4096.0; }
    float3 was = before(float2(id.xy) + moved);
    // What the picture has of it is no more than there is: Ray Reconstruction follows the light some frames later.
    float3 more = unpack9(v.x), share = unpack9(v.y) / max(light.rgb, 1e-9);
    float3 its = given[uint2(from)].rgb;
    float known = whole_ * smoothstep(KNOWN_FROM, KNOWN_TO, dot(unpack9(v.y), 1.0) / max(dot(its, 1.0), 1e-9));
    float3 now = 1.0 + min(share, lerp(more > 1.0 ? 2.0 : 1.0, LOST_MOST, known)) * (more - 1.0) + known * (min(its / max(light.rgb, 1e-9), LOST_MOST) - 1.0);
    now = all(now >= 0.0) ? min(now, MOST) : 1.0;
    float frames = speed < 0.02 ? still : lerp(SLOW, FAST, saturate(speed / FASTEST));
    near = lerp(near * ratio.x * ratio.y, 1.0, saturate(speed));
    float3 mean = lerp(was, now, saturate(near / frames));
    kept[id.xy] = pack9(mean, float(hash(id.x | id.y << 16 ^ hash(tick)) >> 8) * 5.9604645e-8);
    float3 shown = mean;
    [branch] if (speed > 0.25)
    {
        // The dots run into streaks the way it goes, and none of the light goes with them.
        float2 way = moved * max(1.0, 4.0 / speed);
        float3 one, sum = 0.0;
        float many = 0.0;
        [unroll] for (uint k = 0u; k < 4u; k++)
            if (there(int2(floor(float2(id.xy) + 0.5 + moved + way * (0.25 * float(k) - 0.375))), one)) { sum += one; many += 1.0; }
        if (many > 0.0) shown = lerp(sum / many, mean, 1.0 / sqrt(1.0 + FADES * speed));
    }
    made[id.xy] = float4(min(light.rgb * shown, 65000.0), light.a);
}
