// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// "capture" in a scene, never for a player (render/paths/capture.rs): the player's head as it is drawn, from many sides, with the light on it and the light that comes to it. The exact light is worked out
// from that elsewhere, strand by strand, and held against what our rules gave here. (Whose rays, lamps, sky and cache these programs call is said in the files below: noasden's VIPT.)
//  - captureSet: some words of the processor's, put where the others read them;
//  - captureSeen: the pixels around the head, or every fourth one of the whole picture, by which the head is found first;
//  - captureLight: runs before and behind "skin", and adds up what that makes of the light from around, for one rule after the other;
//  - captureTruth: the same light worked out the long way, by the rays of the reference ("truth"), for the head alone;
//  - captureAround: what comes from all sides to six places on and beside the head, with nobody there (-DNOBODY), by the light cache; captureAroundTruth: by the long ways.
// All of it goes into a buffer of its own in place of "dump", which is there while a capture is.
#include "truth.hlsl"

// How that buffer is laid out (the same numbers are in render/paths/capture.rs).
#define BOX_W 448u
#define BOX_H 512u
#define BOX (BOX_W * BOX_H)
#define RING 24u       // views, the first one from where the picture's own camera stands
#define AGAIN 24u      // that one once more at the end,
#define LOOK 25u       // and the coarse look at the whole picture, whose pixels lie where the ring's come afterwards
#define LOOK_W 860u
#define LOOK_H 360u
#define LOOK_STEP 4u
#define RULES 4u       // so many rules at most, and behind them the reference
#define PLACES 6u
#define AROUND_W 256u
#define AROUND_H 128u
#define AT_MIDDLE 0u   // the middle of the head in the world, 1 if it is known
#define AT_NOW 16u     // the milliseconds since the capture began
#define AT_RING 32u    // where each view's camera stands, 16 bytes each
#define AT_PLACES 416u // and the places whose light from around is asked for
#define AT_COUNTS 512u // how many frames each rule has, then the reference, then the light from around
#define AT_HEADS 1024u // of each view 128 bytes ("headOf_")
#define AT_VIEWS 8192u // 16 bytes a pixel
#define AT_SUMS (AT_VIEWS + (RING + 1u) * BOX * 16u) // of each rule: the light, and for how many frames that stands
#define AT_BESIDE (AT_SUMS + (RULES + 1u) * BOX * 16u) // the lamps' light that lies where "skin" writes
#define AT_SKY (AT_BESIDE + BOX * 4u)  // how many ways of the reference met the sky
#define AT_AROUND (AT_SKY + BOX * 4u)  // of each place by the light cache, then of each by the long ways: the light, and the mean of one through how far it is
#define AT_END (AT_AROUND + 2u * PLACES * AROUND_W * AROUND_H * 16u)

#define WHAT bounces // these programs have words of their own in place of the settings, all but the two that follow long ways

[RootSignature(RS)]
[numthreads(1, 1, 1)]
void captureSet() { dump.Store4(WHAT, uint4(samples, picks, budget, leftOut)); }

