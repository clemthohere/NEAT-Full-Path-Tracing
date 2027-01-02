// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// The whole of the light on every pixel of the picture, a few paths each and
// nothing smoothed: DLSS Ray Reconstruction makes the picture of it.
//  - cellsFind and the cells' own passes: the light cache (cache.hlsli) gets new
//    light;
//  - one way out of each pixel and what light it finds, kept with those of the
//    frames before (ReSTIR: Ouyang and others 2021);
//  - the ways of a few pixels around as well, one of them looked at again and
//    used; the title's own lamps, each behind a ray; all of it put together:
//    light, and gleam, what the surface mirrors.
// Here is what they are made of; stages.hlsl has the passes, small ones that
// follow each other, for speed.
// The sun itself stays with the title's shading, behind our shadow of it.
#define FACTS
#include "trace.hlsl"
#include "cache.hlsli"
#include "people.hlsli"

struct Pixel
{
    float3 p, n, g, back; // place, shading and geometric normals, to the eye
    float3 from;          // where its rays start
    float z, rough, alpha, nv;
    float3 t;             // along the threads of what is woven
    float much;           // how much rougher it is that way; 0: not woven
    float slant;          // of the eye's way ("stretch")
    float2 even;          // of the light it spreads: "spreads"
    bool person;
    bool hair;            // threads of their own (people.hlsli),
    float3 runs, dye;     // that run this way, down and so towards their tips, and have this colour
    float sure;           // how surely that way: level ones may run either
};
float depthAt(int2 q)
{
    return any(q < 0) || any(q >= int2(gFull)) ? 0.0 : asfloat(world.Load(OFF_FG + (uint(q.y) * gFull.x + uint(q.x)) * 16u));
}
float depthOf(int2 q) { return asfloat(world.Load(OFF_FG + (uint(q.y) * gFull.x + uint(q.x)) * 16u)); } // (of one that is in the picture)
// The normal of the surface as drawn, from the nearer neighbours' places.
float3 plane(int2 id, float3 p, float z, float3 n)
{
    float l = depthAt(id - int2(1, 0)), r = depthAt(id + int2(1, 0)), u = depthAt(id - int2(0, 1)), d = depthAt(id + int2(0, 1));
    if ((l <= 0.0 && r <= 0.0) || (u <= 0.0 && d <= 0.0)) return n;
    bool right = r > 0.0 && (l <= 0.0 || abs(r - z) < abs(l - z)), down = d > 0.0 && (u <= 0.0 || abs(d - z) < abs(u - z));
    float3 x = right ? viewRay(uint2(id + int2(1, 0))) * r - p : p - viewRay(uint2(id - int2(1, 0))) * l;
    float3 y = down ? viewRay(uint2(id + int2(0, 1))) * d - p : p - viewRay(uint2(id - int2(0, 1))) * u;
    float3 g = cross(x, y);
    float size = length(g);
    if (!(size > 1e-14) || !isfinite(size)) return n;
    g /= size;
    if (dot(g, p) > 0.0) g = -g;
    return dot(g, n) > 0.35 ? g : n;
}
// A roughness of the viewer's own picture: from the title's normals where
// their place is known, else what the light pass binds beside its own.
float roughnessAt(uint2 id, float bound)
{
    uint slot = facts.Load(868);
    if (facts.Load(896) != 0u && slot != 0u && (slot > NOTHING ? slot < 999999u : isFlat(slot, IS_COLOUR)) && all(facts.Load2(800) == gFull))
    {
        Texture2D<float4> t = ResourceDescriptorHeap[slot];
        return saturate(1.0 - t.Load(int3(id, 0)).x);
    }
    return bound;
}
// Both as "starts" keeps them (OFF_PLANE): nearly every program asks for them, and to work them out takes the four pixels around and the title's own picture.
uint packPlane(float3 g, float rough)
{
    uint2 q = uint2(round(saturate(octEncode(g)) * 2047.0));
    return q.x | q.y << 11 | uint(round(saturate(rough) * 1023.0)) << 22;
}
float3 planeAt(uint index, out float rough)
{
    uint v = world.Load(OFF_PLANE + index * 4u);
    rough = float(v >> 22) / 1023.0;
    return octDecode(float2(v & 2047u, (v >> 11) & 2047u) / 2047.0);
}

uint pack9(float3 rgb)
{
    float3 c = min(max(rgb, 0.0), 65000.0);
    float m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    uint e = (asuint(m) + 125845504u) & 2139095040u;
    float b = asfloat(e);
    return ((e << 4) + 268435456u) | (asuint(b + c.z) << 18) | ((asuint(b + c.y) & 511u) << 9) | (asuint(b + c.x) & 511u);
}
float3 bounded(float3 v, float top)
{
    float l = lum(v);
    if (!isfinite(l) || !all(v >= 0.0)) return 0.0;
    return l > top ? v * (top / l) : v;
}
float3 unpack9(uint v)
{
    float s = exp2(float(v >> 27) - 24.0);
    return float3(v & 511u, (v >> 9) & 511u, (v >> 18) & 511u) * s;
}
groupshared uint gsSum[4]; // rays, missed, light in steps of the level, pixels

