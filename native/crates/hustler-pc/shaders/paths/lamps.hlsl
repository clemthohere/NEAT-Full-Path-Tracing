// From VIPT 0.3.4 by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
// Runs on the root signature of indirect_light_probes:CS_IrradianceCache_Shade
// (a53a7977fe762268): copies the title's live lights, sun and sky, with the
// title's own bindings and constants, into the private buffer.
#include "shared.hlsli"

cbuffer UserData : register(b0, space0) { uint4 ud[3]; };
cbuffer CbView : register(b134, space1) { uint4 cbView[13]; };
cbuffer CbSky : register(b129, space1) { uint4 cbSky[181]; };
cbuffer CbCloud : register(b130, space1) { uint4 cbCloud[36]; };
ByteAddressBuffer expBuf : register(t128, space1);
ByteAddressBuffer sunBuf : register(t131, space1);
ByteAddressBuffer envBuf : register(t130, space1);
ByteAddressBuffer lightBuf : register(t0, space2);
ByteAddressBuffer frameBuf : register(t2, space2);
ByteAddressBuffer colourBuf : register(t3, space2);
Buffer<float4> gridBuf : register(t10, space2);
Texture2D<float4> skyAtlas : register(t19, space2);
Texture2D<float4> cloudMap : register(t20, space2);
Texture1D<float4> airLut : register(t21, space2);
TextureCube<float4> skyCube : register(t33, space2);
SamplerState linearClamp : register(s2, space0);
RWByteAddressBuffer worldBytes : register(u247, space1);
#include "bounds.hlsli"

uint bias(uint shift) { return (ud[2].y >> shift) & 12u; }
uint expBias() { return (ud[2].y & 3u) << 2; }
#define FRAME(o) (frameBuf.Load((o) + bias(24)))
#define FRAMEF(o) (asfloat(FRAME(o)))

[numthreads(1, 1, 1)]
void lampsBegin()
{
    world.Store4(OFF_MASK, 0);
    world.Store4(OFF_MASK + 16, 0);
    world.Store(76, 0);
    world.Store(OFF_GRID_OF, world.Load(OFF_GRID_OF) + 1u);
    [unroll] for (uint i = 0; i < 9; i++) world.Store4(OFF_LOOK + i * 16u, 0);
}

// Union of the light masks of every cell of the title's world light grid.
[numthreads(64, 1, 1)]
void lampsMask(uint3 id : SV_DispatchThreadID)
{
    uint n = min(FRAME(1772), 64u);
    uint cells = 6u * n * n * n;
    uint used[8] = { 0, 0, 0, 0, 0, 0, 0, 0 };
    for (uint c = id.x; c < cells; c += 4096u)
    {
        uint first = asuint(gridBuf[c * 8u].x);
        used[0] |= first & 0xffffff00u;
        uint more = first & 127u;
        while (more)
        {
            uint j = firstbitlow(more);
            more &= more - 1u;
            used[j + 1u] |= asuint(gridBuf[c * 8u + j + 1u].x);
        }
    }
    [unroll] for (uint k = 0; k < 8; k++)
        if (used[k]) world.InterlockedOr(OFF_MASK + 4u * k, used[k]);
}

uint lightWord(uint at) { return lightBuf.Load(at + bias(28)); }