// ---------------------------------------------------------------- what is seen
uint headAt(uint view) { return AT_HEADS + view * 128u; }
// Which part of the picture the head is in: its middle lies at two fifths of the height, for throat and shoulders are below it.
void boxOf(float3 middle, out uint2 from, out uint2 size)
{
    float3 to = middle - gCam.position;
    float c = max(dot(to, gZ), 0.05);
    float2 uv = float2(dot(to, gX), -dot(to, gY)) / c * 0.5 + 0.5;
    size = min(uint2(BOX_W, BOX_H), gFull);
    from = uint2(clamp(int2(clamp(uv, -4.0, 4.0) * float2(gFull)) - int2(size.x / 2u, size.y * 2u / 5u), 0, int2(gFull - size)));
}
#define SKINS 0x20600000u // the title's kinds for skin and eyes: 21, 22 and 29
// 16 bytes: how deep it is; which way it faces; 1 somebody, 2 hair, 4 skin, 8 cloth, 32 it is known whether the sun gets there, 16 it does, 64 somebody whom the rays do not know of there, above them
// the title's measure of narrow places; its colour.
uint4 seen(uint2 q, bool sun)
{
    uint index = q.y * gFull.x + q.x, stuff = world.Load(stuffAt(index));
    uint4 g = world.Load4(OFF_FG + index * 16u);
    uint2 told = world.Load2(sparksAt(index)); // ("captureColour": its colour; what kind it is, whose, and in which frame)
    float z = asfloat(g.x);
    if (!(z > 0.0 && z < FAR_FADE)) return 0u;
    Outer outer;
    bool known = unpackOuter(world.Load(OFF_SUN + index * 4u), outer), hair = isHair(stuff, gTick), fresh = (told.y >> 8) == (gTick & 0xffffffu);
    bool ours = hair || (known && outer.person);
    if (!ours && !(fresh && ((told.y >> 5) & 3u) == 1u)) return uint4(g.x, 0u, 0u, 0u);
    uint bits = 1u | (hair ? 2u : fresh && ((SKINS >> (told.y & 31u)) & 1u) ? 4u : 8u) | (ours ? 0u : 64u);
    if (sun)
    {
        // (With nobody there: what the head and the body keep off is worked out from their own shape.)
        float3 p = viewRay(q) * z, way = asfloat(facts.Load3(48));
        bits |= 32u | (facts.Load(60) != 0u && sunny(p + way * 0.02, way) ? 16u : 0u);
    }
    return uint4(g.x, g.y, (g.w & 0xffffffu) << 8 | bits, fresh ? told.x : 0u);
}
// "WHAT": 0 the coarse look; 1 the view whose camera stands where this one does, if there is one; 2 the same but for the first; 3 the first once more.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void captureSeen(uint3 id : SV_DispatchThreadID)
{
    header();
    axes();
    uint view = WHAT == 0u ? LOOK : AGAIN, step_ = WHAT == 0u ? LOOK_STEP : 1u;
    uint2 from = 0u, size = min((gFull + LOOK_STEP - 1u) / LOOK_STEP, uint2(LOOK_W, LOOK_H));
    if (WHAT != 0u)
    {
        uint4 middle = dump.Load4(AT_MIDDLE);
        if (!middle.w) return;
        boxOf(asfloat(middle.xyz), from, size);
    }
    if (WHAT == 1u || WHAT == 2u)
    {
        view = ~0u;
        [loop] for (uint i = WHAT - 1u; i < RING && view == ~0u; i++) if (distance(asfloat(dump.Load3(AT_RING + i * 16u)), gCam.position) < 0.03) view = i;
        if (view == ~0u) return;
    }
    if (gFull.x * gFull.y > PIXELS || any(id.xy >= size)) return;
    if (all(id.xy == 0u))
    {
        uint at = headAt(view);
        uint4 sun = facts.Load4(48);
        uint3 rgb = facts.Load3(64);
        dump.Store4(at, uint4(gFull, from));
        dump.Store4(at + 16u, uint4(size, gTick, dump.Load(AT_NOW)));
        dump.Store4(at + 32u, asuint(float4(gCam.x, gCam.exposure)));
        dump.Store4(at + 48u, asuint(float4(gCam.y, gLevel)));
        dump.Store4(at + 64u, uint4(asuint(gCam.z), sun.w ? 1u : 0u));
        dump.Store4(at + 80u, uint4(asuint(gCam.position), rgb.x));
        dump.Store4(at + 96u, uint4(sun.xyz, rgb.y));
        dump.Store4(at + 112u, uint4(rgb.z, facts.Load(380), 0u, 1u));
    }
    uint row = WHAT == 0u ? LOOK_W : BOX_W, first = AT_VIEWS + (WHAT == 0u ? 0u : view * BOX * 16u);
    dump.Store4(first + (id.y * row + id.x) * 16u, seen(min(from + id.xy * step_, gFull - 1u), WHAT != 0u));
}