// ------------------------------------------------------------------- mirrors
// (Threads and brushed metal are not as rough each way.)
float2 eachWay(Pixel s, float alpha) { return clamp(alpha * float2(1.0 + s.much, 1.0 - s.much), 0.0025, 1.0); }
float stretch(Pixel s, float alpha, float3 d)
{
    float c = dot(s.n, d);
    [branch] if (s.much == 0.0) return sqrt(alpha * alpha * (1.0 - c * c) + c * c);
    return length(float3(eachWay(s, alpha) * float2(dot(s.t, d), dot(cross(s.t, s.n), d)), c));
}
// What is left of the light on a mirror's way: of what facets hide from the light and from the eye together (Smith's rule for heights that go together, as "shine"
// has it for lamps and as the table behind "whole" was made with) by what they hide from the eye, which the choice of the way has in it already. (The two were
// taken for independent: up to a tenth too dark on roughness 0.6 seen flat, a third on 1.)
float smithLeft(float nl, float toLight, float nv, float toEye) { return nl * (nv + toEye) / max(nl * toEye + nv * toLight, 1e-6); }
float shadowing(Pixel s, float3 d) { return smithLeft(max(dot(d, s.n), 1e-4), stretch(s, s.alpha, d), s.nv, s.slant); }
float facets(Pixel s, float alpha, float3 h)
{
    float c = dot(s.n, h);
    [branch] if (s.much == 0.0)
    {
        float a2 = alpha * alpha, e = c * c * (a2 - 1.0) + 1.0;
        return INV_PI * a2 / max(e * e, 1e-12);
    }
    float2 a = eachWay(s, alpha);
    float3 k = float3(float2(dot(s.t, h), dot(cross(s.t, s.n), h)) / a, c);
    float d = dot(k, k);
    return INV_PI / max(a.x * a.y * d * d, 1e-12);
}
// How much of an even white light the surface mirrors, F0 = 1: the title
// multiplies what it finds here by the mirror's share, F0 and all. (Fitted to
// the integral, within 0.03.)
float whole(float rough, float nv)
{
    static const float4x4 M = { 0.9822, 0.5320, -1.4401, 0.8958, -0.6917, 0.3815, 5.2881, -4.4081, 2.1251, -10.6845, 7.1271, -0.2010, -1.5012, 8.2942, -9.7171, 3.3019 };
    float r2 = rough * rough, v2 = nv * nv;
    return clamp(mul(float4(1.0, rough, r2, r2 * rough), mul(M, float4(1.0, nv, v2, v2 * nv))), 0.25, 1.0);
}
// The title's lamps do not light a rough surface evenly from everywhere: more
// back to where they are, less along it. Relief shows by it. This is by how much
// a way counts, 1 all in all: what the title makes of light from around has the
// sum in it already. x: (1 - nv)^5; y: 1 / the sum, 0: evenly.
float2 spreads(float alpha, float nv)
{
    float v = 1.0 - nv, v2 = v * v, v5 = v2 * v2 * v;
    float3 of = mul(float3(1.0, alpha, alpha * alpha), float3x3(0.9533, -0.9498, -0.0083, -0.2478, 1.6789, 0.1070, -0.0248, -0.4197, -0.0380));
    return float2(v5, 1.0 / max(dot(of, float3(1.0, v5, v2)), 0.2));
}
float spread(Pixel s, float nl, float vh)
{
    if (s.even.y == 0.0) return 1.0;
    float l = 1.0 - nl, l2 = l * l, l5 = l2 * l2 * l, r = 2.0 * s.alpha * vh * vh, k = 0.5 * s.alpha - 1.0;
    return (1.0 - 0.33775 * s.alpha) * s.even.y * (((r - 1.0) * s.even.x * l5 + l5 + s.even.x) * r + (1.0 + k * l5) * (1.0 + k * s.even.x));
}
// A facet the eye can see, by its share (Heitz 2018).
float3 facet(float3 v, float2 alpha, float2 u)
{
    float3 h = normalize(float3(alpha * v.xy, v.z));
    float l2 = dot(h.xy, h.xy);
    float3 a = l2 > 1e-9 ? float3(-h.y, h.x, 0.0) * rsqrt(l2) : float3(1, 0, 0), b = cross(h, a);
    float r = sqrt(u.x), phi = 6.28318530718 * u.y, x = r * cos(phi), y = r * sin(phi);
    float s = 0.5 * (1.0 + h.z);
    y = lerp(sqrt(max(1.0 - x * x, 0.0)), y, s);
    float3 m = a * x + b * y + h * sqrt(max(1.0 - x * x - y * y, 0.0));
    return normalize(float3(alpha * m.xy, max(m.z, 0.0)));
}
// How wide a pixel of the finished picture is, a metre away: what mirrors show
// is as fine as what the eye sees itself.
#define MIRROR_PIXEL 0.00045
// How wide the ways of a mirror spread. The title takes smooth things for
// flawless mirrors: so do ours, but brushed metal is no chrome. What is duller
// spreads as it really does, or stone and paint would look like plastic,
// and from a half on one way does for light and mirror both.
float mirrorSpread(float rough)
{
    return rough * rough * lerp(rough, 1.0, smoothstep(0.12, 0.3, rough));
}
// Where a way of the mirror goes, by its share.
float3 mirrorWay(Pixel s, float2 u)
{
    float3 t = s.t, b = cross(s.t, s.n);
    if (s.much == 0.0) frame(s.n, t, b);
    float3 h = facet(float3(dot(s.back, t), dot(s.back, b), s.nv), clamp(mirrorSpread(s.rough) * float2(1.0 + s.much, 1.0 - s.much), 1e-5, 1.0), u);
    return reflect(-s.back, t * h.x + b * h.y + s.n * h.z);
}
// --------------------------------------------------------------------- paths
float3 skyFine(float3 d)
{
    float2 at = octEncode(normalize(float3(d.xy, max(d.z, 0.004)))) * float(FINE_N) - 0.5, f = frac(at);
    int2 base = int2(floor(at));
    float3 v = 0;
    [unroll] for (uint i = 0; i < 4; i++)
    {
        uint2 q = uint2(clamp(base + int2(i & 1u, i >> 1), 0, int(FINE_N) - 1));
        v += unpackHalf4(world.Load2(OFF_FINE + (q.y * FINE_N + q.x) * 8u)).rgb * (((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y));
    }
    return d.z >= 0.0 ? v : v * 0.35;
}
// How much of what comes along a way the air on it leaves; false: it takes nothing, or that is not known.
bool airLeft(float3 d, float away, out float3 left)
{
    left = 1.0;
    if (!MISTY || !(away > AIR_NEAR) || away > 4900.0) return false;
    float2 at = float2(clamp((d.z + 0.15) * 10.0, 0.0, float(AIR_UP - 1u)), clamp(2.0 * log2(away / AIR_NEAR), 0.0, float(AIR_FAR - 1u)));
    uint2 low = min(uint2(at), uint2(AIR_UP, AIR_FAR) - 2u);
    float2 f = at - float2(low);
    float3 takes = 0.0;
    bool known = gTick - facts.Load(OFF_AIR) <= 8u;
    [unroll] for (uint i = 0u; i < 4u; i++)
    {
        uint2 v = world.Load2(airAt(low.x + (i & 1u), low.y + (i >> 1)));
        known = and(known, (v.y >> 16) != 0u);
        takes += float3(f16tof32(v.x), f16tof32(v.x >> 16), f16tof32(v.y)) * (((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y));
    }
    if (!known) return false;
    left = exp(-takes * (away * 0.001));
    return all(isfinite(left));
}
// What the air on a way sends on of its own: the sky low down over there, if the sky shines into it. In a room it
// does not, and there the thousandth part of the sky outdoors is more than all the light there is: by day a glossy
// door was blue with it. What lies at the end of the way tells: outdoors hardly anything is so dark. "open": that the
// way begins outdoors. (No room is so long as the ways that need no telling.)
// Near by the haze is as light as the haze in the picture: in fog at night that is the light of the street's lamps, far more than the sky's. "seen": the way is
// the picture's own. Any other has to be outdoors for that as well.
#define HAZE_NEAR float2(150.0, 600.0)
float3 airLight(float3 d, float away, float3 left, float3 light, float open, float seen = 0.0)
{
    float3 sky = skyFine(float3(d.xy, 0.03 * length(d.xy) + 1e-4));
    float lit = saturate(lum(light) / max(0.02 * lum(sky), 1e-20));
    uint2 near = facts.Load2(OFF_AIR + 4u);
    float outdoors = max(open, smoothstep(40.0, 120.0, away)), glow = asfloat(near.x);
    if (glow > 0.0 && gTick - near.y <= AIR_KEPT)
        sky *= lerp(1.0, glow / max(lum(sky), 1e-20), max(outdoors, seen) * (1.0 - smoothstep(HAZE_NEAR.x, HAZE_NEAR.y, away)));
    return sky * (1.0 - left) * max(lit * lit, outdoors);
}
// What comes along a way, behind the air on it: that takes some and sends on what the sky
// has low down over there, which is nothing but such air for many kilometres. The title has
// its haze between the eye and a mirror, but none behind that: a skyline stood pale over
// the water and dark in it.
float3 hazed(float3 d, float away, float3 light, float open = 0.0)
{
    float3 left;
    return airLeft(d, away, left) ? light * left + airLight(d, away, left, light, open) : light;
}
// ------------------------------------------------- what the last picture shows
// What a mirror shows is mostly in the picture too, or was in the last one, and that knows best how
// it looks: with the glass of lamps that their own bulb lights, windows of rooms far away, and all
// materials whose rule is not known here. On a wet road at night these are nearly all there is to see. The rays
// say what is there and how far it is, the picture what comes from it: if it saw the place, not
// something before it, and the side that the mirror sees. Glass is in the rays' scene but not in the
// picture's depth: what lies a little behind the place counts as well. (The haze between the
// eye and the place is taken off again: the mirror has another.)
// "close": only what lies right there counts, for light and no mirror.
static bool gMatte = false; // all it found last looks the same from everywhere ("remember_matte", rr_decode.hlsl)
bool shownThen(float3 place, float3 n, bool close, out float3 light, bool glass = false)
{
    light = 0.0;
    uint3 of = facts.Load3(OFF_SHOWN + 80u);
    Camera c = factCamera(OFF_SHOWN);
    if (!SHOWN || any(of.xy != gFull) || gTick - of.z > 2u) return false;
    float3 p = place + (gCam.position - c.position);
    float3 yz = cross(c.y, c.z), zx = cross(c.z, c.x), xy = cross(c.x, c.y);
    float det = 1.0 / dot(c.x, yz), z = dot(p, xy) * det, long_ = length(p);
    if (!(z > 0.05) || !(dot(n, p) < -0.02 * long_)) return false;
    float2 uv = float2(dot(p, yz), -dot(p, zx)) * (det / z) * 0.5 + 0.5, rim = min(uv, 1.0 - uv);
    // (Near its edges only some of the rays ask it: there would be a line else.)
    if (!(min(rim.x, rim.y) > 0.05 * rnd())) return false;
    float2 at = uv * float2(gFull) - 0.5, f = frac(at);
    int2 base = int2(floor(at));
    float sum = 0.0, matte = 0.0, before = 0.03 + 0.004 * z, behind = close ? 0.03 + 0.01 * z : (glass ? 4.0 + 0.15 * z : 0.08 + 0.015 * z);
    [unroll] for (uint i = 0u; i < 4u; i++)
    {
        int2 q = clamp(base + int2(i & 1u, i >> 1), 0, int2(gFull) - 1);
        uint2 had = world.Load2(OFF_SHOWN + 96u + (uint(q.y) * gFull.x + uint(q.x)) * 8u);
        float2 to = (float2(q) + 0.5) / float2(gFull) * float2(2.0, -2.0) + float2(-1.0, 1.0);
        float far = asfloat(had.y);
        bool there = and(and(far > 0.0, far <= z + behind), dot(n, (c.x * to.x + c.y * to.y + c.z) * far - p) <= before);
        float w = select(there, ((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y), 0.0);
        light += unpack9(had.x) * w; sum += w;
        matte += select(had.y & 1u, w, 0.0);
    }
    gMatte = matte >= sum;
    if (!(sum > 0.2)) return false;
    light /= sum;
    // A mirror shows it as fine as the finished picture is, where all four pixels around the place have it. That picture stands still, while each frame's own
    // camera is a part of a pixel beside it.
    uint4 sharp = facts.Load4(OFF_SHOWN + 64u);
    [branch] if (!close && sum > 0.999 && sharp.y == of.z && sharp.x)
    {
        uint2 whole = uint2(sharp.x & 65535u, sharp.x >> 16);
        at = (uv + asfloat(sharp.zw) * float2(0.5, -0.5)) * float2(whole) - 0.5; f = frac(at); base = int2(floor(at));
        light = 0.0;
        [unroll] for (uint j = 0u; j < 4u; j++)
        {
            uint2 q = uint2(clamp(base + int2(j & 1u, j >> 1), 0, int2(whole) - 1));
            light += unpack9(world.Load(OFF_SHARP + (q.y * whole.x + q.x) * 4u)) * (((j & 1u) ? f.x : 1.0 - f.x) * ((j >> 1) ? f.y : 1.0 - f.y));
        }
    }
    light /= max(c.exposure, 1e-20);
    float3 left;
    bool misty = airLeft(p / long_, long_, left);
    // (Where the haze hides most of it, what is left when that is taken off is noise, and five times as much of it.)
    if (misty && lum(left) < 0.2 + 0.2 * rnd()) return false;
    if (misty) light = max(light - airLight(p / long_, long_, left, light, 0.0, 1.0), 0.0) / max(left, 0.2);
    return all(isfinite(light));
}
// For the log: whether what glows by its rule is as bright in the picture, and what is as bright as a lamp there without a rule. (The reference goes by the same rules.)
void glowTold(Hit h, float3 light)
{
    float3 seen;
    if (!shownThen(h.position, h.normal, true, seen)) return;
    uint number = recordWord(h.record, 0) >> 22, at = OFF_GLOWN + (number % GLOWN_N + (h.t > GLOWN_FAR ? GLOWN_N : 0u)) * 16u, had;
    uint2 both = uint2(clamp(float2(lum(light), lum(seen)) * gCam.exposure * 16.0, 0.0, 1e5));
    if (!glowing(number) && both.y < 256u) return;
    world.InterlockedCompareExchange(at, 0u, number + 1u, had);
    if (had && had != number + 1u) return;
    world.InterlockedAdd(at + 4u, 1u); world.InterlockedAdd(at + 8u, both.x); world.InterlockedAdd(at + 12u, both.y);
}
static uint gRays, gMissed;
static bool gDark = false; // the first way out of the scene counts for nothing
// ------------------------------------------------- what only the picture has
// Grass, small plants and thin things are drawn but not in the rays' scene:
// the first stretch of a ray looks for them in the picture's own depth.
static float3 gX, gY, gZ;
void axes(uint of = FACT_CAM) // or FACT_OLD
{
    gX = asfloat(facts.Load3(of + 64u)); gY = asfloat(facts.Load3(of + 80u)); gZ = asfloat(facts.Load3(of + 96u));
}
bool among(Pixel s, float3 o, float3 d, float u, out uint at, out float hitT)
{
    float far = clamp(0.06 * s.z, 0.3, 1.5);
    at = 0u; hitT = 0.0;
    // (All eight places are asked for at once, and the first that has something counts.)
    uint which[8];
    float far_[8], had[8], along[8];
    bool in_ = true;
    uint i;
    [unroll] for (i = 0; i < 8u; i++)
    {
        float k = (float(i) + u) / 8.0, t = far * k * sqrt(k) + 0.004;
        float3 p = o + d * t;
        float c = dot(p, gZ);
        float2 uv = float2(dot(p, gX), -dot(p, gY)) / max(c, 0.05) * 0.5 + 0.5;
        in_ = and(and(in_, c > 0.05), and(all(uv >= 0.0), all(uv < 1.0)));
        uint2 q = min(uint2(saturate(uv) * float2(gFull)), gFull - 1u);
        which[i] = q.y * gFull.x + q.x; along[i] = t;
        far_[i] = select(in_, c, 0.0); // (outside of the picture nothing is before it)
        had[i] = asfloat(world.Load(OFF_FG + which[i] * 16u));
    }
    bool found = false;
    [unroll] for (i = 8u; i-- > 0u;)
    {
        float gap = far_[i] - had[i];
        bool here = and(gap > 0.006 + 0.0025 * s.z, gap < 0.12 + 0.25 * along[i] + 0.004 * s.z);
        at = select(here, which[i], at);
        hitT = select(here, along[i], hitT);
        found = select(here, had[i] > 0.0, found);
    }
    if (!found) hitT = 0.0;
    return found;
}
bool among(Pixel s, float3 o, float3 d, float u, out uint at) { float hitT_; return among(s, o, d, u, at, hitT_); }
// Whether a ray from a place that is seen goes into a surface that is seen as well, within the first few centimetres. Things
// in the rays' scenes lie a little beside those of the picture: next to a wall that stands farther into the room there, a ray
// began inside of it, and a line of the carpet along its foot had the light of the lamps behind. The picture knows
// better: it has the wall in front of where the ray gets to, and the place it comes from before the wall. ("axes" of this frame.)
#define SEEN_REACH 0.08
bool intoSeen(float3 p, float3 d, float3 n, float most)
{
    float pixel = 2.0 * length(gCam.y) / float(gFull.y) * dot(p, gZ), far = min(SEEN_REACH + 1.5 * pixel, most), least = 0.003 + 0.6 * pixel;
    uint2 where[4];
    uint g[4];
    float deep[4];
    bool in_ = true, found = false;
    uint i;
    [unroll] for (i = 0u; i < 4u; i++)
    {
        float3 to = p + d * (far * 0.25 * float(i + 1u));
        float c = dot(to, gZ);
        float2 uv = float2(dot(to, gX), -dot(to, gY)) / max(c, 0.05) * 0.5 + 0.5;
        in_ = and(and(in_, c > 0.05), and(all(uv >= 0.0), all(uv < 1.0)));
        where[i] = min(uint2(saturate(uv) * float2(gFull)), gFull - 1u);
        deep[i] = select(in_, c, 0.0); // (outside of the picture nothing is before it)
        g[i] = world.Load(OFF_FG + (where[i].y * gFull.x + where[i].x) * 16u);
    }
    [unroll] for (i = 0u; i < 4u; i++)
    {
        float z = asfloat(g[i]), unused_;
        float3 to = p + d * (far * 0.25 * float(i + 1u)), it = viewRay(where[i]) * z, face = planeAt(where[i].y * gFull.x + where[i].x, unused_);
        // (What lies as the place itself does is the same surface.)
        found = or(found, and(and(and(z > 0.0, deep[i] > z), dot(face, n) < SAME_FACE), and(dot(it - to, face) > least, dot(it - p, face) < least)));
    }
    return found;
}
// What such a thing sends on: of the light it had, and of the sun if it has it.
bool isPlant(uint stuff) { return (stuff & (STUFF_VELVET | STUFF_PLANT)) == STUFF_PLANT; }
float3 plantLight(uint at, float3 e)
{
    uint stuff = world.Load(stuffAt(at));
    bool green = ((stuff >> 23) & 7u) == (gTick & 7u) && isPlant(stuff);
    uint4 sun = facts.Load4(48);
    if (sun.w)
    {
        float had = float(world.Load(OFF_SUN + at * 4u) & 255u) / 255.0;
        float nl = green ? 0.5 : max(dot(unpackNormal(world.Load(OFF_FG + at * 16u + 4u)), asfloat(sun.xyz)), 0.0);
        e += asfloat(facts.Load3(64)) * (nl * INV_PI * had * had);
    }
    return all(isfinite(e)) ? e * (green ? float3(0.09, 0.12, 0.04) : float3(0.14, 0.14, 0.14)) : 0.0;
}
float3 plantLight(uint at) { return plantLight(at, max(unpackHalf4(world.Load2(OFF_LIGHT + at * 8u)).rgb, 0.0) / max(gOld.exposure > 0.0 ? gOld.exposure : gCam.exposure, 1e-20)); }
// How much of the light all around gets to a pixel between blades and leaves,
// by the title's own measure and its own rule: a cone narrowed by a power of
// how open the place is. "wide" is that openness.
float opened(int2 id, float3 n, float z, out float wide, out float3 way)
{
    static const int2 beside[5] = { int2(0, 0), int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1) };
    float sum = 0.0, total = 0.0;
    way = 0.0;
    [unroll] for (uint i = 0; i < 5u; i++)
    {
        int2 q = clamp(id + beside[i], 0, int2(gFull) - 1);
        uint4 fg = world.Load4(OFF_FG + (uint(q.y) * gFull.x + uint(q.x)) * 16u);
        uint v = fg.w;
        float qz = asfloat(fg.x);
        float3 c = float3(v & 255u, (v >> 8) & 255u, (v >> 16) & 255u) / 127.5 - 1.0;
        float dw = i == 0u ? 1.0 : (qz > 0.0 ? exp(-abs(qz - z) / (0.015 + 0.01 * z)) : 0.0);
        float w = i == 0u ? 1.0 : (dot(c, n) > 0.0 ? (z > 0.0 ? 0.5 * dw : 0.8) : 0.0);
        sum += length(c) * w; total += w; way += c * w;
    }
    wide = saturate(sum / total);
    way = dot(way, way) > 1e-6 ? normalize(way) : n;
    float2 rule = asfloat(uint2(facts.Load(1008), facts.Load(1020)));
    if (!(rule.x > 0.5 && rule.x < 8.0 && rule.y > 0.0 && rule.y <= 1.0)) rule = float2(3.0, 0.97);
    float c = rule.y * (1.0 - pow(wide, rule.x));
    return 1.0 - c * c;
}
float opened(int2 id, float3 n, out float wide, out float3 way) { return opened(id, n, depthAt(id), wide, way); }
// ---------------------------------------------------- metal and gloss that is met
// What a way meets first shines as the title's own shading has it ("finished"): metal spreads no light, all else what its mirror
// leaves of it, and the lamps and the sun stand in it as highlights. One thing about it is not true: it is taken for no smoother than
// the way that came is wide (after the path space regularization of Kaplanyan and Dachsbacher 2013), or the few ways of a matte wall that
// find a lamp in some chrome would be white dots. What is not known to shine is matte. So is all that lies farther along a way, and
// all that the light cache is lit from: the cache holds light that is spread, and is asked for no other here.
struct Gloss
{
    bool on, lit;  // "lit": all light on it is counted, but for what its mirror shows
    float3 f0, to; // what it mirrors of light from straight ahead; the way back
    float rough;
};
static Gloss gGloss = (Gloss)0;
static float gFine = 1.0; // how wide the mirror's way is that went on from there
#define GLOSS_GOES 0.2    // what is no duller shows what is around it in a mirror, all else how light it is there
// What something of this colour mirrors of light from straight ahead, once "albedo" has said how it shines ("gSheen").
float3 glossOf(float3 a, float metal)
{
    float2 dark = asfloat(facts.Load2(OFF_GLOSS + 4u));
    float shows = dark.y > dark.x ? saturate((max(a.x, max(a.y, a.z)) - dark.x) / (dark.y - dark.x)) : 1.0;
    return lerp(saturate(0.04 * gSheen + 0.04) * shows, a, metal);
}
float glossAlpha(float spread) { return max(mirrorSpread(gGloss.rough), max(2.0 * spread, 0.004)); }
bool glossGoes(float spread) { return spread < 0.1 && bounces > 1u && mirrorSpread(gGloss.rough) <= GLOSS_GOES; }
// In 32 bits, for "goOn".
uint packGloss()
{
    uint3 c = uint3(sqrt(saturate(gGloss.f0)) * 255.0 + 0.5);
    return c.x | c.y << 8 | c.z << 16 | uint(saturate(gGloss.rough) * 127.0 + 0.5) << 24 | (gGloss.lit ? 1u << 31 : 0u);
}
void unpackGloss(uint v, float3 to)
{
    float3 c = float3(v & 255u, (v >> 8) & 255u, (v >> 16) & 255u) / 255.0;
    gGloss.on = true; gGloss.lit = (v >> 31) != 0u; gGloss.f0 = c * c; gGloss.to = to; gGloss.rough = float((v >> 24) & 127u) / 127.0;
}
// How much of an even light it mirrors: "whole" for a white mirror, and what of that is Schlick's white at a slant (fitted to the integral,
// within 0.05). "more": by how much light that meets several of its facets adds to it (Turquin 2019).
float3 glossWhole(float3 f0, float rough, float nv, out float3 more)
{
    float all_ = whole(rough, nv), white = pow(1.0 - nv, (6.0 * rough - 8.6) * rough + 5.7) * exp2(min(0.72 - 6.64 * rough, 0.0));
    more = 1.0 + f0 * (1.0 / all_ - 1.0);
    return saturate(lerp(f0, max(saturate(50.0 * max(f0.x, max(f0.y, f0.z))), f0), saturate(white / all_)) * all_ * more);
}
Pixel glossAt(float3 n, float alpha)
{
    Pixel s = (Pixel)0;
    s.n = n; s.g = n; s.back = gGloss.to; s.alpha = alpha; s.rough = sqrt(alpha); s.nv = max(dot(n, gGloss.to), 0.02);
    s.slant = stretch(s, alpha, s.back);
    return s;
}
// Its highlights, for "direct" and "glint".
void glossGlints(float alpha) { gShine = max(alpha, 0.03); gShineTo = gGloss.to; gShineF0 = gGloss.f0; gGlints = 0.0; }
// What is still to look for at a place that a mirror shows and that mirrors by itself: paint under its varnish, or water. One ray finds it, and one more
// the ground where water lies thin. "shadeHeavy" and the ways of glass do so last, for whichever of both their own ray met ("colour", "lead"): they
// hold all of "beyond" and "albedo" once for it, not twice, and no more than this at the time.
struct Look
{
    bool on, fine;         // "fine": of the sky it has what the eye would see
    uint ways;             // none: only the sky is there
    float3 from, way;
    float begin, end, wide; // "wide": by how much the way widens
    float3 down;           // water: the way through it
    float t;               // and how far away it is
    float3 share;          // how much of what is found it shows
    float3 falls, sky;     // water: what its own colour sends on of the light there, and of the sky's if nothing is in the way
};
#if defined(HEAVY) || defined(SHOWS_SEA)
#define LOOKS_LAST
static Look gLook = (Look)0;
#endif
#define SEA_TAKES (float3(0.50, 0.07, 0.08) + 0.40) // as "under" has it (glass.hlsl)
#define SEA_OWN float3(0.03, 0.09, 0.11) // what the deep sends back of the light that falls on it
float3 lookOn(Look k)
{
    float3 above = 0.0, own = SEA_OWN, left = 1.0;
    bool open_ = true;
    uint oldSees = gSees, what, level;
    gSees = MIRROR_SEES;
    [loop] for (uint i = 0u; i < k.ways; i++)
    {
        bool down = i != 0u;
        gRays++;
        Hit q = beyond(k.from - float3(0.0, 0.0, down ? 0.02 : 0.0), down ? k.down : k.way, down ? 0.002 : k.begin, down ? 12.0 : k.end);
        if (!down) left = panes();
        if (!q.kind) continue;
        float3 b = albedo(q, down ? 0.05 + 0.002 * k.t : 0.01 + k.wide * q.t, what);
        if (down)
        {
            float3 takes = exp(-SEA_TAKES * (2.0 * q.t));
            own = own * (1.0 - takes) + takes * b;
            continue;
        }
        open_ = false;
        above = glow(q, k.way);
        float size = cellSize(length(q.position), level);
        Lit c = lightOn(q.position, q.normal, size, level);
        if (c.known) above += b * INV_PI * c.all;
    }
    gSees = oldSees;
    if (open_ && k.way.z >= 0.0) above = k.fine ? skyFine(k.way) : aired(k.from, k.way, 10000.0, skyLight(k.way), 0.0);
    float3 all_ = k.share * left * above + own * (k.falls + (open_ ? k.sky : 0.0));
    return all(isfinite(all_)) ? max(all_, 0.0) : 0.0;
}
// What the varnish of a painted thing, or its metal, shows to whoever looks at
// it in a mirror: dual-layer dielectric clearcoat (F0 = 0.04) over attenuated
// metallic/paint base, with unbiased stochastic lobe selection (1 ray) and dual-lobe sun highlight.
// Energy conservation: fCoat + (1 - fCoat) * fBase <= 1.0 per channel at every angle.
float3 varnish(Hit h, float3 d, float3 a, float2 finish, float2 clearcoat, out float3 coat, out Look k_)
{
    float nv = saturate(-dot(h.normal, d)), baseRough = saturate(finish.y), baseAlpha = max(baseRough * baseRough, 0.02);
    float coatW = saturate(clearcoat.x), coatRough = clamp(clearcoat.y, 0.02, 1.0), coatAlpha = max(coatRough * coatRough, 0.004);
    float k5 = pow(1.0 - nv, 5.0);
    float fCoat = coatW * (0.04 + 0.96 * k5);
    float underT = 1.0 - fCoat;
    float3 fBase = lerp(0.04, a, saturate(finish.x));
    fBase += (max(1.0 - baseRough, fBase) - fBase) * k5;
    float3 fBaseEff = underT * fBase;
    float3 fTotal = saturate(fCoat.xxx + fBaseEff);
    coat = fTotal;
    // Unbiased stochastic lobe pick between dielectric clearcoat and underlying metallic/paint base.
    float baseL = lum(fBaseEff);
    float pCoat = coatW > 0.01 ? (baseL > 1e-4 ? clamp(fCoat / (fCoat + baseL), 0.1, 0.9) : 1.0) : 0.0;
    bool pickCoat = pCoat > 0.0 && rnd() < pCoat;
    float lobeRough = pickCoat ? coatRough : baseRough;
    float lobeAlpha = pickCoat ? coatAlpha : baseAlpha;
    float3 lobeShare = pickCoat ? (fCoat / max(pCoat, 1e-4)).xxx : (fBaseEff / max(1.0 - pCoat, 1e-4));
    // Polished paint is a mirror; what is dull sends each way its own share, as a facet of it lies.
    float3 t, k;
    frame(h.normal, t, k);
    float3 lean_ = facet(float3(-dot(d, t), -dot(d, k), max(nv, 0.02)), max(mirrorSpread(lobeRough), 1e-5).xx, rnd2());
    float3 o = h.position + h.normal * 0.012, r = reflect(d, t * lean_.x + k * lean_.y + h.normal * lean_.z), light = 0.0;
    uint4 sun = facts.Load4(48);
    float3 l = asfloat(sun.xyz), m = normalize(l - d);
    float nl = dot(h.normal, l);
    if (sun.w && nl > 0.0)
    {
        float nh = saturate(dot(h.normal, m)), lh = saturate(dot(l, m));
        float saBase = max(baseAlpha, 0.06), a2Base = saBase * saBase, eBase = nh * nh * (a2Base - 1.0) + 1.0;
        float gBase = min(a2Base * INV_PI * nl / max(eBase * eBase * 4.0 * lh * lh, 1e-6), 3.0);
        float saCoat = max(coatAlpha, 0.03), a2Coat = saCoat * saCoat, eCoat = nh * nh * (a2Coat - 1.0) + 1.0;
        float gCoat_ = coatW > 0.01 ? min(a2Coat * INV_PI * nl / max(eCoat * eCoat * 4.0 * lh * lh, 1e-6), 6.0) : 0.0;
        float3 specSun = fBaseEff * gBase + fCoat.xxx * gCoat_;
        if (most(specSun) > 0.01 && sunny(o, inSun(l)))
            light += specSun * asfloat(facts.Load3(64)) * cloudAt(h.position + gCam.position - asfloat(facts.Load3(80))) * panes();
    }
    k_ = (Look)0;
    k_.on = dot(r, h.normal) > 0.0; k_.fine = lobeRough < 0.35;
    k_.ways = 1u; k_.from = o; k_.way = r; k_.end = reach; k_.wide = 0.05 + 0.5 * lobeAlpha; k_.share = lobeShare;
    return light;
}
// What water shows to whoever looks at it in a mirror: the sky and what stands around it, off its
// waves; the ground where it is shallow; its own colour where it is deep. "there": it was met. If
// not it is the sea beyond all that the rays' scene holds, and only the sky is over it. This is the
// sun's glitter alone; the rest is for "lookOn".
#define SEA_SLOPE 0.11 // how steep its waves are
#define SEA_FAR 4900.0 // how far away that beyond is, for the haze before it ("airLeft")
bool ofWater(uint record) { return isWater(recordWord(record, 0)); }
float3 sea(float3 p, float3 d, float t, bool there, out Look k_)
{
    uint4 sun = facts.Load4(48);
    float3 up = float3(0.0, 0.0, 1.0), l = asfloat(sun.xyz), day = 0.0;
    if (sun.w && l.z > 0.0) day = asfloat(facts.Load3(64)) * cloudAt(p + gCam.position - asfloat(facts.Load3(80)));
    float2 u = rnd2();
    float lean = SEA_SLOPE * sqrt(-log(max(1.0 - u.x, 1e-4)));
    float3 n = normalize(float3(lean * cos(2.0 * PI * u.y), lean * sin(2.0 * PI * u.y), 1.0)), r = reflect(d, n);
    r = normalize(float3(r.xy, max(abs(r.z), 0.01)));
    float k = 1.0 - saturate(max(-dot(d, n), 0.0)), f = 0.02 + 0.98 * k * k * k * k * k;
    uint level;
    Lit c = (Lit)0;
    if (there)
    {
        float size = cellSize(length(p), level);
        c = lightOn(p, up, size, level);
    }
    // The sun's glitter, as wide as the waves are steep. One ray says whether the sun gets there, for
    // that and for what the cell does not know yet: a pool under a roof flashed as it came in sight.
    float g = 0.0;
    if (any(day > 0.0))
    {
        float3 h = normalize(l - d);
        float a2 = SEA_SLOPE * SEA_SLOPE, e = h.z * h.z * (a2 - 1.0) + 1.0, m = 1.0 - saturate(dot(l, h));
        g = min(a2 * INV_PI / (e * e) * 0.25 / max(-d.z, 0.05) * (0.02 + 0.98 * m * m * m * m * m), 8.0);
        [branch] if (there && (g > 0.01 || !c.known)) { if (sunny(p + up * 0.02, inSun(l))) day *= panes(); else day = 0.0; }
    }
    if (g > 0.01) g /= max(f, 0.02); else g = 0.0;
    // What it mirrors, and (from the water itself: some lies thin) the ground below.
    k_ = (Look)0;
    k_.on = true; k_.fine = true;
    k_.ways = there ? (t < 800.0 ? 2u : 1u) : 0u;
    k_.from = p + up * 0.02; k_.way = r; k_.begin = 0.003; k_.end = min(reach, 600.0); k_.wide = 0.15;
    k_.down = refract(d, up, 0.75); k_.t = t;
    k_.share = f;
    // All the light that falls on it.
    k_.falls = (1.0 - f) * INV_PI * (c.known ? c.all : day * max(l.z, 0.0));
    if (!c.known) k_.sky = (1.0 - f) * 0.5 * (skyLight(up) + skyLight(normalize(float3(-l.xy, 0.5))));
    return f * g * day;
}
// How much light leaves, curtains, lampshades and frosted glass let through ("matter"), and how much less then comes back of what shines on the front: the title's own
// formulas.
float throughOf(float thin)
{
    float a = saturate(thin + thin), e = exp2((a * a * 0.0913707 - 0.0961797) / max(0.2 * thin, 1e-4));
    return thin > 0.0 ? 0.75 * e * (e * e + 3.0) : 0.0;
}
float frontOf(float thin) { return 1.0 - 0.6 * saturate(thin + thin); }
// "throughOf" is what a lamp right behind it gives if it lets light through evenly. What lets more of it through than half sends it on the way it came: seen against the
// lamp it glows, and from everywhere else it is several times as dark ("straightOn", "eye": the cosine between the way to the lamp and the way to the eye). The
// title has both so (2561af9577c47289).
float aheadOf(float thin) { return 0.9 * saturate(thin + thin - 1.0); }
// Of the light from all around behind it the title takes a third of that, near enough (940c2635dc1312f4: INV_PI of the mean of what is there): a leaf sends on about
// as much as it throws back. With all of it bushes and trees in the shade shone three to four times too bright.
#define AROUND_THROUGH INV_PI
float straightOn(float ahead, float eye)
{
    float a = ahead * ahead, b = max(1.0 + a + 2.0 * ahead * eye, 1e-4);
    return (1.0 - 0.9204 * ahead) * (2.0 + (1.0 - a) / (b * sqrt(b))) / 3.0;
}
// Leaves that a ray meets take the light by the same rules as those that are seen: trees in a window or in paint were too bright on the side of the sun and too dark
// against it. How thin they are is not known there: as thin as the plants in the picture are on the whole (OFF_LEAVES).
float leafThin() { float v = asfloat(facts.Load(OFF_LEAVES + 8u)); return v > 0.0 && v <= 1.0 ? v : 0.5; }
// How much of a lamp's light goes through what is thin at all: its maker says so for each (2561af9577c47289: bits 16 to 23 of the word at 60 of its record).
float sendsThrough(uint i) { return float(world.Load(OFF_BEAM + i * 32u + 28u) & 255u) / 255.0; }
// What lets light through: how much of a lamp's behind it, how much less then comes back of one before it, and how much keeps its way ("straightOn").
struct Sheet { float3 through; float front, ahead; };
Sheet noSheet() { Sheet s; s.through = 0.0; s.front = 1.0; s.ahead = 0.0; return s; }
Sheet sheetAs(float thin) { Sheet s; s.through = throughOf(thin).xxx; s.front = frontOf(thin); s.ahead = aheadOf(thin); return s; }
// Of the place met last.
static Sheet gSheet = { float3(0.0, 0.0, 0.0), 1.0, 0.0 };
static bool gLeaf = false; // it is a leaf
static bool gVehicle = false; // it is a moving vehicle (skip light cache)
// Curtains, lampshades and awnings that a ray meets do so as well: a room with its curtains drawn has its daylight from them. How thin one is only the title's picture
// says ("matter"), so where one is seen near it is kept, by its material and its picture ("sheetSeen"); what was never seen is as good as a wall.
// Only what hangs in the air, though: the title has the same number for a wall's wood or tiles, where it does nothing, for a lamp behind a wall lights it for nobody.
// So each time it is asked what is behind ("alone"), and what stands free less often than SHEET_FREE of the times is a wall. (The partition before a bath let the bath's
// daylight through: a dark room was twice as light as it is, and its ceiling glowed along it.)
#define CLOTH_MOST 3.0
#define SHEET_FREE 0.3
float3 throughClothOf(uint slot, float thick)
{
    uint at = OFF_CLOTH + (slot ? 0u : 32u);
    float3 colour = asfloat(world.Load3(at)), how = asfloat(world.Load3(at + 16u));
    float left = saturate(1.0 - thick);
    float3 e = exp2(-0.48089835 * lerp(how.y, how.z, left > 0.0 ? pow(left, how.x) : 0.0) / max(colour, 1e-4)), t = 0.75 * e * (e * e + 3.0);
    return any(colour > 0.0) && all(isfinite(t)) ? t : 0.0;
}
uint2 sheetKey(uint record, uint head) { uint k = hash32(recordWord(record, 52) * 0x9e3779b1u + (head >> 22)); return uint2(OFF_SHEETS + (k >> 22) * 8u, k << 8); }
Sheet sheetOf(uint record)
{
    uint head = recordWord(record, 0);
    if ((head & 7u) != 0u) return noSheet(); // (people, vehicles, plants)
    uint2 key = sheetKey(record, head);
    uint2 both = world.Load2(key.x);
    uint v = both.x;
    float thin = float((v >> 1) & 127u) / 127.0;
    if (((v ^ key.y) >> 8) || !(thin > 0.02) || float((both.y >> 16) & 255u) < SHEET_FREE * 255.0) return noSheet();
    if (!(v & 1u)) return sheetAs(thin);
    Sheet s = noSheet();
    float3 cloth = throughClothOf(both.y >> 31, float((both.y >> 24) & 127u) / 127.0);
    s.through = any(cloth > 0.0) ? cloth : (thin * CLOTH_MOST).xxx;
    return s;
}
// Second layers (varnished wood, wet ground) learned from primary pixels ("paint" / "secondLayer") for secondary ray hits (Point 7 step 5).
struct Coat { float weight, rough, f0; bool water; };
Coat noCoat() { Coat c = { 0.0, 1.0, 0.04, false }; return c; }
uint2 coatKey(uint record, uint head) { uint k = hash32(recordWord(record, 52) * 0x9e3779b1u + (head >> 22)); return uint2(OFF_COATS + (k >> 24) * 8u, k << 8); }
void coatSeen(uint record, bool hasCoat, float rough, bool water, float by)
{
    uint head = recordWord(record, 0);
    uint fam = head & 7u;
    if ((fam != 0u && fam != 4u) || carPart(head >> 22)) return;
    uint2 key = coatKey(record, head);
    uint2 was = world.Load2(key.x);
    bool same = ((was.x ^ key.y) >> 8) == 0u && (was.y & 1023u) == (head >> 22);
    if (!hasCoat && !same) return;
    float share = same ? float((was.y >> 10) & 63u) / 63.0 : 0.25;
    float r = same ? float((was.x >> 1) & 127u) / 127.0 : rough;
    bool w = hasCoat ? water : (same && (was.x & 1u) != 0u);
    if (hasCoat) r = same ? lerp(r, rough, 1.0 / 8.0) : rough;
    share = lerp(share, hasCoat ? 1.0 : 0.0, hasCoat ? 1.0 / 8.0 : 1.0 / 4.0);
    uint r7 = min(uint(saturate(r) * 126.0 + by), 127u);
    uint s6 = min(uint(saturate(share) * 62.0 + by), 63u);
    uint tick16 = hasCoat ? (gTick & 0xffffu) : (same ? (was.y >> 16) : (gTick & 0xffffu));
    world.Store2(key.x, uint2(key.y | (r7 << 1) | (w ? 1u : 0u), (head >> 22) | (s6 << 10) | (tick16 << 16)));
}
Coat coatOfHit(uint record)
{
    if (!WET || !GLOSSY) return noCoat();
    uint head = recordWord(record, 0);
    uint fam = head & 7u;
    if ((fam != 0u && fam != 4u) || carPart(head >> 22)) return noCoat();
    uint2 key = coatKey(record, head);
    uint2 both = world.Load2(key.x);
    if (((both.x ^ key.y) >> 8) != 0u || (both.y & 1023u) != (head >> 22)) return noCoat();
    uint age = (gTick - (both.y >> 16)) & 0xffffu;
    float share = float((both.y >> 10) & 63u) / 63.0;
    if (age > 120u || share < 0.35) return noCoat();
    Coat c;
    c.water = (both.x & 1u) != 0u;
    c.rough = clamp(float((both.x >> 1) & 127u) / 127.0, 0.02, 0.85);
    c.f0 = c.water ? 0.02 : 0.04;
    c.weight = saturate((share - 0.35) / 0.45);
    return c;
}
// What the place a way has met gives by itself: its glow, and all the light the
// cache has there (true: the way ends). "spread" is how wide the ray is a metre
// away; "behind" what the sun adds through a leaf if nothing hides it from it.
// Light that has bounced twice needs no such care ("gCoarse", cache.hlsli):
// neither what a cell gets nor what a way finds after its first place.
// ("goOn" is never at the first place of a way: it needs none of that.)
// (The light in the haze is soft: it needs no more than two.)
#ifdef HAZE
#define BOUNCES min(bounces, 2u)
#else
#define BOUNCES (TRIES(32u) ? min(bounces, 3u) : bounces)
#endif
#ifdef GOING
#define FIRST(b) false
#else
#define FIRST(b) ((b) == 0u)
#endif
static float3 gGlows; // what the last place met gives off by itself
#ifdef LENSES
static float3 gShown; // and what a sharp way's first place shows by itself or in the picture: no chance is in that
#endif
static uint gWhy = 0u; // why a way does not end at the place met, for the log ("toDo")
static uint gFlat; // whether that is part of a pane that may throw the sun (1), and mirrors where it was met (2): "mirrorLike"
static bool gFromPlace = false; // the way comes from a place that asks such panes for the sun
#ifdef HAZE
// What brought the most light, for the log (OFF_PURE): its sort, where, and what the cache had there.
static bool gTells = false;
static float gToldMost;
static uint gToldFrom;
static float3 gToldAt, gToldHad;
void told(float3 light, uint from, float3 at, Lit had)
{
    if (!gTells || !(most(light) > gToldMost)) return;
    gToldMost = most(light); gToldFrom = from; gToldAt = at;
    gToldHad = float3(most(max(had.all - had.rest, 0.0)), most(had.rest), length(at));
}
#define TOLD(light, from, h, had) told(light, (from) | (gTells ? recordWord((h).record, 0) >> 22 << 8 : 0u), (h).position, had);
#else
#define TOLD(light, from, h, had)
#endif
#ifdef HAZE
static bool gSpotless = false; // what glows and is known as a spot has ways of its own to the haze ("mist"): it does not count here
uint spotHit(Hit h);
#endif
// Where nobody knows whether who asks is in there or out there ("gInner"), what is as bright as the day in a picture that is not is no cell's to say: the way looks
// itself for the sun and goes on, as it does in corners. (Outdoors nothing is so far from what is usual there, and at night no light is.)
#define CELL_BRIGHT 16.0 // times what is usual in the picture
#define CELL_DAY 0.01    // of what the sun gives
bool asTheDay(float3 light)
{
    float sun = facts.Load(60) ? lum(asfloat(facts.Load3(64))) : 0.0;
    return sun > 5000.0 && lum(light) > max(CELL_DAY * sun, CELL_BRIGHT * PI * gLevel / max(gCam.exposure, 1e-20));
}
// But a cell that has nearly all the sun can give lies out there as a whole, and is believed: most ways out of a window end on such ground.
#define CELL_SUNNY 0.75
bool sunnyAll(float3 place, float3 n, Lit l)
{
    float nl = dot(n, asfloat(facts.Load3(48)));
    if (!(nl > 0.05)) return false;
    return lum(max(l.all - l.rest, 0.0)) > CELL_SUNNY * nl * lum(asfloat(facts.Load3(64))) * cloudAt(place + gCam.position - asfloat(facts.Load3(80)));
}
// From in there a cell that lies partly in the sun is no better: the sill of a window has the sun on its outer edge, its cell a little of that all over, and the tub behind
// a curtain, which sees the inner edge alone, was three times as light as it is. So a way from there looks itself where more comes straight than is usual in the picture
// and less than the whole sun. (What lies all in the shade or all in the sun is believed: that is nearly all there is out there.)
#define CELL_PART 0.002 // of what the sun gives
bool sunnyPart(float3 place, float3 n, Lit l)
{
    float sun = lum(asfloat(facts.Load3(64))), straight = lum(max(l.all - l.rest, 0.0));
    return dot(n, asfloat(facts.Load3(48))) > 0.05 && straight > max(CELL_PART * sun, 2.0 * PI * gLevel / max(gCam.exposure, 1e-20)) && !sunnyAll(place, n, l);
}
// What was found out about the place before counts no more. (Who compiles this does not see that all of it is worked out anew before it is asked for: a program that
// goes from place to place kept it for each pixel all the way, through the longest part of its work.)
void forget()
{
    gGloss = (Gloss)0; gGlints = 0.0; gShineTo = 0.0; gShineF0 = 0.0; gShines = 0.0; gSheen = 0.0; gFinish = 0.0; gCoat = 0.0; gGlows = 0.0; gSheet = noSheet(); gLeaf = false; gVehicle = false;
}
bool isVehicle(uint record) { uint head = recordWord(record, 0); return (head & 7u) == 2u || carPart(head >> 22); }
bool meet(Hit h, float3 d, uint b, float spread, inout float3 through, inout float3 light, out float3 behind)
{
    forget();
    uint what, level;
    float foot = (FIRST(b) && spread < 0.1 ? 0.0015 : 0.004) + (FIRST(b) ? spread : gFine < 0.1 ? gFine : 0.15) * h.t, size = cellSize(length(h.position), level);
    gAsks = GLOSSY;
    // (Its colour is read finer than the way is wide: at two metres that is 30 cm, four levels coarser than the reference reads, and a picture that has the colours of
    // several things side by side is one mud there. Many ways to one place make up for the grain.)
    float3 a = albedo(h, min(foot, 0.004 + 0.02 * h.t), what), came = through, even = 0.0, more = 1.0;
    bool shines_ = gAsks && gFinished, dimmed = false;
    gGloss.on = shines_ && FIRST(b) && !gCoarse && spread < 0.3;
    gAsks = false;
    bool painted_ = gVarnish && FIRST(b) && spread < 0.1;
    float2 finish = gFinish;
    float2 carCoat = gCoat;
    gGlows = glow(h, d);
#ifdef LENSES
    if (FIRST(b)) gShown = gGlows;
    [branch] if (b == 0u) gGlows += lens(h, a);
#endif
#ifdef HAZE
    if (gSpotless && FIRST(b) && any(gGlows > 0.0) && spotHit(h) != 0xffffffffu) gGlows = 0.0;
#endif
    light += through * gGlows;
    TOLD(through * gGlows, 1u, h, (Lit)0)
    // A wide way that went farther than a cell is large takes all the light
    // the cache has there. In corners, and where a mirror shows more than
    // the cells do, it looks itself for the sun and the lamps and goes on. (A
    // mirror's way that is as wide as a cell where it ends shows no more: what
    // it shows is five times as wide as "foot" says, to half its height.)
    bool vehicle = isVehicle(h.record);
    gVehicle = vehicle;
    bool wide = !FIRST(b) || spread >= 0.1, all_ = !vehicle && (gCoarse || (wide ? h.t : foot) * (wide ? 1.0 : 3.0) > size * (1.0 + rnd()));
    // Leaves with the sun behind them glow: it comes through, yellower.
    behind = 0.0;
    bool leaf = gCut && a.g > 1.2 * a.b && a.g > 0.75 * a.r;
    gLeaf = leaf;
    gSheet = noSheet();
    if (leaf) gSheet = sheetAs(leafThin()); else if (!gVarnish) gSheet = sheetOf(h.record);
    if (leaf)
    {
        uint4 sun = facts.Load4(48);
        float back = -dot(h.normal, asfloat(sun.xyz));
        if (sun.w && back > 0.0)
            behind = through * a * float3(0.9, 1.0, 0.5) * asfloat(facts.Load3(64)) *
                (back * INV_PI * cloudAt(h.position + gCam.position - asfloat(facts.Load3(80))) * gSheet.through * straightOn(gSheet.ahead, -dot(d, asfloat(sun.xyz))));
    }
    Coat topCoat = noCoat();
    if (gVarnish && carCoat.x > 0.01) { topCoat.weight = carCoat.x; topCoat.rough = carCoat.y; topCoat.f0 = 0.04; topCoat.water = false; }
    else if (!gVarnish && !leaf && gKnown) topCoat = coatOfHit(h.record);
    bool hasTopCoat = topCoat.weight > 0.01;
    if (hasTopCoat && !gGloss.on && !painted_ && FIRST(b) && !gCoarse && spread < 0.3 && GLOSSY) gGloss.on = true;
    gGloss.on = gGloss.on && !painted_ && !any(behind > 0.0);
    gFlat = gGloss.on && spread >= 0.1 && mirrorLike(h) ? (min(shines_ ? finish.y : 1.0, hasTopCoat ? topCoat.rough : 1.0) < MIRROR_ROUGH ? 2u : 1u) : 0u;
    gSunApart = gFromPlace && gFlat == 2u;
    // (What is painted first and by itself: the ray to what stands in its varnish ("lookOn") is where the most is held at once.)
    [branch] if (painted_)
    {
        float3 coat;
        Look k;
        light += came * varnish(h, d, a, finish, carCoat, coat, k);
        k.share *= came;
#ifdef LOOKS_LAST
        gLook = k;
#else
        if (k.on) light += lookOn(k);
#endif
        through *= a * (1.0 - saturate(finish.x)) * (1.0 - most(coat));
    }
    else
    {
        float nv = saturate(-dot(h.normal, d));
        float3 coatEven = 0.0, coatMore = 1.0;
        if (hasTopCoat && !leaf) coatEven = glossWhole(topCoat.f0.xxx, clamp(topCoat.rough, 0.02, 1.0), nv, coatMore) * topCoat.weight;
        float underT = saturate(1.0 - most(coatEven));
        [branch] if (gGloss.on)
        {
            gGloss.lit = false; gGloss.to = -d;
            if (shines_)
            {
                float3 baseF0 = glossOf(a, finish.x);
                float baseR = finish.y;
                gGloss.rough = baseR;
                gGloss.f0 = baseF0;
                float3 baseEven = glossWhole(baseF0, sqrt(glossAlpha(spread)), nv, more);
                if (hasTopCoat)
                {
                    float3 baseEff = underT * baseEven;
                    float wCoat = lum(coatEven), wBase = lum(baseEff);
                    gGloss.f0 = saturate(topCoat.f0.xxx * topCoat.weight + underT * baseF0);
                    gGloss.rough = lerp(baseR, topCoat.rough, saturate(wCoat / max(wCoat + wBase, 1e-4)));
                    even = saturate(coatEven + baseEff);
                    more = lerp(more, coatMore, saturate(wCoat / max(wCoat + wBase, 1e-4)));
                    a *= (1.0 - finish.x) * underT * (1.0 - most(baseEven));
                }
                else
                {
                    even = baseEven;
                    a *= (1.0 - finish.x) * (1.0 - most(baseEven));
                }
            }
            else
            {
                // Learned second layer (varnished wood / wet ground) over a matte base.
                gGloss.f0 = saturate(topCoat.f0.xxx * topCoat.weight);
                gGloss.rough = topCoat.rough;
                even = glossWhole(gGloss.f0, sqrt(glossAlpha(spread)), nv, more);
                a *= 1.0 - most(even);
            }
        }
        // Every other place sends that on with its colour, as much of it as goes all around: matte, a brown room gave back a twentieth less of its light at each step,
        // and more of its blue, for what mirrors has no colour. (Not leaves, which the sun comes through. A pane that throws the sun mirrors the rest alone: "thrownOn"
        // has the sun.)
        else if ((shines_ || hasTopCoat) && !leaf)
        {
            float metal = shines_ ? saturate(finish.x) : 0.0, rough = shines_ ? clamp(finish.y, 0.06, 1.0) : 1.0;
            float3 baseEven = shines_ ? glossWhole(glossOf(a, metal), rough, nv, more) : 0.0;
            even = saturate(coatEven + underT * baseEven);
            a *= (1.0 - metal) * underT * (1.0 - most(baseEven));
            dimmed = min(rough, hasTopCoat ? topCoat.rough : 1.0) < MIRROR_ROUGH && mirrorLike(h);
            if (!dimmed) a += even;
        }
        through *= a;
    }
    gWhy = wide ? 0u : 1u;
#ifndef GOING
    // The other side of a corner or a fold stands in the last picture, with all its light: that is closer to it than what three more rays find. (Not what
    // mirrors: it has another light for the eye than for the place beside it.)
    float3 seen;
    [branch] if (!all_ && !vehicle && wide && b == 0u && !painted_ && gFlat == 0u && !any(gGlows > 0.0) && !any(behind > 0.0) && (!shines_ || (finish.x < 0.5 && finish.y > 0.5))
        && shownThen(h.position, h.normal, true, seen)) { light += came * seen; return true; }
#endif
    // What comes through a curtain is what the cache has on its other side.
    [branch] if (!leaf && any(gSheet.through > 0.01))
    {
        gOtherSide = true;
        Lit l = lightOn(h.position, -h.normal, size, level);
        gOtherSide = false;
        float3 on_ = gSheet.through * (max(l.all - l.rest, 0.0) * straightOn(gSheet.ahead, facts.Load(60) ? -dot(d, asfloat(facts.Load3(48))) : dot(d, h.normal)) + l.rest * AROUND_THROUGH);
        if (l.known) light += through * INV_PI * on_;
        TOLD(through * INV_PI * on_, 2u, h, l)
    }
    if (!all_) return false;
    Lit l = lightOn(h.position, h.normal, size, level);
    gWhy = l.known ? 2u : 3u;
    if (l.known && b + 1u < BOUNCES && (gInner ? gInner == 1u && sunnyPart(h.position, h.normal, l) : asTheDay(l.all) && !sunnyAll(h.position, h.normal, l))) return false;
    // (From behind a leaf as much comes as from before.)
    float3 on_ = max(l.all - l.rest, 0.0) * gSheet.front + l.rest * (leaf ? 1.0 + AROUND_THROUGH * gSheet.through : 1.0.xxx);
    if (l.known) light += through * INV_PI * on_ + (dimmed ? came * even * INV_PI * l.rest : 0.0);
    TOLD(through * INV_PI * on_, 2u, h, l)
    [branch] if (l.known && gGloss.on)
    {
        // What comes straight is the sun, as much as that can give, and else the lamps. The sun stands there as a highlight, all else is
        // mirrored evenly: but if a mirror shows something smooth, its way goes on to what is around that.
        uint4 sun = facts.Load4(48);
        float3 straight = max(l.all - l.rest, 0.0), of = 0.0;
        float nl = dot(h.normal, asfloat(sun.xyz));
        if (sun.w && nl > 0.0)
        {
            of = asfloat(facts.Load3(64)) * (nl * cloudAt(h.position + gCam.position - asfloat(facts.Load3(80))));
            of *= saturate(lum(straight) / max(lum(of), 1e-20));
            glossGlints(glossAlpha(spread));
            if (!gSunApart) light += came * more * glint(h.normal, asfloat(sun.xyz), 0.0) * of;
            gShine = 0.0;
        }
        gGloss.lit = glossGoes(spread); gWhy = 4u;
        light += came * even * INV_PI * (max(straight - of, 0.0) + (gGloss.lit ? 0.0 : l.rest));
        return !gGloss.lit;
    }
    return l.known;
}
// From a place the cache does not know: the sun and the lamps on it, and where
// the way goes from there (false: nowhere).
// From how much on a mirror is soft: the noise of single ways is evened in it, but not that of
// the cells, that go up and down each on its own. On a floor near a wall its foot came and went
// in patches as large as they are. ("goOn" sets it lower; panes and water are as they were.)
#define SOFT_MIRROR 0.02
static float gSoft = 0.1;
#ifdef WATER
static float3 gLitThere = 0.0; // what the sun and the lamps add at a way's first place ("waterMix")
#endif
bool onward(Hit h, uint b, float spread, bool vehicle, inout float3 through, inout float3 light, out float3 o, out float3 d)
{
    o = h.position + h.normal * 0.012; d = h.normal; gFine = 1.0;
    // (Of a way that shines "through" is what is spread of the light that comes to it, no more: it was whole when it came there.)
    bool glossy = b == 0u && gGloss.on, goes = glossy && glossGoes(spread);
    Pixel s = (Pixel)0;
    float3 even = 0.0, more = 1.0;
    // A path that ends right beside a lamp is a rare bright dot: it takes the light around there, as far as the path is wide.
    float close = (b == 0u ? min(spread, 0.08) : 0.1) * h.t;
    // What a mirror shows is looked at closely: two lamps each time, and what
    // bounces there as the cache has it, not one way's luck.
    gWorth = lum(through) * INV_PI * gCam.exposure / gLevel;
    gMirrored = b == 0u && spread < 0.1;
    bool shown = b == 0u && spread < gSoft;
    [branch] if (glossy)
    {
        s = glossAt(h.normal, glossAlpha(spread));
        even = glossWhole(gGloss.f0, s.rough, s.nv, more);
        glossGlints(s.alpha);
        gWorth += lum(gGloss.f0 * more) * min(0.08 / (gShine * gShine), GLINT_MOST) * gCam.exposure / gLevel;
    }
    float3 straight = 0.0;
    if (!(glossy && gGloss.lit)) straight = through * INV_PI * direct<2>(h.position, h.normal, shown ? 2u : 1u, min(close * close, 1.0));
    straight *= gSheet.front;
    if (gLeaf) through *= 1.0 + AROUND_THROUGH * gSheet.through;
    light += straight;
    TOLD(straight, 3u, h, (Lit)0)
    if (glossy) light += gGlints * more;
#ifdef WATER
    if (b == 0u) gLitThere = straight + (glossy ? gGlints * more : 0.0);
#endif
    gShine = 0.0;
    gWorth = 0.0; gMirrored = false;
    if (b + 1u >= BOUNCES) return false;
    if (goes && gGloss.lit) through = 0.0;
    else if (shown && !vehicle)
    {
        uint level;
        float size = cellSize(length(h.position), level);
        Lit l = lightOn(h.position, h.normal, size, level);
        // A cell alone is worth a few rays: those around know as much.
        float3 t_, k_, all_ = l.rest; float n_ = l.known ? 1.0 : 0.0;
        frame(h.normal, t_, k_);
        [unroll] for (uint i = 0u; i < 4u; i++)
        {
            float2 u = (rnd2() - 0.5) * 3.0 * size;
            Lit q = cellLight(cellSeen(h.position + gCam.position + t_ * u.x + k_ * u.y, h.normal, size, level));
            if (q.known) { all_ += q.rest; n_ += 1.0; }
        }
        if (n_ > 0.0)
        {
            light += (goes ? through : through + even) * INV_PI * all_ / n_;
            if (!goes) return false;
            through = 0.0;
        }
    }
    [branch] if (glossy)
    {
        // One way, by the light that is spread or by the mirror, as much as each sends on; it counts for what both make of it.
        float3 both = through + even;
        if (!(most(both) > 0.0)) return false;
        float mirror = lum(even) / max(lum(both), 1e-6);
        if (!any(through > 0.0)) mirror = 1.0;
        if (rnd() < mirror)
        {
            float3 t, k;
            frame(s.n, t, k);
            float3 m = facet(float3(dot(s.back, t), dot(s.back, k), s.nv), s.alpha, rnd2());
            d = reflect(-s.back, t * m.x + k * m.y + s.n * m.z);
            gFine = 0.5 * s.alpha;
        }
        else d = cosineSample(s.n, rnd2());
        float nl = dot(s.n, d);
        if (!(nl > 1e-3)) return false;
        float3 h2 = normalize(s.back + d), f = slanted(gGloss.f0, saturate(dot(s.back, h2))) * more * shadowing(s, d);
        if (mirror < 1.0)
        {
            float lobe = facets(s, s.alpha, h2) / (2.0 * (s.nv + s.slant)), wide = nl * INV_PI;
            f = (through * wide + f * lobe) / max(mirror * lobe + (1.0 - mirror) * wide, 1e-9);
        }
        through = f;
        return all(isfinite(through));
    }
    // Dark surfaces send little on: fewer paths go on from them, each for more.
    // Keep bounce 0 unconditionally and floor bounce 1 at 0.30 (matching truth.hlsl) so cold
    // off-screen mirror hits and dark interiors do not die on early bounces.
    float peak = most(through);
    if (!(peak > 0.0)) return false;
    float keep = b == 0u ? 1.0 : clamp(peak * 1.5, b == 1u ? 0.30 : 0.05, 1.0);
    if (keep < 1.0 && rnd() >= keep) return false;
    through /= keep;
    d = cosineSample(h.normal, rnd2());
    return true;
}
// The light that comes to "o" from "d": what is there, what shines on it, and
// on from there; or, if "met", the light a way still finds from "h" on ("behind":
// what "meet" said there). "face" is which way the place faces that it comes from.
float3 lead(Hit h, bool met, float3 through, float3 behind, float3 o, float3 d, float start, float spread, out float away, out float3 face, bool firstVehicle = false)
{
    float3 light = 0.0, first = 1.0;
    away = 10000.0; face = -d;
    gCoarse = false; gFine = 1.0;
    float sole = 0.0;
    [loop] for (uint b = 0; b < BOUNCES; b++)
    {
        bool ends = false;
        if (!met)
        {
            gRays++;
            bool sharp = FIRST(b) ? spread < 0.1 : gFine < 0.1;
            gSees = sharp ? MIRROR_SEES : LIGHT_SEES;
            uint lift;
            h = fromFloor(o, d, 0.0, start, reach, sole, lift);
            gSees = LIGHT_SEES;
#ifdef SHOWS_SEA
            bool mirrors = gSea;
            gSea = false; gLook.on = false; // (only what it shows itself ends at water)
            [branch] if (FIRST(b) && mirrors && (h.kind ? ofWater(h.record) : d.z < 0.0))
            {
                first = panes(); ends = true;
                away = h.kind ? h.t : SEA_FAR;
                if (h.kind) face = h.normal;
                light += sea(h.kind ? h.position : o + d * reach, d, h.t, h.kind != 0u, gLook);
            }
            else
#endif
            {
                // (Of the first stretch at the end: what shines at the place it leads to is not counted by "through", "onward".)
                if (FIRST(b)) first = panes();
                else through *= panes();
                if (h.kind == 0u)
                {
                    if (!FIRST(b)) light += through * (sharp ? skyFine(d) : aired(o, d, 10000.0, skyLight(d), 0.0));
                    else if (!gDark) light += through * (sharp ? skyFine(d) : skyLight(d));
                    if (FIRST(b)) gMissed++;
                    break;
                }
                if (FIRST(b)) { away = h.t; face = h.normal; }
                else if (!sharp)
                {
                    float3 left, own;
                    airOn(o, d, h.t, false, 0.0, left, own);
                    light += through * own; through *= left;
                }
                if (sharp)
                {
                    float3 seen, geomN = h.normal;
                    h.normal = rounded(h, d);
                    if (h.t < MIRROR_NORM_FAR) h.normal = mirrorNormal(h, geomN, d, spread);
                    if (shownThen(h.position, h.normal, false, seen))
                    {
#ifdef LENSES
                        if (FIRST(b)) gShown = seen;
#endif
                        light += through * seen; break;
                    }
                }
#if defined(GOING) && defined(SORTED)
                dx::MaybeReorderThread(recordWord(h.record, 0) >> 22, 10u);
#endif
                wanted(h, sharp, sharp);
                ends = meet(h, d, b, spread, through, light, behind);
            }
#ifdef SHOWS_SEA
            [branch] if (gLook.on) light += lookOn(gLook);
#endif
        }
        if (any(behind > 0.0) && sunny(h.position - h.normal * 0.012, inSun(asfloat(facts.Load3(48))))) light += behind * panes();
        if (ends) break;
        bool vehicle = met ? firstVehicle : isVehicle(h.record);
        met = false;
        if (!onward(h, b, spread, vehicle, through, light, o, d)) break;
        gCoarse = true;
        start = 0.0; // ("onward" has moved it out)
        sole = -0.012 * h.normal.z; // (it is above the floor itself, but a face that looks down puts the start lower)
    }
    return light * first;
}
float3 follow(float3 o, float3 d, float start, float spread, out float away, out float3 face)
{
    return lead((Hit)0, false, 1.0, 0.0, o, d, start, spread, away, face);
}

// ----------------------------------------------------------- the light cache
// Which of the cells get new light in this frame: new ones, and of all that
// were asked for lately each in its turn, as many as the frame has rays for.
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void cellsFind(uint cell : SV_DispatchThreadID)
{
    gTick = facts.Load(0);
    bool exists = cell < CELLS && world.Load(OFF_KEY + cell * 4u) != 0u;
    // Who sleeps wakes to another light: noon has two thousand times that of dusk. Of what a cell knew a seventh went with each turn it had, and twelve seconds on there was
    // more of noon in it than of the evening: walls stood white under a pink sky, and puddles mirrored a promenade in the sun. So all of it goes at once.
    if (exists && JUMPED) world.Store(OFF_LIT + cell * 32u + 12u, 0u);
    bool used = exists && gTick - world.Load(OFF_ASKED + cell * 4u) <= 2u, lit = false;
    if (used)
    {
        // (One of six is as often as they had it when light's ways all asked them, 300,000 cells on a street: since the last picture answers most of those fewer are asked,
        // and what that leaves is time.)
        float asked_ = max(float(world.Load(OFF_CACHE + 12u)), 1.0), often = min(min(float(budget), max(asked_ / 6.0, float(budget) / 3.0)) / asked_, 1.0);
        // (Where only the rays of other cells ended for some frames nothing in the picture is lit by it directly: half as often does.)
        uint whose = world.Load(OFF_PLACE + cell * 16u + 8u);
        if (!placeOfPicture(whose) || placeAge(whose) > 2u) often *= 0.5;
        // (And so does one that remembers all it can: its light did not change of late, or it would know less, "cellsSettle". What it finds is as much as before and takes
        // twice as long; as soon as it is other than it was, or lamps around come and go, it has its turn as often as all.)
        float sure = f16tof32(world.Load(OFF_LIT + cell * 32u + 12u));
        if (sure >= CELL_OLD && !(asfloat(facts.Load(992)) > 0.05)) often *= 0.5;
        bool young = sure < CELL_SURE;
        lit = young || frac(float(hash32(cell) >> 8) / 16777216.0 + float(gTick & 4095u) * often) < often;
    }
    // A wave counts its own and takes room in the list for all of them at once.
    uint many = WaveActiveCountBits(used), n = WaveActiveCountBits(lit), at = WavePrefixCountBits(lit), first = 0u, unused;
    if (many && WaveIsFirstLane()) { world.InterlockedAdd(OFF_CACHE + 4u, many, unused); if (n) world.InterlockedAdd(OFF_CACHE, n, first); }
    at += WaveReadLaneFirst(first);
    if (lit && at < TODO_MAX) world.Store(OFF_TODO + at * 4u, cell);
}
// --------------------------------------------------------------------- lamps
// What of a tube a surface mirrors, as the title has it: the place along it that is nearest to the mirrored ray ("spot", from the surface), a rough surface's bent to
// the nearest place of all; and which way the tube's own width goes from there. "near2": how far that nearest place is, squared.
float3 alongTube(Lamp o, Pixel s, float3 r, float alpha, out float3 off, out float near2)
{
    float3 axis = o.axis, v = o.at - s.p;
    float half_ = 0.5 * f16tof32(o.cone >> 16);
    float3 near = v + axis * clamp(-dot(v, axis), -half_, half_);
    near2 = dot(near, near);
    r = lerp(r, near * rsqrt(max(near2, 1e-8)), alpha * alpha);
    float b = dot(axis, r), at = (b * dot(r, v) - dot(axis, v)) / max(1.0 - b * b, 1e-4);
    float3 spot = v + axis * clamp(at, -half_, half_);
    off = dot(spot, r) * r - spot;
    return spot;
}
// The lamp's highlight without its colour and the mirror's share. A lamp has a
// size: its nearest place to the mirrored ray counts, spread as wide as it is.
// (Of a tube with how far that place is and how much the surface faces it, in place of its nearest one's: metal beside a long tube showed one spot of light at its middle.)
float shine(Lamp o, Pixel s, float3 r)
{
    float3 v = o.at - s.p, off;
    float size = o.size, near2 = 0.0;
    bool tube = o.type == 2u;
    if (tube) v = alongTube(o, s, r, s.alpha, off, near2);
    else off = dot(v, r) * r - v;
    v += off * saturate(size * rsqrt(max(dot(off, off), 1e-8)));
    float away = rsqrt(max(dot(v, v), 1e-6));
    float3 l = v * away, h = normalize(l + s.back);
    float nl = max(saturate(dot(s.n, l)), 1e-3);
    // Some lamps are made to shine softer on everything.
    float more = float((o.more >> 16) & 255u) / 255.0, alpha = s.alpha;
    if (more > 0.0) { alpha = lerp(s.rough, 1.0, more); alpha = max(alpha * alpha, 0.0025); }
    float a2 = alpha * alpha, soft = f16tof32(o.more) * away, e = (0.001 + saturate(dot(s.back, h))) * a2;
    e /= max(0.25 * soft * (3.0 * alpha + soft) + e, 1e-12);
    float away_ = stretch(s, alpha, l), slant = s.slant;
    if (more > 0.0) slant = stretch(s, alpha, s.back);
    float all_ = facets(s, alpha, h) * e * 0.5 / max(nl * slant + s.nv * away_, 1e-6) * o.gleam;
    return tube ? all_ * saturate(dot(s.n, l)) * (near2 + 1e-4) / (dot(v, v) + 1e-4) : all_;
}
// What the lamp's picture of itself makes of its highlight, and of its light. ("o": as "lampWhole" has it.)
float3 inside(Lamp o, Pixel s, float3 r, float3 l, out float3 soft)
{
    uint4 w = o.looks;
    soft = 1.0;
    if (w.x == 0u) return 1.0;
    uint type = o.type, slot = min(w.x, NOTHING);
    if (!(type == 0u || type == 2u ? isRound(slot, IS_LAMP) : isFlat(slot, IS_LAMP))) return 1.0;
    float3 axis = o.axis, side = o.side, across = cross(axis, side);
    float size = max(o.size, 1e-3), sizes = float((w.y >> 8) & 15u), more = float((o.more >> 16) & 255u) / 255.0;
    float3 v = o.at - s.p, off = dot(v, r) * r - v, t, u;
    off *= min(1.0, (type == 3u ? 2.0 : 1.0) * size * rsqrt(max(dot(off, off), 1e-10)));
    float blur = sizes * lerp(s.rough, 1.0, more);
    if (type == 0u || type == 2u)
    {
        TextureCube<float4> round_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
        float3 k = -normalize(off - r * sqrt(max(size * size - dot(off, off), 1e-8)));
        if (type == 2u)
        {
            // Of a tube, seen from its middle.
            float near2, rough_ = lerp(s.rough, 1.0, more);
            float3 aside, spot = alongTube(o, s, r, rough_ * rough_, aside, near2);
            float3 to = spot + aside * saturate(size * rsqrt(max(dot(aside, aside), 1e-8))) * (1.0 - rough_);
            to *= rsqrt(max(dot(to, to), 1e-8));
            float m = dot(to, spot);
            k = v - to * (m - sqrt(max(m * m + size * size - dot(spot, spot), 0.0)));
            k *= rsqrt(max(dot(k, k), 1e-8));
        }
        t = round_.SampleLevel(wrapLinear, float3(dot(across, k), -dot(side, k), dot(axis, k)), blur).rgb;
        u = round_.SampleLevel(wrapLinear, float3(dot(across, l), -dot(side, l), dot(axis, l)), max(sizes - 1.0, 0.0)).rgb;
    }
    else
    {
        Texture2D<float4> flat_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
        float2 middle = float2(f16tof32(w.w & 65535u), f16tof32(w.w >> 16));
        float2 at = middle + float2(dot(off, side) * f16tof32(w.z & 65535u), -dot(off, across) * f16tof32(w.z >> 16));
        t = flat_.SampleLevel(wrapLinear, saturate(at), blur).rgb;
        u = flat_.SampleLevel(wrapLinear, saturate(middle), max(sizes - 1.0, 0.0)).rgb;
    }
    if (all(isfinite(u))) soft = lerp(1.0, max(u, 0.0), float(w.y & 255u) / 255.0);
    return all(isfinite(t)) ? clamp(t, 0.0, 100.0) : 1.0;
}
// What mirrors at a pixel ("Place"), and the ways its eye's own is mirrored in each.
struct Mirrors
{
    Pixel m, c;
    float3 rm, rc;
    bool behind;           // it is the other side of something thin
    bool two, apart, free; // whether "c" is there; whether "m" is another than what spreads the light; whether each has its lamps by its own normal
    float ahead;           // of the other side of something thin: how much a lamp's light keeps its way in it ("straightOn"), else 0
};
groupshared uint gsList[256], gsListed, gsZlo, gsZhi;
// How much a lamp counts at a place, unseen what stands between: the lamps are
// chosen by it.
float weigh(Lamp i, Pixel s, Mirrors v)
{
    if (i.clip & notFor(s.person)) return 0.0;
    [branch] if (v.free)
    {
        // Each layer by its own normal: a ripple faces lamps that what is under it turns away from.
        float3 of = guesses(i, s.p, s.n, v.m.n, v.two ? v.c.n : v.m.n);
        if (!any(of > 0.0)) return 0.0;
        return of.x * INV_PI + 0.3 * max(of.y * min(shine(i, v.m, v.rm), 1000.0), v.two ? of.z * min(shine(i, v.c, v.rc), 1000.0) : 0.0);
    }
    // (Of a tube the highlight does not go by how much its nearest place is faced: it can shine on what looks away from that. Not one that lies all behind the surface.)
    float leans, w = guessed(i, s.p, s.n, leans);
    if (w <= 0.0) return 0.0;
    if (leans <= 0.0 && !v.two && !v.apart && dot(i.at - s.p, s.n) + abs(dot(i.axis, s.n)) * 0.5 * f16tof32(i.cone >> 16) <= 0.0) return 0.0;
    if (v.behind) w *= sendsThrough(i.i);
    if (v.ahead > 0.0) w *= straightOn(v.ahead, dot(normalize(lampNear(i, s.p) - s.p), s.back));
    return w * (leans * INV_PI + 0.3 * min(v.two ? max(shine(i, v.m, v.rm), shine(i, v.c, v.rc)) : shine(i, v.m, v.rm), 1000.0));
}
// What the last frames know of the lamps around this tile (OFF_SEEN): the light of
// those that are seen for sure is worked out as it is, without chance, and the rays
// go where it is not known. Whatever is known, right or wrong, only changes how
// much noise is left: each ray corrects what was taken for granted.
#define SEEN_LEAST 0.12
#define NO_LAMP 255u
groupshared uint2 gsRec[SEEN_N];
groupshared uint gsRecAt[SEEN_N]; // which of our lamps
float seenMean(uint2 e) { return float((e.x >> 8) & 4095u) / 4095.0; }
float seenSure(uint2 e) { return smoothstep(0.96, 0.995, float(e.x >> 20) / 4095.0) * saturate((float(e.y & 255u) - 12.0) / 24.0); }
// How often a ray has to ask for it.
float seenNeed(uint2 e)
{
    float v = seenMean(e), c = seenSure(e);
    return lerp(1.0, max(sqrt(v * (1.0 - c) * (1.0 - c) + (1.0 - v) * c * c), SEEN_LEAST), saturate(float(e.y & 255u) / 24.0));
}
// Whether nothing was new for long: all rays got there, or none. Few have to look whether that still is so, each for the more: what they find is what was taken for granted,
// so nothing comes of it for the picture, and what comes between is met by some of a tile all the same, and asked for by all in the next frame.
#define SETTLED_ASKS 0.25
bool seenSettled(uint2 e) { float v = seenMean(e), c = seenSure(e); return (e.y & 255u) >= 64u && (c >= 1.0 ? v > 0.995 : c <= 0.0 && v < 0.005); }
bool seenShut(uint2 e) { return seenSettled(e) && seenMean(e) < 0.5; }
uint recordOf(uint i)
{
    uint at = SEEN_N;
    [unroll] for (uint k = 0; k < SEEN_N; k++) if (gsRecAt[k] == i) at = k;
    return at;
}
// Which way the end of a way faces, in 2 x 8 bits.
uint packEnd(float3 n) { uint v = packNormal(n); return ((v >> 8) & 255u) | ((v >> 16) & 65280u); }
float3 endFace(uint v) { return unpackNormal((v & 255u) << 8 | 128u | (v & 65280u) << 16 | 0x800000u); }
// How much wider or narrower a place looks from here than from where it was
// found; 0: too different to be taken over.
float bent(float3 way, float far, float3 to, float r2, float3 face)
{
    float there = -dot(way, face), here = -dot(to, face) * rsqrt(max(r2, 1e-10));
    if (!(here > 0.02)) return 0.0;
    float k = far * far / max(r2, 1e-10) * here / max(there, 0.02);
    return k > 0.33 && k < 3.0 ? k : 0.0;
}
// Where the last picture had this place (0 to 1), and how deep (false: nowhere, or there was none). "moved": how far its camera was from this one.
bool wasAt(float3 place, out Camera old, out float3 moved, out float2 at, out float deep)
{
    uint side = (gTick & 1u) ^ 1u;
    old = gOld; moved = 0.0; at = 0.0; deep = 0.0;
    if (world.Load(OFF_SLOT + 1032u + 4u * side) + 1u != gTick) return false;
    moved = old.position - gCam.position;
    float3 p = place - moved;
    axes(FACT_OLD);
    deep = dot(p, gZ);
    at = float2(dot(p, gX), -dot(p, gY)) / max(deep, 1e-4) * 0.5 + 0.5;
    axes();
    return deep > 0.05 && old.exposure > 0.0 && all(at >= 0.0) && all(at < 1.0);
}
// The way this place found light along in the last frames (ReSTIR), or failing
// that one like it close by: the sun on a wall that one ray in many finds is
// not lost again. "stands": for how much of all ways it does, seen from here.
// The Jacobian of the two places it is seen from is in it.
bool recallPath(Pixel s, out float3 way, out float far, out float3 face, out float3 came, out float stands, out float age)
{
    way = s.n; face = -s.n; far = 0.0; came = 0.0; stands = 0.0; age = 0.0;
    uint side = (gTick & 1u) ^ 1u;
    Camera old;
    float3 moved;
    float2 at;
    float c;
    if (!wasAt(s.p, old, moved, at, c)) return false;
    [loop] for (uint k = 0; k < 4u; k++)
    {
        // First the reprojected pixel itself (keeping fine normal-mapped weave
        // from jumping phases), then a stochastic pixel beside, and wider if none fit.
        int2 q = int2(floor(at * float2(gFull)));
        if (k != 0u) q += int2(round((float2(rnd(), rnd()) - 0.5) * (k == 1u ? 2.9 : 8.0 * float(k))));
        if (any(q < 0) || any(q >= int2(gFull))) continue;
        uint which = uint(q.y) * gFull.x + uint(q.x);
        uint4 v = world.Load4(pathAt(which, side));
        uint many = v.w >> 26;
        float z = f16tof32(v.w & 65535u);
        if (many == 0u || abs(z - c) > 0.02 + 0.03 * c) continue;
        uint a = (v.w >> 16) & 31u, b = (v.w >> 21) & 31u;
        if (dot(unpackNormal((a << 11) | 1024u | (((b << 11) | 1024u) << 16)), s.n) < 0.65) continue;
        float2 uv = (float2(q) + 0.5) / float2(gFull);
        float3 from = (old.x * (uv.x * 2.0 - 1.0) + old.y * (1.0 - 2.0 * uv.y) + old.z) * z + moved;
        if (abs(dot(from - s.p, s.g)) > 0.01 + 0.006 * c) continue;
        age = float(k > 1u ? min(many, 2u) : many);
        stands = f16tof32(v.z >> 16);
        if (!(stands > 0.0)) { stands = 0.0; return true; }
        way = unpackNormal(v.x);
        far = f16tof32(v.z & 65535u);
        came = unpack9(v.y) / max(old.exposure, 1e-20);
        if (far > 5000.0) return true; // the sky: as far from everywhere
        // From this place to where that way ended.
        float3 to = from + way * far - s.p;
        face = endFace(world.Load(endAt(which, side)));
        float r2 = dot(to, to), ratio = bent(way, far, to, r2, face);
        if (!(ratio > 0.0) || (k != 0u && far < 4.0 * distance(from, s.p))) { stands = 0.0; age = 0.0; continue; }
        way = to * rsqrt(r2); far = sqrt(r2); stands *= ratio;
        return true;
    }
    stands = 0.0; age = 0.0;
    return false;
}

// ------------------------------------------------------------ every pixel's
groupshared uint gsMirrored, gsPeople; // what people of the tile mirror, all together; how many
// What of the second of two layers that mirror is not the thing itself, where water is one of them ("secondLayer", matter.hlsl, "paint", gather.hlsl). 0: no water,
// or it does not matter ("WET"); FILM_ALONE: the title's first mirror is the water, the second the thing itself. Else the word of the second: from bit 30 on
// 1 and 2 water beside the thing itself, which is the first then, 3 the varnish under the water.
uint filmBy(uint4 g, uint stuff, uint other) { return !WET || (g.w >> 31) == 0u || (g.z & 128u) == 0u || isHair(stuff, gTick) ? 0u : other >> 30 ? other : FILM_ALONE; }
uint filmAt(uint4 g, uint index) { uint stuff = world.Load(stuffAt(index)), other = world.Load(OFF_DYE + index * 4u); return filmBy(g, stuff, other); }
bool filmIsSecond(uint film) { return film >> 30 == 1u || film >> 30 == 2u; }
// How rough what lies on it is, and that varnish: water leaves so much of the roughness of what is below it.
float filmRough(uint4 g, uint film)
{
    float its = float((film >> 24) & 63u) / 63.0;
    return filmIsSecond(film) ? its * float(g.z & 127u) / 127.0 : film >> 30 == 3u ? its : float((g.w >> 24) & 127u) / 127.0;
}
// Up to so rough it has a ray for what it mirrors, and its grain goes into the finished picture. (It was 0.55: the thin water in the tracks of tyres is duller than that, and
// they lay as dark strips with lone dots across what a street mirrors at night. The exact light has none.)
#define TOP_DULL 0.8
float topRough(uint4 g, uint film) { return filmIsSecond(film) ? filmRough(g, film) : float((g.w >> 24) & 127u) / 127.0; }
// A layer on the surface, or another surface in its place.
Pixel layerOn(Pixel s, uint faces, float rough)
{
    Pixel c = s;
    c.n = oct24(faces);
    c.rough = rough;
    c.alpha = max(c.rough * c.rough, 0.0025);
    c.nv = dot(c.n, c.back);
    if (c.nv < 0.02) { c.n = normalize(c.n + c.back * (0.02 - c.nv)); c.nv = max(dot(c.n, c.back), 0.02); }
    c.t = 0.0; c.much = 0.0;
    c.slant = stretch(c, c.alpha, c.back);
    return c;
}
struct Place
{
    Pixel s, c;       // the surface; the varnish or the water on it
    Pixel m;          // what mirrors beside "c": "s" itself; but the varnish under water, and on people the water on them
    bool apart;       // whether that is not "s"
    bool swapped;     // whether the title has "m" for its first mirror and not "c": water on vehicles
    bool farOfTop;    // whether how far away what is mirrored is, for the denoiser, is that of "c"
    uint layers;      // which two it has: 0 one alone, 1 a varnish or a sheen on it, 2 water on it, 3 water beside it, 4 water on a varnish, 8 on people. The title
                      // casts dice where there is little of one: what is kept from frame to frame of what mirrors is of the same two ("fits", truth.hlsl)
    bool coat, plant; // (leaves and grass)
    float thin;       // how much light comes through from behind; of cloth with a rule of its own ("throughCloth") 1
    float3 through;   // in which colour; how much of what shines on the front is left then
    float front, ahead; // ("aheadOf")
    bool coatRay;     // whether what is on top mirrors sharply enough for a ray
    bool velvet;      // whether that is the sheen of cloth
    bool one;         // whether one way does for its light and its mirror
    bool turns, waits; // whether its mirror has a way of its own every other frame, and whether this is not the frame ("turnsAt")
    bool keep;        // whether its ways are kept
    float3 around;    // where the ways for its light start ("startOfRay")
};
bool isCloth(uint stuff) { return (stuff & (STUFF_VELVET | STUFF_CLOTH)) == (STUFF_VELVET | STUFF_CLOTH); }
float3 throughCloth(uint stuff) { return throughClothOf(stuff >> 31, float((stuff >> 26) & 31u) / 31.0); }
float thinBy(uint stuff)
{
    if (((stuff >> 23) & 7u) != (gTick & 7u)) return 0.0;
    return isCloth(stuff) ? (lum(throughCloth(stuff)) > 0.01 ? 1.0 : 0.0) : float(stuff >> 26) / 63.0;
}
float thinAt(uint index) { return thinBy(world.Load(stuffAt(index))); }
bool thinEnough(float thin) { return thin > 0.08; } // (less lets some hundredths through)
// One that is seen: how thin it is there counts a little, and whether it hangs in the air ("free"). "by": 0 to 1, by chance.
void sheetSeen(uint record, uint stuff, float thin, bool free, float by)
{
    uint head = recordWord(record, 0);
    if ((head & 7u) != 0u) return;
    bool cloth = isCloth(stuff);
    float thick = float((stuff >> 26) & 31u) / 31.0;
    uint slot = stuff >> 31;
    if (cloth) thin = saturate(lum(throughCloth(stuff)) / CLOTH_MOST);
    uint2 key = sheetKey(record, head);
    uint2 was = world.Load2(key.x);
    float share = 0.25;
    if (!((was.x ^ key.y) >> 8))
    {
        thin = lerp(float((was.x >> 1) & 127u) / 127.0, thin, free ? 1.0 / 16.0 : 0.0);
        share = float((was.y >> 16) & 255u) / 255.0;
        if (cloth && (was.x & 1u))
        {
            thick = lerp(float((was.y >> 24) & 127u) / 127.0, thick, free ? 1.0 / 16.0 : 0.0);
            if (!free) slot = was.y >> 31;
        }
    }
    share = lerp(share, free ? 1.0 : 0.0, 1.0 / 16.0);
    uint extra = cloth ? (min(uint(saturate(thick) * 126.0 + by), 127u) | (slot << 7)) : 0u;
    world.Store2(key.x, uint2(key.y | uint(saturate(thin) * 126.0 + by) << 1 | (cloth ? 1u : 0u), head >> 22 | uint(share * 254.0 + by) << 16 | extra << 24));
}
// A rough mirror that something bright stands in has a way of its own beside that for its light ("TWO_FROM", "aim"). Where "glints" knows how much light of that comes there,
// such a way is left with all the rest, and that every other frame does for: in those in which the way for its light rests. In the others it has what the ones around found.
bool turnsAt(uint2 id) { return ((id.x ^ id.y ^ gTick) & 1u) != 0u; }
// The colour of the hair in a pixel, by its word at OFF_DYE.
float3 dyeOf(uint word);
// Somebody's hair as rays meet it: none of its pictures says its colour. As it is on the picture there, or about as dark as most.
float3 hairColour(float3 p)
{
    if (!any(gZ != 0.0)) axes();
    float3 sum = 0.0;
    float n = 0.0, c = dot(p, gZ);
    [branch] if (c > 0.1)
    {
        [loop] for (uint i = 0; i < 6u; i++)
        {
            float2 uv = (float2(dot(p, gX), -dot(p, gY)) + (rnd2() - 0.5) * 0.3) / c * 0.5 + 0.5;
            if (any(uv <= 0.0) || any(uv >= 1.0)) continue;
            uint2 q = min(uint2(uv * float2(gFull)), gFull - 1u);
            uint j = q.y * gFull.x + q.x;
            if (isHair(world.Load(stuffAt(j)), gTick) && abs(asfloat(world.Load(OFF_FG + j * 16u)) - c) < 0.4) { sum += dyeOf(world.Load(OFF_DYE + j * 4u)); n += 1.0; }
        }
    }
    return n > 0.0 ? clamp(sum / n, 0.01, 0.6) : float3(0.08, 0.055, 0.04);
}
float3 dyeOf(uint word) { float3 root = float3(word & 255u, (word >> 8) & 255u, (word >> 16) & 255u) / 255.0; return hairDye(root * root); }
// (How far before the surface its rays start is known: "starts" asked.)
Place place(uint2 id, uint index, uint4 g, float z)
{
    Place o;
    Pixel s;
    s.z = z; s.n = unpackNormal(g.y); s.p = viewRay(id) * z; s.back = -normalize(s.p);
    uint outside_ = world.Load(OFF_SUN + index * 4u), said = world.Load(stuffAt(index)), stuff = said, dye = world.Load(OFF_DYE + index * 4u);
    s.g = planeAt(index, s.rough);
    // Normal maps lean surfaces away from the eye: never quite.
    s.nv = dot(s.n, s.back);
    if (s.nv < 0.02) { s.n = normalize(s.n + s.back * (0.02 - s.nv)); s.nv = max(dot(s.n, s.back), 0.02); }
    Outer outer;
    unpackOuter(outside_, outer);
    // (Locks that hang free have nobody right behind them, where "outside" looks.)
    s.hair = THROUGH && isHair(stuff, gTick);
    s.person = outer.person || s.hair;
    s.from = startOf(outer, s.p, s.g, s.back, z);
    o.around = isClose(outer, said) ? closeStart(outer, s.p, s.g, s.back, z) : s.from;
    // Car paint, varnish, satin and wet things: "s" is what lies under, "c" what is on it,
    // which the title takes for the first mirror.
    o.coat = (g.w >> 31) != 0u && !s.person;
    if (o.coat) s.rough = float(g.z & 127u) / 127.0;
    s.alpha = max(s.rough * s.rough, 0.0025);
    s.t = 0.0; s.much = 0.0; s.runs = s.dye = 0.0; s.sure = 0.0;
    [branch] if (s.hair)
    {
        s.dye = dyeOf(dye);
        s.runs = octDecode(float2(stuff & 255u, (stuff >> 8) & 255u) / 255.0);
        if (s.runs.z > 0.0) s.runs = -s.runs;
        s.sure = saturate(-4.0 * s.runs.z);
    }
    if (isHair(stuff, gTick)) stuff = 0u;
    if (((stuff >> 23) & 7u) != (gTick & 7u) || !(stuff >> 16)) stuff = 32u << 16;
    float much = (float((stuff >> 16) & (stuff & STUFF_VELVET ? 62u : 63u)) - 32.0) / 32.0;
    if (much != 0.0)
    {
        float3 along = octDecode(float2(stuff & 255u, (stuff >> 8) & 255u) / 255.0);
        along -= s.n * dot(along, s.n);
        if (dot(along, along) > 0.05)
        {
            s.t = normalize(along); s.much = much;
        }
    }
    // What is around shines in hair as a band across it: its faces look all ways but along it.
    if (s.hair && abs(dot(s.runs, s.n)) < 0.95) { s.t = normalize(s.runs - s.n * dot(s.runs, s.n)); s.much = -0.8; }
    s.slant = stretch(s, s.alpha, s.back);
    s.even = s.person ? 0.0 : spreads(s.alpha, s.nv);
    uint film = filmBy(g, said, dye);
    bool personTwo = s.person && !s.hair && (g.w >> 31) != 0u;
    // (Velvet that is wet has the water for its first mirror, not its sheen.)
    o.velvet = (o.coat || personTwo) && (stuff & STUFF_VELVET) && !film;
    Pixel c = s, m = s;
    [branch] if (o.coat) c = layerOn(s, filmIsSecond(film) ? film & 0xffffffu : g.z >> 8, topRough(g, film));
    o.swapped = o.coat && filmIsSecond(film);
    o.apart = (personTwo && !o.velvet) || (film && (s.person || film >> 30 == 3u));
    // (Wet skin, clothes and eyes, and two-layer clothing on people: the title takes its first mirror of people for the top layer.)
    [branch] if (o.apart) m = layerOn(s, s.person ? g.z >> 8 : film & 0xffffffu, s.person ? topRough(g, 0u) : filmRough(g, film));
    o.coatRay = o.coat && c.rough < TOP_DULL && !o.velvet; // a dull one mirrors nearly all around: the light there does for it
    o.farOfTop = o.coatRay && film >> 30 != 1u;
    o.layers = !o.coat ? (o.apart ? 8u : 0u) : !film ? 1u : o.swapped ? 3u : o.apart ? 4u : 2u;
    o.thin = s.person || o.coatRay ? 0.0 : thinBy(said);
    if (!thinEnough(o.thin)) o.thin = 0.0;
    bool cloth = o.thin > 0.0 && isCloth(stuff);
    o.through = cloth ? throughCloth(stuff) : throughOf(o.thin);
    o.front = cloth ? 1.0 : frontOf(o.thin);
    o.ahead = cloth ? 0.0 : aheadOf(o.thin);
    o.plant = o.thin > 0.0 && isPlant(stuff);
    // A rough surface mirrors nearly all around: one way does for both, sent
    // either way and counted for each by how likely it was.
    o.one = !o.apart && ((s.person && o.velvet) || s.rough >= (o.coat ? DULL_LEAST : ONE_FROM)) && !(outside_ & OUT_TWO);
    o.turns = GLINTS && GLITTER && (outside_ & OUT_TWO);
    o.waits = o.turns && !turnsAt(id);
    // People move by themselves: nothing is taken over on them.
    o.keep = !s.person;
    o.s = s; o.c = c; o.m = m;
    return o;
}
// What a lamp stands in as a highlight; "behind": on the other side of what is thin, which "s" is turned to.
Mirrors mirrorsOf(Place o, Pixel s, bool behind)
{
    Mirrors v;
    v.m = s; v.c = o.c;
    v.two = o.coat && !behind; v.apart = o.apart && !behind; v.free = WET && (v.two || v.apart);
    if (v.apart) v.m = o.m;
    v.ahead = behind ? o.ahead : 0.0; v.behind = behind;
    v.rm = 2.0 * v.m.nv * v.m.n - v.m.back; v.rc = 2.0 * v.c.nv * v.c.n - v.c.back;
    return v;
}
// How much light from "d" counts for the light on a surface and, if one way
// does for both, for its mirror; "lobe": how likely the mirror's own way is.
float2 counts(Pixel s, float3 d, bool one, out float lobe)
{
    float nl = dot(d, s.n);
    lobe = 0.0;
    if (!(nl > 0.0)) return 0.0;
    float3 h = normalize(d + s.back);
    float light = nl * INV_PI * spread(s, nl, saturate(dot(h, s.back)));
    if (!one) return float2(light, 0.0);
    lobe = facets(s, s.alpha, h) / (2.0 * (s.nv + s.slant));
    return float2(light, shadowing(s, d) * lobe);
}
// What the ways are chosen by: mostly the light, a little the mirror.
float worth(float3 light, float2 c) { return lum(light) * (c.x + 0.25 * c.y); }

// What goes back into the picture of a pixel of ground once the denoiser has made it (OFF_SPARKS): "own" and "plain" what its stone mirrors and what ground without grain would.
static uint2 gSparks;
uint sparksAt(uint index) { return OFF_SPARKS + index * 8u; }
uint otherAt(uint index) { return sparksAt(index) + 4u; } // before that is known: what comes from behind, or stands in the layer on top ("settle", "together")
uint2 sparksOf(float3 own, float3 plain, float as)
{
    float most = max(plain.x, max(plain.y, plain.z));
    if (!(most * as > 1e-7) || !all(isfinite(own)) || !all(isfinite(plain * as))) return 0u;
    // (Of a colour that there is next to nothing of, a red light's green, it is as of all together.)
    float3 more = select(plain > 0.002 * most, own / max(plain, 1e-30), lum(own) / max(lum(plain), 1e-30));
    return uint2(pack9(min(more, 1000.0)), pack9(plain * as));
}

// How much hair there is within HAIR_NEAR of a place on somebody, in the picture, 0 to 1: four looks close by and four farther out, turned anew for each pixel and frame ("skin" evens it).
#define HAIR_NEAR 0.05
float hairNear(uint2 id, float z)
{
    float reach = min(HAIR_NEAR * float(gFull.y) / max(2.0 * z * length(gCam.y), 1e-3), 64.0), met = 0.0;
    float turn = 6.28318530718 * float(hash32((id.y * gFull.x + id.x) ^ hash32(gTick * 0x9e3779b9u)) >> 8) / 16777216.0;
    [unroll] for (uint i = 0u; i < 8u; i++)
    {
        float a = turn + 0.78539816 * float(i);
        uint2 q = uint2(clamp(int2(id) + int2(round(float2(cos(a), sin(a)) * (reach * ((i & 1u) ? 0.9 : 0.4)))), 0, int2(gFull) - 1));
        uint j = q.y * gFull.x + q.x;
        if (isHair(world.Load(stuffAt(j)), gTick) && abs(asfloat(world.Load(OFF_FG + j * 16u)) - z) < 2.0 * HAIR_NEAR) met += (i & 1u) ? 1.0 : 2.0;
    }
    return met / 12.0;
}
// All the light of a pixel put together: "lit" what came from around, "other" what comes from behind or stands in the
// layer on top, the lamps' beside it, as the title's shading takes them.
void together(uint index, Place o, bool known, float3 lit, float3 gleam, float3 other, float away, float3 lampLit, float3 lampSpots, float3 lampBack, float3 coatSpots, float shade, float top, bool sparked, float3 signs[2], float3 lamps[2], float crevice = 0.0)
{
    uint through = 0xffffffffu;
    gSparks = 0u;
    if (known)
    {
        Pixel s = o.s, m = o.m;
        float power = gCam.exposure, rough = m.rough, nv = m.nv;
        float3 light = lit;
        // Skin spreads a single bright dot into a stain. Its light is smoothed
        // after this ("skin"); what it mirrors is only kept from standing out
        // of all that is mirrored around.
        if (s.person) gleam = bounded(gleam, 6.0 * float(gsMirrored) / (256.0 * float(max(gsPeople, 1u))) * gLevel / max(gCam.exposure, 1e-20));
        // The rays did not meet what only the title's measure knows of: grass
        // on their way, the small holes of rough things. Else they know better,
        // and what is rough mirrors by as much less as it has less light: by the
        // title's own rule for mirrors the wet frame of a door was near black
        // beside a handrail. People had that rule longer, and a quarter of what
        // faces and throats mirror was gone by it, though the rays had met the
        // chin and the collar themselves. What lies deeper than FOLD_DEEP, a
        // nostril, an ear, hair under hair, keeps shade: rays start outside of it.
        float dull = max(smoothstep(0.2, 0.55, m.rough), m.rough >= 0.15 ? 0.75 * crevice : 0.0);
        float left = s.person ? (o.apart ? min(min(shade / FOLD_DEEP, 1.0), lerp(1.0, shade, dull)) : min(shade / FOLD_DEEP, 1.0))
                              : lerp(1.0, shade, max(smoothstep(0.2, 0.55, m.rough), 0.75 * crevice));
        float over = 1.0;
        float3 third = 0.0; // the layer on top
        if (o.coat)
        {
            over = lerp(1.0, shade, max(smoothstep(0.2, 0.55, o.c.rough), 0.75 * crevice));
            // Velvet glances all around: the light there does for it, lamps' and all.
            third = o.velvet ? (light + lampLit) * over : (o.coatRay ? other : light * whole(o.c.rough, o.c.nv)) * over + bounded(coatSpots, 32.0 * top);
        }
        // Hair keeps all of it: the title's colour of hair is that of many strands and has the shade between them in it (Chiang and others 2016). By the measure too,
        // hair in shade had a sixth to a quarter less light than it should. "skin" shares it out between the strands by that measure.
        // So do skin and clothes: their rays start right off them and meet what is in the way, and what only the picture has is looked for there ("intoThem"). The
        // measure took it off a second time, and a throat under its chin had 0.7 of its light.
        if (!s.person) light *= shade;
        // What comes through people from behind ("flesh", people.hlsl) is evened with the rest by "skin".
        if (s.person) light += other * (s.hair ? max(shade, FOLD_DEEP) : 1.0);
        // Its place takes all the light, whichever side it comes from.
        if (o.thin > 0.0)
        {
            light += (other * AROUND_THROUGH + lampBack) * o.through;
            lampLit *= o.front;
        }
        if (s.hair && !o.apart) gleam *= hairWhite(s.dye);
        gleam = gleam * left + lampSpots;
        if (!s.person) { light += lampLit; lampLit = 0.0; }
        // (Water on vehicles is the other layer, not the first.)
        if (o.swapped) through = pack9(third * (power / whole(o.c.rough, o.c.nv)));
        else if (o.coat)
        {
            // The title mirrors with what is on top; what lies under it goes
            // where it has the other layer.
            through = pack9(gleam * (power / whole(rough, nv)));
            gleam = third;
            rough = o.c.rough; nv = o.c.nv;
        }
        else if (s.person)
        {
            if (o.velvet) gleam = (light + lampLit) * left;
            through = pack9(lampLit * power);
        }
        light *= power;
        float as = power / (o.velvet ? 1.0 : whole(rough, nv));
        gleam *= as;
        // (As much of the signs' as "gleam" and "third" have of it.)
        if (sparked) { float part = o.coat ? over : left; gSparks = sparksOf(signs[0] * part + lamps[0], signs[1] * part + lamps[1], as); }
        lit = light;
        InterlockedAdd(gsSum[2], uint(min(lum(light) / gLevel, 64.0) * 256.0));
        InterlockedAdd(gsSum[3], 1u);
        if (PAINTED)
        {
            lit = 0.0; gleam = float3(4.0 * gLevel, 0.0, 0.0);
            through = s.person ? 0u : pack9(float3(0.0, 4.0 * gLevel, 0.0));
        }
    }
    // (On people 1, on their hair 3, and how the light is to lie there by the measure, for "skin".)
    world.Store2(OFF_LIGHT + index * 8u, packHalf4(lit, known && o.s.person ? (o.s.hair ? 3.0 + saturate(shade) : 1.0 + saturate(pow(shade, FOLDS / NARROW_SKIN))) : 0.0));
    world.Store(OFF_THRU + index * 4u, through);
    world.Store2(OFF_GLOW + index * 8u, packHalf4(gleam, away));
}
// How bright the picture is, for the next frame.
void weighLevel()
{
    if (gsSum[3] > 0u && gsSum[2] > 0u)
    {
        float mean = float(gsSum[2]) / (256.0 * float(gsSum[3])) * gLevel;
        world.InterlockedAdd(704, uint(clamp(log2(max(mean, 1e-6)) + 24.0, 0.0, 48.0) * 256.0));
        world.InterlockedAdd(708, 1u);
    }
}

// ---------------------------------------------------------------------- skin
// The light on people that came from around, not from the lamps, evened over
// a centimetre or two, as skin and cloth would spread it anyway: a lone ray
// that found something bright is no dot on a face. How much of it gets into each
// fold and between the locks of hair is not evened: hair was one smooth patch then.
// The title's measure of narrow places says how the light lies between folds and between strands: each pixel gets its part by it, and all of them together what their rays found,
// no less. Hair and skin keep apart: skin takes nothing from hair, whose light knows no strands, and skin in hair is counted as if it lay as deep as this pixel.
// To that measure a strand is a wall of any thickness, and a throat beside a lock that hangs before it a deep slit. The ways of the light have met the strands already, and by the measure
// as well such a throat was near black, in patches. So the less it says the more hair lies near ("hairNear"), and nothing at all where a quarter of what is around is hair. And nowhere does
// a place have less than FOLD_BOUND of what lies around it by that.
// But light leans: what faces it has more, and that is the relief of skin and cloth in the shade, which goes with what is evened. So each place says as well by how much
// ("settle"), that is evened as the light is, and each pixel has as much more or less as its own fine normal leans away from the others'. (The first two terms of the light around,
// as in "An Efficient Representation for Irradiance Environment Maps", Ramamoorthi and Hanrahan 2001.) No light comes or goes by it: over all looks it is 0 on the mean.
#define SKIN_WIDE 0.015 // metres, and at most 12 pixels. (Twice as wide, the glow of sunlit skin on the shade beside it was spread thin, and more of the looks met what faces another way.)
#define FOLD_LEAST 0.05
#define FOLD_BOUND 0.5
bool ofHair(float4 light) { return light.w > 2.5; }
float foldOf(float4 light) { return max(light.w - (ofHair(light) ? 3.0 : 1.0), FOLD_LEAST); }
// (Of somebody alone: all else keeps a way there. 0 on hair, which knows no slope. The last: "hairNear".)
float4 leansAt(uint index) { uint2 v = world.Load2(pathAt(index, gTick & 1u)); return float4(f16tof32(v.x), f16tof32(v.x >> 16), f16tof32(v.y), f16tof32(v.y >> 16)); }
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void skin(uint3 id : SV_DispatchThreadID)
{
    header();
    if (any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x, beside = world.Load(OFF_THRU + index * 4u);
    float4 own = unpackHalf4(world.Load2(OFF_LIGHT + index * 8u));
    if (own.w < 0.5 || beside == 0xffffffffu) return;
    uint2 g = world.Load2(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    float3 n = unpackNormal(g.y), p = viewRay(id.xy) * z;
    float farNpc = smoothstep(2.2, 4.5, z), tanHalf = length(gCam.y);
    float wide = clamp(SKIN_WIDE * float(gFull.y) / max(2.0 * z * tanHalf, 1e-3), 2.0, 12.0);
    if (farNpc > 0.0) wide = lerp(wide, clamp(0.06 * float(gFull.y) / max(2.0 * z * tanHalf, 1e-3), 4.0, 14.0), farNpc);
    float turn = 6.28318530718 * float(hash32(index ^ hash32(gTick)) >> 8) / 16777216.0;
    bool hair = ofHair(own);
    float fold = foldOf(own), near = 1.0, looks = 1.0; // "near": the neighbours by their distance alone, "looks": and those that met hair
    float4 v[17], t[17]; // what they found; their slopes, and the hair near them
    float folds[17];
    float3 middle = n; // how all of them face
    v[0] = float4(own.rgb, 1.0); t[0] = leansAt(index); folds[0] = fold;
    float strands = t[0].w;
    float2 hairs = 0.0; // what lies in hair around skin, and how many looks that were: for the bound alone
    // Dull-specular smoothing on skin & matte cloth:
    // glossy glasses/leather/wet eyes (rough <= 0.25) and hair stay sharp and untouched.
    bool dull = !hair && (world.Load(OFF_PLANE + index * 4u) >> 22) > 256u;
    float3 shine[17];
    float shineW[17];
    float glow = 0.0, glowTotal = 1.0;
    shine[0] = 0.0; shineW[0] = 1.0;
    if (dull)
    {
        shine[0] = unpackHalf4(world.Load2(OFF_GLOW + index * 8u)).rgb;
        if (!all(isfinite(shine[0]))) shine[0] = 0.0;
        glow = lum(shine[0]);
    }
    [loop] for (uint i = 1u; i < 17u; i++)
    {
        float a = turn + 2.39996323 * float(i), r = wide * sqrt((float(i) - 0.5) / 16.0);
        int2 off = int2(round(float2(cos(a), sin(a)) * r)), q = int2(id.xy) + off;
        v[i] = 0.0; t[i] = 0.0; folds[i] = 1.0; shine[i] = 0.0; shineW[i] = 0.0;
        if (any(q < 0) || any(q >= int2(gFull))) continue;
        uint j = uint(q.y) * gFull.x + uint(q.x);
        float4 c = unpackHalf4(world.Load2(OFF_LIGHT + j * 8u));
        if (!hair && ofHair(c))
        {
            // (On the other side then.)
            strands += 1.0; looks += 1.0;
            if (all(isfinite(c.rgb))) hairs += float2(lum(c.rgb), 1.0);
            q = int2(id.xy) - off;
            if (any(q < 0) || any(q >= int2(gFull))) continue;
            j = uint(q.y) * gFull.x + uint(q.x);
            c = unpackHalf4(world.Load2(OFF_LIGHT + j * 8u));
            if (ofHair(c)) continue;
        }
        uint2 f = world.Load2(OFF_FG + j * 16u);
        if (c.w < 0.5 || !all(isfinite(c.rgb))) continue;
        float3 faces = unpackNormal(f.y);
        float same = saturate(dot(n, faces));
        float sameW = farNpc > 0.0 ? (same > 0.0 ? pow(same, lerp(4.0, 1.5, farNpc)) : 0.0) : (same * same) * (same * same);
        float w = sameW * exp(-abs(dot(viewRay(uint2(q)) * asfloat(f.x) - p, n)) / (0.008 + 0.002 * z));
        near += w; looks += w;
        [branch] if (!hair) { t[i] = leansAt(j); middle += w * faces; strands += w * t[i].w; }
        v[i] = float4(c.rgb, w);
        folds[i] = ofHair(c) == hair ? foldOf(c) : fold;
        if (dull && !ofHair(c) && (world.Load(OFF_PLANE + j * 4u) >> 22) > 256u)
        {
            float3 m = unpackHalf4(world.Load2(OFF_GLOW + j * 8u)).rgb;
            if (all(isfinite(m))) { shine[i] = m; shineW[i] = w; glow += w * lum(m); glowTotal += w; }
        }
    }
    // Each look counts by its fold, and what it found is as much more in the open: all of them together have what they found.
    float says = hair ? 1.0 : saturate(1.0 - 4.0 * strands / looks), mean = 0.0, total = 0.0, even = 0.0;
    uint k;
    [loop] for (k = 0u; k < 17u; k++)
    {
        float its = pow(folds[k], says);
        v[k].rgb /= its; t[k].rgb /= its; v[k].w *= its;
        mean += v[k].w * lum(v[k].rgb); total += v[k].w;
    }
    mean = (mean + hairs.x) / (total + hairs.y);
    [loop] for (k = 0u; k < 17u; k++) even += v[k].w * min(lum(v[k].rgb), 4.0 * mean);
    even = (even + min(hairs.x, 4.0 * mean * hairs.y)) / (total + hairs.y);
    float3 sum = 0.0, slope = 0.0;
    [loop] for (k = 0u; k < 17u; k++)
    {
        float3 one = bounded(v[k].rgb, 4.0 * even) * v[k].w;
        sum += one; slope += t[k].rgb * (lum(one) / max(lum(v[k].rgb), 1e-20));
    }
    if (dull)
    {
        glow /= glowTotal;
        float evenGlow = 0.0;
        [loop] for (k = 0u; k < 17u; k++) evenGlow += shineW[k] * min(lum(shine[k]), 4.0 * glow);
        evenGlow /= glowTotal;
        float3 mirrored = 0.0;
        [loop] for (k = 0u; k < 17u; k++) mirrored += shineW[k] * bounded(shine[k], 4.0 * evenGlow);
        // Stage in the unused half of OFF_HELD to avoid OFF_GLOW read/write races and EvenFind on the active half.
        world.Store(heldAt(index, (gTick & 1u) ^ 1u), pack9(mirrored / glowTotal));
    }
    if (hair) fold *= min(total / (FOLD_DEEP * near), 1.0); // (deeper than that on the mean it lies under other hair, which no ray meets: it keeps that shade)
    else fold = max(pow(fold, says), FOLD_BOUND * total / near);
    // What is evened is the light of a face that lies as all of these do on the mean: along that there is no slope. (From a quarter to four times, as "raised" tells it: nothing is black by a
    // few ways that all came from one side.)
    middle = normalize(middle);
    slope -= middle * dot(middle, slope);
    float more = dot(n, slope) / max(lum(sum), 1e-20);
    float raise = !hair && isfinite(more) ? lerp(clamp(1.0 + more, 0.5, 2.2), 1.0, farNpc) : 1.0;
    world.Store(OFF_THRU + index * 4u, pack9(sum / total * (raise * fold) + unpack9(beside)));
}

// ---------------------------------------------------------------------- haze
// What light there is in the air before the camera, but for what comes there
// straight from the sun, the sky and the lamps, which the title has: what
// walls, streets and signs send into it, as far away as the title has no rays
// of its own for that ("oursInHaze"). "fogLight" shows it.
#ifdef HAZE
#include "hints.hlsli"
#include "signs.hlsli"
// Which spot a place that glows belongs to: one that is known, and the place lies in what is known of its shape. "mist" sends ways to those, and a way that
// finds one by chance leaves it to them. The place alone decides that, not from where it is seen: so nothing counts twice, and nothing is missed.
uint spotHit(Hit h)
{
    uint which = spotOf(h.position, h.normal, false);
    if (which == NO_SPOT) return NO_SPOT;
    Spot s = spotFrom(which, h.position);
    float3 v = ballOf(s, s.to);
    return s.there && dot(v, v) <= 1.0 ? which : NO_SPOT;
}
// How the haze spreads light (Henyey and Greenstein 1941), all ways together 1: "c" is 1 for what lies behind it as the eye sees it. How much more that is than what
// comes from beside is the title's own ("airKnown", instead.hlsl); 0, evenly, while it is not known.
float forward() { float g = asfloat(facts.Load(OFF_AIR + 12u)); return g > 0.0 && g < 1.0 ? min(g, 0.9) : 0.0; }
float scattered(float c, float g)
{
    float r = rsqrt(max(1.0 + g * g - 2.0 * g * c, 1e-4));
    return 0.0795774715 * (1.0 - g * g) * r * r * r;
}
float3 scatteredWay(float3 along, float g, float2 u)
{
    float s = (1.0 - g * g) / (1.0 - g + 2.0 * g * u.x), c = g > 1e-3 ? clamp((1.0 + g * g - s * s) / (2.0 * g), -1.0, 1.0) : 2.0 * u.x - 1.0;
    float r = sqrt(max(1.0 - c * c, 0.0)), phi = 6.28318530718 * u.y;
    float3 t, k;
    frame(along, t, k);
    return t * (r * cos(phi)) + k * (r * sin(phi)) + along * c;
}
#endif
[RootSignature(RS)]
[numthreads(4, 4, 4)]
void fog(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    loadLamps();
    if (any(id >= uint3(FOG_X, FOG_Y, FOG_Z)) || gFull.x * gFull.y > PIXELS) return;
    uint side = gTick & 1u;
    // Where the title's own light in the haze reaches past the whole cell there is nothing to do.
    if (all(id == 0u)) world.Store(OFF_FOG + 4u * side, gTick);
    uint3 theirs = world.Load3(OFF_FOG + 16u);
    if (gTick - theirs.z < 8u && !(oursInHaze(fogDepth(float(id.z) + 1.0), asfloat(theirs.xy)) > 0.0))
    {
        world.Store2(fogCell(id, side), 0u);
        return;
    }
    // What this place had in the last frame.
    float4 past = 0.0;
    Camera old = gOld;
    float2 grid = float2(FOG_X, FOG_Y);
    if (world.Load(OFF_FOG + 4u * (side ^ 1u)) + 1u == gTick && old.exposure > 0.0)
    {
        float2 middle = (float2(id.xy) + 0.5) / grid;
        float3 p = (gCam.x * (middle.x * 2.0 - 1.0) + gCam.y * (1.0 - 2.0 * middle.y) + gCam.z) * fogDepth(float(id.z) + 0.5) + gCam.position - old.position;
        axes(FACT_OLD);
        float c = dot(p, gZ);
        float2 uv = c > 0.05 ? float2(dot(p, gX), -dot(p, gY)) / c * 0.5 + 0.5 : -1.0;
        if (all(uv > 0.0) && all(uv < 1.0))
        {
            float3 at = float3(uv * grid, fogSlice(c)) - 0.5, f = frac(at);
            int3 base = int3(floor(at));
            float total = 0.0, age = 0.0;
            float3 sum = 0;
            [loop] for (uint i = 0u; i < 8u; i++)
            {
                uint3 k = uint3(i & 1u, (i >> 1) & 1u, i >> 2);
                int3 q = clamp(base + int3(k), 0, int3(FOG_X, FOG_Y, FOG_Z) - 1);
                float4 v = unpackHalf4(world.Load2(fogCell(uint3(q), side ^ 1u)));
                float3 part = lerp(1.0 - f, f, float3(k));
                float w = v.w > 0.0 && all(isfinite(v)) ? part.x * part.y * part.z : 0.0;
                sum += v.rgb * w; age += v.w * w; total += w;
            }
            if (total > 1e-3) past = float4(sum / total * (gCam.exposure / old.exposure), age / total);
        }
    }
    axes();
    gSeed = hash32(id.x + (id.y << 8) + (id.z << 16) + 0x6f670000u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    float2 u = rnd2(), way = rnd2();
    uint2 pixel = 0u;
    float near = fogDepth(float(id.z)), z = fogDepth(float(id.z) + rnd()), ground = 0.0;
    bool seen = false;
    // Whether anything of the cell is seen, by one of five pixels in it.
    [loop] for (uint j = 0u; j < 5u && !seen; j++)
    {
        pixel = min(uint2((float2(id.xy) + frac(u + float(j) * float2(0.7548777, 0.5698403))) / grid * float2(gFull)), gFull - 1u);
        ground = depthAt(int2(pixel));
        seen = ground <= 0.0 || near < 1.25 * ground;
    }
    float4 now = past;
    if (!seen)
    {
        // Well behind what is seen no light is asked for, and what was known there is soon
        // forgotten: kept, the day's light stood as a glow around whoever hid it, all night.
        // The pixels beside take a part of such a cell: it gets the light of the cells around.
        now.w *= 0.8;
        if (now.w < 1.0)
        {
            float4 around = 0.0;
            [loop] for (uint m = 0u; m < 9u && old.exposure > 0.0; m++)
            {
                int2 q = int2(id.xy) + int2(m % 3u, m / 3u) - 1;
                if (m == 4u || any(q < 0) || any(q >= int2(FOG_X, FOG_Y))) continue;
                float4 v = unpackHalf4(world.Load2(fogCell(uint3(q, id.z), side ^ 1u)));
                if (v.w >= 1.0 && all(isfinite(v))) around += float4(v.rgb, 1.0);
            }
            now = around.w > 0.0 ? float4(around.rgb / around.w * (gCam.exposure / old.exposure), 0.5) : 0.0;
        }
    }
    // Each other cell has its turn every other frame, unless it is new.
    else if (past.w < 2.0 || ((id.x ^ id.y ^ id.z ^ gTick) & 1u))
    {
        if (ground > 0.0) z = min(z, 0.97 * ground);
        float up = 1.0 - 2.0 * way.x, r = sqrt(max(1.0 - up * up, 0.0)), phi = 6.28318530718 * way.y, first;
        float3 face;
        gDark = true;
        float3 to = float3(r * cos(phi), r * sin(phi), up);
#ifdef HAZE
        [branch] if (FINE)
        {
            // (As likely as the haze sends light on from there: each way counts for 1.)
            to = scatteredWay(normalize(viewRay(pixel)), forward(), way);
            gSpotless = SIGNS != 0u;
        }
        gTells = pureAsked(); gToldMost = 0.0; gToldFrom = 0u; gToldAt = 0.0; gToldHad = 0.0;
#endif
        float3 came = follow(viewRay(pixel) * z, to, 0.0, 0.5, first, face) * gCam.exposure;
        // (By the strongest of its colours: by how light it is, blue alone got through fourteen times as strong as white, and stood in the haze as a blue wall.)
        float3 all_ = came;
        came = all(came >= 0.0) && all(isfinite(came)) ? came * min(1.0, 8.0 * gLevel / max(most(came), 1e-20)) : 0.0;
        float age = min(past.w + 1.0, 12.0);
        now = float4(lerp(past.rgb, came, 1.0 / age), age);
#ifdef HAZE
        [branch] if (gTells)
        {
            float pure = age >= 4.0 ? pureOf(now.rgb) / (8.0 * gLevel) : 0.0;
            if (pure > 0.5) { uint n; world.InterlockedAdd(OFF_PURE + 116u, 1u, n); }
            if (purest(112u, pure))
            {
                world.Store2(OFF_PURE + 120u, uint2(gTick, gToldFrom));
                world.Store4(OFF_PURE + 128u, asuint(now));
                world.Store4(OFF_PURE + 144u, asuint(float4(all_, gLevel)));
                world.Store4(OFF_PURE + 160u, asuint(float4(viewRay(pixel) * z + gCam.position, gCam.exposure)));
                world.Store4(OFF_PURE + 176u, asuint(float4(gToldAt + gCam.position, pure)));
                world.Store3(OFF_PURE + 192u, asuint(gToldHad));
            }
        }
#endif
    }
    world.Store2(fogCell(id, side), packHalf4(now.rgb, now.w));
}