[numthreads(64, 1, 1)]
void lampsCopy(uint3 id : SV_DispatchThreadID)
{
    uint bit = id.x;
    if (bit == 0)
    {
        float3 cam = -asfloat(cbView[12].xyz);
        world.Store4(80, uint4(asuint(cam), world.Load(0)));
        uint sb = bias(4);
        float3 dir = -asfloat(sunBuf.Load3(288 + sb));
        float3 col = asfloat(sunBuf.Load3(316 + sb));
        float factor = asfloat(envBuf.Load(180 + bias(2)));
        float3 air = airLut.SampleLevel(linearClamp, exp2(0.25 * log2(0.000125 * max(cam.z, 1.0))), 0.0).xyz;
        float3 e = col * factor * air * FRAMEF(1808);
        bool ok = all(isfinite(dir)) && abs(dot(dir, dir) - 1.0) < 0.05 && all(isfinite(e)) && any(e > 0.0);
        world.Store4(48, uint4(asuint(ok ? normalize(dir) : float3(0, 0, 1)), ok ? 1u : 0u));
        world.Store3(64, asuint(ok ? max(e, 0.0) : float3(0, 0, 0)));
        world.Store4(320, cbCloud[33]); world.Store4(336, cbCloud[34]); world.Store4(352, cbCloud[35]);
        float2 thick = asfloat(frameBuf.Load2(580u + bias(24)));
        bool known = all(isfinite(asfloat(cbCloud[33]))) && all(isfinite(asfloat(cbCloud[34]))) && all(isfinite(asfloat(cbCloud[35])))
                  && any(asfloat(cbCloud[33].xyz) != 0.0) && all(isfinite(thick));
        world.Store3(368, uint3(asuint(thick), known ? 1u : 0u));
    }
    if (bit < 8u || !(world.Load(OFF_MASK + 4u * (bit >> 5)) & (1u << (bit & 31u)))) return;
    uint at = (bit - 8u) << 9;
    uint w16 = lightWord(at + 16), w24 = lightWord(at + 24);
    float3 pos = float3(asfloat(lightWord(at)), asfloat(lightWord(at + 4)), asfloat(lightWord(at + 8)));
    uint w12 = lightWord(at + 12), w20 = lightWord(at + 20), w28 = lightWord(at + 28);
    uint w32 = lightWord(at + 32), w36 = lightWord(at + 36), w44 = lightWord(at + 44);
    float3 dir = float3(f16tof32(w20), f16tof32(w20 >> 16), f16tof32(w24 & 65535u));
    float3 side = float3(f16tof32(w32), f16tof32(w32 >> 16), f16tof32(w36 & 65535u));
    dir *= rsqrt(max(dot(dir, dir), 1e-20));
    side *= rsqrt(max(dot(side, side), 1e-20));
    uint type = w24 >> 30;
    float4 colour = asfloat(colourBuf.Load4(((w16 & 511u) << 4) + bias(22)));
    // The light it gives, and the share of it the title lets bounce.
    float power = asfloat(lightWord(at + 88)), bounce = f16tof32(32736u & (w16 >> 17)) * FRAMEF(1788);
    if ((w24 & 0x20000u) || (lightWord(at + 108) & 0x1000000u) || !(bounce > 0.0) || !isfinite(bounce)) bounce = 0.0;
    float3 rgb = colour.rgb * colour.a * power;
    float a = f16tof32(w44 & 65535u), b = f16tof32(w44 >> 16);
    float r2 = type == 3u ? 4.0 * a * b : a * a;
    if (!all(isfinite(rgb)) || !all(isfinite(pos)) || !(lum(rgb) * r2 > 0.0)) return;
    // The same lamp in the last frame: was it as bright?
    float3 whole = pos + asfloat(cbView[12].xyz) * -1.0;
    uint kept = OFF_OLD + (bit - 8u) * 32u;
    uint4 was = world.Load4(kept), glow = world.Load4(kept + 16u);
    world.Store4(kept, uint4(asuint(whole), world.Load(0)));
    world.Store4(kept + 16u, uint4(asuint(max(rgb, 0.0)), 0u));
    // (not those of vehicles: a car that passes changes nothing on most of what is
    // in sight, and all the light known there was forgotten each time one did)
    if (!(w24 & 0xC20000u) && was.w + 1u >= world.Load(0) && distance(asfloat(was.xyz), whole) < 0.5)
    {
        float3 old = asfloat(glow.xyz);
        float part = lum(max(old, rgb)) * r2 / (dot(pos, pos) + 9.0), gone = lum(abs(old - rgb)) * r2 / (dot(pos, pos) + 9.0);
        // Each counts by its share, in steps that cannot overflow.
        float shown = part * asfloat(world.Load(28)) / max(asfloat(world.Load(124)), 1e-6);
        uint size = isfinite(shown) ? uint(clamp(shown * 4096.0, 0.0, 1e6)) : 0u;
        world.InterlockedAdd(984, uint(saturate(gone / max(part, 1e-20)) * float(size)));
        world.InterlockedAdd(988, size);
    }
    // The picture of its beam is ours to read, but for the flat ones. Those of
    // vehicles, by the title's own mark, stay with it: their beams are made to
    // reach far, and their own bodies must not shade them.
    uint beam = lightWord(at + 48) & 0xffffffu;
    bool keep = (beam != 0u && type == 3u) || (w24 & 0xC20000u);
    uint slot;
    world.InterlockedAdd(76, 1u, slot);
    uint to = OFF_LAMP + slot * LAMP_SIZE;
    world.Store4(to, uint4(asuint(pos), asuint(f16tof32(w12 & 65535u))));
    world.Store4(to + 16, uint4(asuint(max(rgb, 0.0)), type));
    world.Store4(to + 32, uint4(asuint(dir), asuint(r2)));
    world.Store4(to + 48, uint4(lightWord(at + 56), asuint(f16tof32(lightWord(at + 60) & 65535u)), w28, lightWord(at + 92)));
    // Its number, its gleam's strength; a mark to know it by, the lowest bit
    // for those that throw a picture: the title keeps those. The next bit is
    // for the others it kept this frame ("lampsSame").
    world.Store4(to + 64, uint4(w44, lightWord(at + 68), bit - 8u,
                                lampMark(w12, w16, w24, w28, w44) | (keep ? 1u : 0u)));
    world.Store4(OFF_BEAM + slot * 32u, uint4(beam, lightWord(at + 52), lightWord(at + 100), lightWord(at + 64)));
    world.Store2(OFF_BEAM + slot * 32u + 16u, uint2(lightWord(at + 40), lightWord(at + 112)));
    world.Store4(to + 80, uint4(asuint(side), asuint(lum(rgb) * r2)));
    // Rooms keep their lamps in by planes, not by walls: the title's own rule.
    uint planes = (w24 & 0x1000000u) ? min(lightWord(at + 60) >> 24, 11u) : 0u, clip = OFF_CLIP + slot * 256u;
    uint w64 = lightWord(at + 64), w72 = lightWord(at + 72), w76 = lightWord(at + 76);
    world.Store3(clip, uint3(planes | ((w24 & 0x9000000u) == 0x9000000u ? 256u : 0u) | ((w24 & 0x4000000u) ? 512u : 0u)
                             | ((w24 & 0x20000u) ? 1024u : 0u) | ((w24 & 0x40000u) ? 2048u : 0u) | (f32tof16(min(bounce, 1000.0)) << 16),
                             asuint(1.0 / max(power * r2, 1e-12)), (w72 >> 16) | ((w76 >> 24) << 16) | (w64 & 0xff000000u)));
    float pure = pureOf(rgb) * r2 / (dot(pos, pos) + 9.0) * max(bounce, 0.01); // (First of all those whose light bounces.)
    [branch] if (pureAsked() && purest(0u, pure))
    {
        world.Store3(OFF_PURE + 4u, uint3(world.Load(0), w24, bit - 8u));
        world.Store4(OFF_PURE + 16u, asuint(float4(rgb, r2)));
        world.Store4(OFF_PURE + 32u, asuint(float4(whole, bounce)));
    }
    // How it shines in the haze ("mist", mist.hlsl), as the title's own passes over it have that.
    world.Store(clip + 12u, (32736u & (w16 >> 17)) | (lightWord(at + 52) >> 25) << 16 | ((w24 & 0xC20000u) ? 0x800000u : 0u)
                            | (((w16 >> 9) & 511u) != 511u ? lightWord(at + 96) & 0xff000000u : 0u));
    // The picture of what shines in it, seen in its highlight: which, how much
    // the light itself takes of it, how many sizes of it; where it lies on it.
    uint seen = w76 & 0xffffffu;
    world.Store4(clip + 192u, uint4(seen, ((lightWord(at + 84) >> 9) & 255u) | (((w16 >> 18) & 15u) << 8), lightWord(at + 116), lightWord(at + 120)));
    [loop] for (uint k = 0; k < planes; k++)
        world.Store4(clip + 16u + k * 16u, uint4(lightWord(at + 160u + k * 32u), lightWord(at + 164u + k * 32u), lightWord(at + 168u + k * 32u), lightWord(at + 172u + k * 32u)));
    // For the log. A lamp near the camera throws no shadow without these passes if it has no number among those
    // whose shadows the title works out (1), or no mark of one that throws any (2) or whose are traced (4), or if
    // its shadows are to take nothing away (8). (16: its rays go through a structure of its own.)
    if (w24 & 0x20000u) world.InterlockedAdd(OFF_LOOK, 1u);
    if (w24 & 0x4000000u) world.InterlockedAdd(OFF_LOOK + 4u, 1u);
    uint why = ((lightWord(at + 84) & 511u) == 511u ? 1u : 0u) | ((w24 & 0x10000000u) ? 0u : 2u)
             | ((lightWord(at + 108) & 0x200000u) ? 0u : 4u) | ((lightWord(at + 96) >> 24) ? 0u : 8u)
             | ((lightWord(at + 96) & 0xffffffu) ? 16u : 0u);
    if (dot(pos, pos) < 400.0) world.InterlockedAdd(OFF_LOOK + 16u + why * 4u, 1u);
    // How near it the title's own rays to it end: what holds it is no farther. ("gapOf")
    float gap = f16tof32(lightWord(at + 104) & 65535u);
    world.Store(clip + 208u, (isfinite(gap) ? uint(clamp(gap, 0.0, 2.0) * 1000.0 + 0.5) : 0u) | why << 16);
}