// ------------------------------------------------------- the light on the head
// Whether the picture is the first view's: same size, and the camera where it was then. (It trembles by parts of a pixel, as DLSS wants it.) And which part of it that view had.
bool stands(out uint2 from, out uint2 size)
{
    uint at = headAt(0u);
    uint4 one = dump.Load4(at);
    uint2 two = dump.Load2(at + 16u);
    from = one.zw; size = two;
    float3 x = asfloat(dump.Load3(at + 32u)), y = asfloat(dump.Load3(at + 48u)), z = asfloat(dump.Load3(at + 64u)), p = asfloat(dump.Load3(at + 80u));
    return dump.Load(at + 124u) == 1u && all(one.xy == gFull) && gFull.x * gFull.y <= PIXELS && distance(p, gCam.position) < STILL && distance(x, gCam.x) < 5e-4 * length(gCam.x)
        && distance(y, gCam.y) < 5e-4 * length(gCam.y) && distance(z, gCam.z) < 3.0 * length(gCam.y) / float(gFull.y);
}
// Whether a pixel shows what it did there. (The player breathes, and hair sways, though the world stands still.) A strand faces any way: of hair only how deep it is counts.
bool same(uint2 q, uint2 in_, bool hair)
{
    uint4 was = dump.Load4(AT_VIEWS + (in_.y * BOX_W + in_.x) * 16u);
    uint2 g = world.Load2(OFF_FG + (q.y * gFull.x + q.x) * 16u);
    float z = asfloat(g.x), had = asfloat(was.x);
    if (!(was.z & 1u) || !(had > 0.0) || ((was.z & 2u) != 0u) != hair) return false;
    float3 n = unpackNormal(was.y);
    return hair ? abs(z - had) < 0.015 : abs((z - had) * dot(viewRay(q), n)) < 0.01 + 0.005 * had && dot(n, unpackNormal(g.y)) > 0.8;
}
void add(uint rule, uint2 in_, float3 light)
{
    uint at = AT_SUMS + (rule * BOX + in_.y * BOX_W + in_.x) * 16u;
    if (all(isfinite(light))) dump.Store4(at, asuint(asfloat(dump.Load4(at)) + float4(light, 1.0)));
}
void counted(uint which) { uint unused; dump.InterlockedAdd(AT_COUNTS + which * 4u, 1u, unused); }
// "WHAT": which rule it is, and from bit 8 on 1 if "skin" is still to come. That adds what it makes to the lamps' light, and what windows throw of the sun: they are put aside meanwhile.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void captureLight(uint3 id : SV_DispatchThreadID)
{
    header();
    uint2 from, size;
    if (!stands(from, size) || any(id.xy >= size)) return;
    uint2 q = from + id.xy;
    uint index = q.y * gFull.x + q.x, at = OFF_THRU + index * 4u, aside = AT_BESIDE + (id.y * BOX_W + id.x) * 4u;
    if (WHAT >> 8)
    {
        uint lamps = unpackHalf4(world.Load2(OFF_LIGHT + index * 8u)).w < 0.5 ? 0xffffffffu : world.Load(at);
        dump.Store(aside, lamps);
        if (lamps != 0xffffffffu) world.Store(at, pack9(0.0));
        return;
    }
    if (all(id.xy == 0u)) counted(WHAT);
    uint lamps_ = dump.Load(aside);
    if (lamps_ == 0xffffffffu) return;
    float3 light = unpack9(world.Load(at));
    world.Store(at, pack9(light + unpack9(lamps_)));
    if (same(q, id.xy, isHair(world.Load(stuffAt(index)), gTick))) add(WHAT, id.xy, light / max(gCam.exposure, 1e-20));
}

// The light from around on a pixel of somebody as "truth" has it: one way a frame, all of it, but not what windows throw.
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void captureTruth(uint3 id : SV_DispatchThreadID)
{
    header();
    uint2 from, size;
    if (!stands(from, size) || any(id.xy >= size)) return;
    if (all(id.xy == 0u)) counted(RULES);
    uint2 q = from + id.xy;
    uint index = q.y * gFull.x + q.x, stuff = world.Load(stuffAt(index)), in_ = id.y * BOX_W + id.x, beside_ = 0u;
    if (!same(q, id.xy, isHair(stuff, gTick))) return;
    loadLamps();
    axes();
    uint4 g = world.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x), away = 0.2, near_ = 0.0, start = 0.03;
    Place o = place(q, index, g, z);
    Pixel s = o.s;
    if (!s.person) return;
    gInner = innerBy(hintNear(s.p, unpackNormal(g.y), z, hash32(index ^ gTick * 0x9e3779b9u)));
    Outer outer;
    unpackOuter(world.Load(OFF_SUN + index * 4u), outer);
    float3 begins = s.from, came = 0.0, d = cosineSample(s.n, inTurn(index, 0u, gTick)), light = 0.0;