// The sky a ray that leaves the scene finds. The title has two pictures of it:
// one in all directions, and one for each stretch of the world, which it takes
// only for what lies more than 100 m away. Ours start near the camera: the first
// alone, or the light would jump as the camera goes from one stretch to the next.
float3 skyFrom(float3 d)
{
    float3 v = skyCube.SampleLevel(linearClamp, d, 0.0).rgb * (asfloat(expBuf.Load(8 + expBias())) * FRAMEF(1832));
    return all(isfinite(v)) ? max(v, 0.0) : 0.0;
}
// How much haze there is before the sky on a way up, as the power of what it lets through; 0: none, or not known ("airKnown", instead.hlsl).
float hazeBefore(float3 d)
{
    float at = clamp((d.z + 0.15) * 10.0, 0.0, float(AIR_UP - 1u));
    uint low = min(uint(at), AIR_UP - 2u);
    uint2 a = world.Load2(airAt(low, AIR_FAR - 1u)), b = world.Load2(airAt(low + 1u, AIR_FAR - 1u));
    if (world.Load(0) - world.Load(OFF_AIR) > 8u || !(a.y >> 16) || !(b.y >> 16)) return 0.0;
    float takes = lerp(lum(float3(f16tof32(a.x), f16tof32(a.x >> 16), f16tof32(a.y))), lum(float3(f16tof32(b.x), f16tof32(b.x >> 16), f16tof32(b.y))), at - float(low));
    // (It lies low: on a steep way there is less of it than on the last one that is known.)
    float far = AIR_NEAR * exp2(0.5 * float(AIR_FAR - 1u)) * min(1.0, (0.1 * float(AIR_UP - 1u) - 0.15) / max(d.z, 1e-3));
    float deep = takes * far * 0.001;
    return isfinite(deep) ? max(deep, 0.0) : 0.0;
}
// Thin haze is left out.
float hazeCounts(float deep) { return smoothstep(0.3, 0.7, 1.0 - exp(-deep)); }
// The sky as it is seen from below, through all the haze before it, for what mirrors it. The title's pictures of it have none: in the haze of a hurricane theirs was
// several times as light as the sky that is seen, and puddles with it. The haze has its own light instead, and of that only what makes it darker is taken: at night it is
// lit by the lamps around, not everywhere.
float3 behindHaze(float3 v, float3 d)
{
    float glow = asfloat(world.Load(OFF_AIR + 4u)), deep = hazeBefore(d);
    if (!(glow > 0.0) || world.Load(0) - world.Load(OFF_AIR + 8u) > AIR_KEPT) return v;
    return v * lerp(1.0, min(1.0, glow / max(lum(v), 1e-20)), (1.0 - exp(-deep)) * hazeCounts(deep));
}
// And the light that comes down through it on what does not mirror. Haze takes next to none of that: it sends it on, from everywhere to everywhere, and only what
// goes back up is lost. That is the usual rule for thick clouds; drops of water send on most of it nearly straight ahead (0.85). So much of it reaches the ground.
// But not from all sides alike: over the horizon there is nothing but haze, and as light as it is seen there it shines on walls as well, up to what the sky has.
// The rest comes from above, more and more of it the higher (by the square of the height, which has it all come to that much on the ground). An overcast day is
// like that, with three times the light overhead (Moon and Spencer 1942); the title's haze is darker still low down. (With what mirrors see in place of this,
// walls had half the light they should have in rain by day. With as much from low down as from above they had twice as much, and the ground was right.)
float3 throughHaze(float3 v, float3 d)
{
    float deep = hazeBefore(d), high = hazeBefore(float3(0.0, 0.0, 1.0)), counts = hazeCounts(deep);
    if (!(counts > 0.0)) return v;
    float3 all_ = 0.0;
    [loop] for (uint i = 0u; i < 128u; i++)
    {
        float up = (float(i) + 0.5) / 128.0, turn = 2.399963 * float(i);
        all_ += skyFrom(float3(sqrt(1.0 - up) * float2(cos(turn), sin(turn)), sqrt(up))) / 128.0;
    }
    float glow = asfloat(world.Load(OFF_AIR + 4u)), seen = isfinite(glow) ? saturate(glow / max(lum(all_), 1e-20)) : 0.0;
    float down = max(1.0 / (1.0 + 0.75 * (1.0 - 0.85) * high), seen), comes = seen + 2.0 * (down - seen) * d.z * d.z;
    return lerp(v, lerp(all_ * comes, v, exp(-deep)), counts);
}

// Fine enough for a mirror.
[numthreads(8, 8, 1)]
void skyFine(uint3 id : SV_DispatchThreadID)
{
    float3 d = octDecode((float2(id.xy) + 0.5) / float(FINE_N));
    if (d.z < -0.05) return;
    d = normalize(float3(d.xy, max(d.z, 0.004)));
    world.Store2(OFF_FINE + (id.y * FINE_N + id.x) * 8u, packHalf4(behindHaze(skyFrom(d), d), 0.0));
}

[numthreads(8, 8, 1)]
void sky(uint3 id : SV_DispatchThreadID)
{
    float3 d = octDecode((float2(id.xy) + 0.5) / float(SKY_N));
    d = normalize(float3(d.xy, max(d.z, 0.01)));
    float3 v = throughHaze(skyFrom(d), d);
    world.Store2(OFF_SKY + (id.y * SKY_N + id.x) * 8u, packHalf4(v, 0.0));
    if (any(id.xy != 0u)) return;
    world.Store(96, world.Load(0));
    // For the log: the sky just over the horizon, as the title's picture has it and as mirrors see it through the haze, and overhead, as there and what of its light comes down.
    float3 low = skyFrom(normalize(float3(1.0, 0.0, 0.05))), high = skyFrom(float3(0.0, 0.0, 1.0));
    world.Store4(OFF_PATH + 620u, asuint(float4(lum(low), lum(behindHaze(low, normalize(float3(1.0, 0.0, 0.05)))), lum(high), lum(throughHaze(high, float3(0.0, 0.0, 1.0))))));
}

// The shadow the clouds throw, as the title's own light passes sample it.
[numthreads(8, 8, 1)]
void clouds(uint3 id : SV_DispatchThreadID)
{
    float3 v = cloudMap.SampleLevel(linearClamp, (float2(id.xy) + 0.5) / float(CLOUD_N), 1.0).xyz;
    v = clamp(all(isfinite(v)) ? v : 0.0, -65000.0, 65000.0);
    world.Store2(OFF_CLOUD + (id.y * CLOUD_N + id.x) * 8u, uint2(f32tof16(v.x) | (f32tof16(v.y) << 16), f32tof16(v.z)));
}