#ifdef CLOSE_FROM // (where the light on people starts right off them: "hustler-people-four")
    bool closely = isClose(outer, stuff);
    if (closely) { begins = closeStart(outer, s.p, s.g, s.back, z); start = CLOSE_FROM; }
#endif
    float2 had = float2(dump.Load(AT_SKY + in_ * 4u), asfloat(dump.Load(AT_SUMS + (RULES * BOX + in_) * 16u + 12u)));
    float outdoors = had.y > 0.0 ? smoothstep(0.15, 0.4, had.x / had.y) : 0.0;
    if (dot(d, s.n) > 0.0 && dot(d, s.g) > 0.0)
    {
        dice(index, 0u);
        gFromPlace = true;
#ifdef CLOSE_FROM
        // (What lies within CLOSE of it is looked for in the picture as well.)
        bool close = closely && SHOWN && intoThem(s.p, d, rnd(), CLOSE, false, beside_, near_);
        if (close && block(1u, LIGHT_SEES, begins, d, start, max(near_, start + 0.0005)) < 0.0 && fromThem(beside_, came)) away = near_;
        else
#endif
        came = truly(begins, d, start, 0.12, false, away);
        light = aired(begins, d, away, came, outdoors) * cover(q, s.p + gCam.position, z) * spread(s, dot(d, s.n), saturate(dot(normalize(d + s.back), s.back)));
    }
    if (away > 5000.0) dump.Store(AT_SKY + in_ * 4u, uint(had.x) + 1u);
    add(RULES, id.xy, light);
    tellWrong();
}

// ------------------------------------------------------------ light from around
// One way for each direction of each place in a frame: by the light cache, as our own rays have it, or by the long ways of the reference (-DTRULY, which come behind the others in the buffer).
#ifdef TRULY
#define FROM_PLACE PLACES
#else
#define FROM_PLACE 0u
#endif
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void captureAround(uint3 id : SV_DispatchThreadID)
{
    header();
    uint2 from, size;
    if (any(id >= uint3(AROUND_W, AROUND_H, PLACES)) || !stands(from, size)) return;
    if (all(id == 0u) && FROM_PLACE == 0u) counted(RULES + 1u);
    loadLamps();
    axes();
    uint index = ((FROM_PLACE + id.z) * AROUND_H + id.y) * AROUND_W + id.x, at = AT_AROUND + index * 16u;
    float3 p = asfloat(dump.Load3(AT_PLACES + id.z * 16u)) - gCam.position, came, face;
    dice(index, 7u);
    // (Evenly over the piece of the sphere that is its own.)
    float up = lerp(cos(PI * float(id.y) / float(AROUND_H)), cos(PI * float(id.y + 1u) / float(AROUND_H)), rnd()), out_ = sqrt(max(1.0 - up * up, 0.0));
    float turn = 6.28318530718 * (float(id.x) + rnd()) / float(AROUND_W), away, z = length(p);
    float3 d = float3(out_ * cos(turn), out_ * sin(turn), up);
    uint hint = hintNear(p, float3(0.0, 0.0, 1.0), z, hash32(index ^ gTick * 0x9e3779b9u));
    float outdoors = hint == NO_HINT ? 1.0 : smoothstep(0.15, 0.4, openThere(hint));
    gInner = innerBy(hint);
    gClose = 0.01;
    gFromPlace = true;
#ifdef TRULY
    came = truly(p, d, 0.0, 0.12, false, away);
#else
    came = follow(p, d, 0.0, 0.12, away, face);
#endif
    came = aired(p, d, away, came, outdoors) * cover(from + size / 2u, p + gCam.position, z);
    if (all(isfinite(came))) dump.Store4(at, asuint(asfloat(dump.Load4(at)) + float4(came, away > 5000.0 ? 0.0 : 1.0 / max(away, 1e-3))));
    tellWrong();
}
