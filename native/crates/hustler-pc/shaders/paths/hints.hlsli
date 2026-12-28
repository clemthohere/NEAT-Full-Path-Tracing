// From VIPT 0.3.4 by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
// Hints: from where light comes to a place, learned from what the rays of the
// frames before found there. Most of the rays go by them, the others all around
// as ever, and each counts by how likely both together were to send it: the
// light is the same, but a small bright spot is no longer found by one ray in a
// hundred that is then worth a hundred. (Path guiding.) A hint is a table of 8 x
// 8 ways, all around the place, for a box of space and one of its six sides.
#define HINT_LEAST 48.0 // from so many finds on a hint is followed
#define NO_HINT 0xffffffffu
#define HINT_KEEP 0.97
#define CUT_KEEP 0.99
#define CUT_SOON 0.9
#define CUT_STRAY 2.5
#define CUT_LEAST 256.0
// What a hint has in its third word: how much it knows (half), what usually
// comes there (half, but its last 3 bits) and the side it is of; or, before it was
// ever worked out, only the side.
#define HINT_NEW 0xfffffff0u
float hintKnows(uint v) { return v >= HINT_NEW ? 0.0 : f16tof32(v & 65535u); }
float hintUsual(uint v) { return f16tof32(((v >> 16) & 0x1fffu) << 3); }
uint packKnows(float many, float usual, uint side) { return f32tof16(min(many, 60000.0)) | (f32tof16(clamp(usual, 1e-4, 60000.0)) >> 3) << 16 | side << 29; }
// What a hint keeps of that: its mean over many frames, and in one word that of
// the last few, only how bright, with of how many ways each of the two is.
uint cutLog(float v, float least, float steps, float top) { return uint(clamp((log2(max(v, 1e-30)) - least) * steps + 0.5, 0.0, top)); }
uint packCut(float soon, float ways, float waysSoon) { return cutLog(soon, -20.0, 128.0, 4095.0) | cutLog(ways, 0.0, 42.0, 1023.0) << 12 | cutLog(waysSoon, 0.0, 42.0, 1023.0) << 22; }
float cutWays(uint v) { return ((v >> 12) & 1023u) ? exp2(float((v >> 12) & 1023u) / 42.0) : 0.0; }
float2 cutSoon(uint v) { return float2((v & 4095u) ? exp2(float(v & 4095u) / 128.0 - 20.0) : 0.0, v >> 22 ? exp2(float(v >> 22) / 42.0) : 0.0); }
float3 sideWay(uint side) { float s = side & 1u ? -1.0 : 1.0; return side < 2u ? float3(s, 0, 0) : side < 4u ? float3(0, s, 0) : float3(0, 0, s); }
// The side a place is of: that of the axis its normal is nearest to. Where a round thing turns from one axis to the next
// it is by chance now the one and now the other, by how near each is, as "hintNear" takes the boxes beside: when it went
// over from one pixel to the next, so did what is given back of the light that was cut, and there was a straight edge
// down the wall of a bathtub where it turns into the end. "turn": a number that has nothing to do with the place.
#define HINT_LEAN 0.3 // (a wall more than 12 degrees off the middle between two axes is of one side)
uint hintSide(float3 n, uint turn)
{
    float3 a = abs(n), w = saturate(1.0 - (max(a.x, max(a.y, a.z)) - a) / HINT_LEAN);
    float pick = float(hash32(turn + 0x7f4a7c15u) >> 8) / 16777216.0 * (w.x + w.y + w.z);
    return pick < w.x ? (n.x > 0.0 ? 0u : 1u) : pick < w.x + w.y ? (n.y > 0.0 ? 2u : 3u) : n.z > 0.0 ? 4u : 5u;
}
uint3 hintKey(float3 at, float3 n, uint side, float size, uint level)
{
    int3 c = int3(floor((at + n * (0.13 * size)) / size));
    uint h = hash32(uint(c.x) ^ hash32(uint(c.y) ^ hash32(uint(c.z) ^ hash32((level | side << 4) + 0x2545f491u))));
    return uint3(hash32(h ^ (uint(c.x) * 0x9e3779b1u + uint(c.y) * 0x85ebca77u + uint(c.z) * 0xc2b2ae3du + side)) | 1u, h & (HINTS - 4u), side);
}
uint hintFind(uint3 k)
{
    [unroll] for (uint i = 0; i < 4u; i++) if (world.Load(OFF_HINT + (k.y + i) * 16u) == k.x) return k.y + i;
    return NO_HINT;
}
// How many ways what a hint takes over from another counts for, at the most.
#ifndef HINT_HEIR
#define HINT_HEIR 4096.0
#endif
uint hintAt(float3 at, float3 n, uint side, float away, bool make)
{
    uint level;
    float size = 4.0 * cellSize(away, level);
    uint3 its_ = hintKey(at, n, side, size, level);
    uint key = its_.x, first = its_.y, i;
    uint keys[4], used[4];
    [unroll] for (i = 0; i < 4u; i++) { uint2 v = world.Load2(OFF_HINT + (first + i) * 16u); keys[i] = v.x; used[i] = v.y; }
    [unroll] for (i = 0; i < 4u; i++) if (keys[i] == key) return first + i;
    if (!make) return NO_HINT;
    uint best = 4u, age = 8u;
    [unroll] for (i = 0; i < 4u; i++) { uint its = keys[i] == 0u ? 0xffffffffu : gTick - used[i]; if (its > age) { age = its; best = i; } }
    if (best == 4u) return NO_HINT;
    uint old, at_ = OFF_HINT + (first + best) * 16u;
    world.InterlockedCompareExchange(at_, keys[best], key, old);
    if (old == key) return first + best;
    if (old != keys[best]) return NO_HINT;
    // The boxes grow and shrink as the camera goes: what the one there until now knew
    // goes on. With none, what another place knew goes when it is next worked out.
    uint from = hintFind(hintKey(at, n, side, size * 2.0, level + 1u)), to = first + best;
    if (from == NO_HINT && level > 0u) from = hintFind(hintKey(at, n, side, size * 0.5, level - 1u));
    uint2 knew = from == NO_HINT ? uint2(HINT_NEW | side, 0u) : world.Load2(OFF_HINT + from * 16u + 8u);
    if (hintKnows(knew.x) >= HINT_LEAST)
    {
        [loop] for (uint j = 0; j < 32u; j++) world.Store4(OFF_HINT_WAY + to * 512u + j * 16u, world.Load4(OFF_HINT_WAY + from * 512u + j * 16u));
        uint4 cut = world.Load4(OFF_HINT_CUT + from * CUT_BYTES + 32u);
        float2 soon = cutSoon(cut.w);
        world.Store4(OFF_HINT_CUT + to * CUT_BYTES + 48u, world.Load4(OFF_HINT_CUT + from * CUT_BYTES + 48u));
        world.Store(OFF_HINT_CUT + to * CUT_BYTES + 68u, world.Load(OFF_HINT_CUT + from * CUT_BYTES + 68u));
        world.Store4(OFF_HINT_CUT + to * CUT_BYTES + 32u, uint4(cut.xyz, packCut(soon.x, min(cutWays(cut.w), HINT_HEIR), min(soon.y, 0.25 * HINT_HEIR))));
    }
    else knew = uint2(HINT_NEW | side, 0u);
    if (SIGNS)
    {
        // What glows there ("signs") as well: spots know by themselves whether they still are the same.
        uint near_ = nearAt(to), i_;
        bool goes_on = hintKnows(knew.x) >= HINT_LEAST;
        [unroll] for (i_ = 1u; i_ < 2u + NEAR_ALL / 4u; i_++) world.Store4(near_ + i_ * 16u, goes_on ? world.Load4(nearAt(from) + i_ * 16u) : 0u);
        [unroll] for (i_ = 2u + NEAR_ALL / 4u; i_ < NEAR_BYTES / 16u; i_++) world.Store4(near_ + i_ * 16u, 0u);
        world.Store(near_ + 16u, 0u); world.Store(near_ + 28u, 0u);
        world.Store4(near_, uint4(asuint(at), goes_on ? world.Load(nearAt(from) + 12u) : 0u));
    }
    world.Store3(at_ + 4u, uint3(gTick, knew.x, knew.y & 0xff000000u));
    return to;
}
// The hint of a place, or of one beside it, if it knows enough.
uint hintNear(float3 p, float3 n, float away, uint turn)
{
    float3 t, k; frame(n, t, k);
    uint level, side = hintSide(n, turn);
    float2 u = (float2(turn & 65535u, turn >> 16) / 65536.0 - 0.5) * (4.0 * cellSize(away, level));
    uint hint = hintAt(p + gCam.position + t * u.x + k * u.y, n, side, away, false);
    if (hint == NO_HINT) hint = hintAt(p + gCam.position, n, side, away, false);
    return hint != NO_HINT && hintKnows(world.Load(OFF_HINT + hint * 16u + 8u)) >= HINT_LEAST ? hint : NO_HINT;
}
uint hintBin(float3 d) { uint2 q = min(uint2(octEncode(d) * 8.0), 7u); return q.y * 8u + q.x; }
float3 hintWay(uint bin, float2 u) { return octDecode((float2(bin & 7u, bin >> 3) + u) / 8.0); }
// How much of a table's way lies before a surface.
float hintFaces(float3 way, float3 n) { return saturate((dot(way, n) + 0.2) / 1.2); }
// How bright what comes from that way is there, by the mean of the squares ("teach"): what fills a 64th of a table's way by an eighth of its light.
float hintFrom(uint hint, float3 d) { return asfloat(world.Load(OFF_HINT_WAY + hint * 512u + hintBin(d) * 8u)) * gLevel / max(gCam.exposure, 1e-20); }
float hintTotal(uint packed) { return asfloat((packed & 0x3ffffu) << 13); }
// How likely the hint a pixel took was to send a ray that way.
float hintChance(uint packed, float3 d, float3 n)
{
    uint bin = hintBin(d);
    float its = asfloat(world.Load(OFF_HINT_WAY + (packed >> 18) * 512u + bin * 8u)) * hintFaces(hintWay(bin, 0.5), n), s = abs(d.x) + abs(d.y) + abs(d.z);
    return 16.0 * its / (hintTotal(packed) * s * s * s);
}
float sq(float x) { return x * x; }
// The mean of the squares is learned: a way is worth more rays the more what
// comes from there differs, not only the more there is.
void teach(uint hint, float3 d, float3 came)
{
    uint at = OFF_HINT_NEW + hint * 512u + hintBin(d) * 8u, old;
    world.InterlockedAdd(at, uint(min(sq(lum(came) * gCam.exposure / gLevel), 65000.0) * 8.0 + 0.5), old);
    world.InterlockedAdd(at + 4u, 1u, old);
}
// How much of the sky is seen from there, 0 to 1: indoors next to nothing.
float openThere(uint hint) { return float(world.Load(OFF_HINT + hint * 16u + 12u) >> 24) / 255.0; }
// The light that was cut from what pixels found goes to all the pixels around, by
// the way it came: it is from a window or a door, or from what one of them lights.
// To each as much as it faces there, or folds and corners lose their light and
// their dark side.
struct Cut
{
    float3 lean; // by which way it came, each for as much as it brought: as long as 1 if all came by the same
    float least; // what faces there no more than this had nothing cut: all of it was below the bound
};
Cut cutOf(uint hint) { Cut c; c.lean = asfloat(world.Load3(OFF_HINT_CUT + hint * CUT_BYTES + 48u)); c.least = asfloat(world.Load(OFF_HINT_CUT + hint * CUT_BYTES + 68u)); return c; }
// How much what faces "n" faces there, 1 while no way is known; what some of the ways behind it bring nothing to has a little more, the less they are one.
float cutFaces(Cut c, float3 n)
{
    float one_ = length(c.lean), x = dot(c.lean, n), k = 0.3 * saturate(1.0 - one_);
    return one_ > 0.0 ? max(0.5 * (x + sqrt(x * x + k * k)), 0.01) : 1.0;
}
// How much of what was cut falls on it.
float cutFalls(Cut c, float3 n)
{
    float more = cutFaces(c, n) - c.least;
    return 0.5 * (more + sqrt(more * more + 0.003));
}
// "cut": what was taken from the light of a pixel that faces "n", "lean" by which ways, each for as much as it had, "stays" how much of each was left, in parts of
// it, the same way; "ways": of how many, those that led nowhere too, or it would be too much. (All pixels there together get what all of them lost, no more and
// no less, whatever each one lost: the mean of the light is divided by the mean of how much falls on them.)
void teachCut(uint hint, float3 cut, float3 lean, float stays, float3 n, uint ways)
{
    uint at = OFF_HINT_CUT + hint * CUT_BYTES, old;
    Cut c = cutOf(hint);
    float falls = cutFalls(c, n), as_ = gCam.exposure / gLevel, high = max(cut.x, max(cut.y, cut.z)) * as_;
    world.InterlockedAdd(at + 12u, ways, old);
    world.InterlockedAdd(at + 28u, uint(falls * float(ways) * 1024.0 + 0.5), old);
    if (!(high > 0.0) || !isfinite(high)) return;
    as_ *= 64.0 * min(2000.0 / high, 1.0);
    uint3 v = uint3(cut * as_ + 0.5);
    int3 w = int3(round(lean * as_));
    if (v.x) world.InterlockedAdd(at, v.x, old);
    if (v.y) world.InterlockedAdd(at + 4u, v.y, old);
    if (v.z) world.InterlockedAdd(at + 8u, v.z, old);
    if (w.x) world.InterlockedAdd(at + 16u, uint(w.x), old);
    if (w.y) world.InterlockedAdd(at + 20u, uint(w.y), old);
    if (w.z) world.InterlockedAdd(at + 24u, uint(w.z), old);
    // (Of a way of which a third was left, what faces there a third as much would have had nothing cut.)
    uint least = uint(stays * cutFaces(c, n) * as_ + 0.5);
    if (least) world.InterlockedAdd(at + 64u, least, old);
}
// The mean of it, and how much falls on the mean pixel. (false: not known yet, and nothing is to be cut there)
bool cutKnown(uint hint, out float3 back, out float face)
{
    uint4 v = world.Load4(OFF_HINT_CUT + hint * CUT_BYTES + 32u);
    bool known = cutWays(v.w) > CUT_LEAST && all(isfinite(asfloat(v.xyz)));
    face = max(asfloat(world.Load(OFF_HINT_CUT + hint * CUT_BYTES + 60u)), 1e-3);
    back = known ? asfloat(v.xyz) * (gLevel / max(gCam.exposure, 1e-20)) : 0.0;
    return known;
}
// Once a frame: what was found goes into the tables.
groupshared float2 gsTold[64];
groupshared uint gsCame[64];
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void hints(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    gTick = world.Load(0);
    uint hint = group.y * 256u + group.x, at = OFF_HINT_WAY + hint * 512u + lane * 8u, new_ = OFF_HINT_NEW + hint * 512u + lane * 8u;
    uint4 head = world.Load4(OFF_HINT + hint * 16u);
    bool now = head.x != 0u && gTick - head.y <= 1u;
    gsCame[lane] = 0u;
    if (now)
    {
        uint2 found = world.Load2(new_);
        gsCame[lane] = found.y;
        float2 had = head.z >= HINT_NEW ? 0.0 : float2(f16tof32(world.Load(at + 4u)), f16tof32(world.Load(at + 4u) >> 16));
        had.y = min(had.y, 512.0) * HINT_KEEP;
        float many = had.y + float(found.y), mean = many > 0.0 ? (had.x * had.y + float(found.x) / 8.0) / many : 0.0;
        if (!isfinite(mean)) { mean = 0.0; many = 0.0; }
        gsTold[lane] = float2(mean, many);
        world.Store2(new_, 0u);
        world.Store(at + 4u, f32tof16(min(mean, 60000.0)) | f32tof16(min(many, 60000.0)) << 16);
    }
    else gsTold[lane] = 0.0;
    GroupMemoryBarrierWithGroupSync();
    if (!now) return;
    float2 all_ = 0.0;
    [loop] for (uint i = 0; i < 64u; i++) all_ += float2(gsTold[i].x * min(gsTold[i].y, 1.0), min(gsTold[i].y, 1.0));
    float usual = all_.x / max(all_.y, 1e-3);
    // Of ways that nothing is known of: what is usual here.
    world.Store(at, asuint(sqrt(max((gsTold[lane].x * gsTold[lane].y + usual) / (gsTold[lane].y + 1.0), 0.0004 * usual)) + 1e-9));
    if (lane == 0u)
    {
        // All that comes to a surface of its side, by what the ways before it are
        // worth: the bound on a ray there ("settle") goes by it.
        float many = 0.0, worth_ = 0.0, faces_ = 0.0;
        uint side = head.z >= HINT_NEW ? head.z & 7u : head.z >> 29, came = 0u;
        float3 up = sideWay(side);
        [loop] for (uint j = 0; j < 64u; j++)
        {
            float f = hintFaces(hintWay(j, 0.5), up);
            many += gsTold[j].y; came += gsCame[j]; faces_ += f;
            worth_ += f * sqrt(max((gsTold[j].x * gsTold[j].y + usual) / (gsTold[j].y + 1.0), 0.0004 * usual));
        }
        world.Store(OFF_HINT + hint * 16u + 8u, packKnows(many, worth_ / max(faces_, 1e-3), side));
        uint cutAt = OFF_HINT_CUT + hint * CUT_BYTES;
        uint4 cut = world.Load4(cutAt), by_ = world.Load4(cutAt + 16u), kept = head.z >= HINT_NEW ? 0u : world.Load4(cutAt + 32u);
        float4 which = head.z >= HINT_NEW ? 0.0 : asfloat(world.Load4(cutAt + 48u));
        float least = head.z >= HINT_NEW ? 0.0 : asfloat(world.Load(cutAt + 68u));
        if (!all(isfinite(asfloat(kept.xyz))) || !all(isfinite(which)) || !isfinite(least)) { kept = 0u; which = 0.0; least = 0.0; }
        float3 back = asfloat(kept.xyz), told = float3(cut.xyz) / 64.0;
        which.xyz *= lum(back); least *= lum(back);
        float ways = float(cut.w), of_ = cutWays(kept.w);
        float2 soon = cutSoon(kept.w);
        // Lamps that go on or off (992: how much changed just now): it is found
        // anew then, what is known at once much less.
        float changed = asfloat(world.Load(992));
        float anew = changed >= 0.0 ? saturate(2.0 * changed) : 0.0;
        of_ = min(of_, 1e6) * lerp(CUT_KEEP, 0.02, anew); soon.y = min(soon.y, 1e6) * lerp(CUT_SOON, 0.02, anew);
        back = of_ + ways > 0.0 ? (back * of_ + told) / (of_ + ways) : 0.0;
        which = of_ + ways > 0.0 ? (which * of_ + float4(float3(int3(by_.xyz)) / 64.0, float(by_.w) / 1024.0)) / (of_ + ways) : 0.0;
        least = of_ + ways > 0.0 ? (least * of_ + float(world.Load(cutAt + 64u)) / 64.0) / (of_ + ways) : 0.0;
        least = min(least / max(lum(back), 1e-20), 0.95);
        which.xyz /= max(max(lum(back), length(which.xyz)), 1e-20);
        soon.x = soon.y + ways > 0.0 ? (soon.x * soon.y + lum(told)) / (soon.y + ways) : 0.0;
        of_ += ways; soon.y += ways;
        // Such rays are few, and what a few frames say of them comes and goes: a
        // whole wall was seen to breathe with it. So the long mean counts, unless
        // the last frames are far from it: then the light did change, and it follows.
        float l = lum(back), held = clamp(l, soon.x / CUT_STRAY, soon.x * CUT_STRAY);
        if (held != l) { back *= l > 0.0 ? held / l : 0.0; of_ = min(of_, 2.0 * soon.y); }
        uint sky = world.Load(OFF_HINT + hint * 16u + 12u), was = sky >> 24;
        if (came > 32u)
        {
            uint now_ = uint(saturate(float(sky & 0xffffffu) / float(came)) * 255.0 + 0.5);
            was = head.z >= HINT_NEW ? now_ : was < now_ ? was + max((now_ - was) / 16u, 1u) : was > now_ ? was - max((was - now_) / 16u, 1u) : was;
            world.Store(OFF_HINT + hint * 16u + 12u, was << 24);
        }
        world.Store4(cutAt, 0u);
        world.Store4(cutAt + 16u, 0u);
        world.Store4(cutAt + 32u, uint4(asuint(back), packCut(soon.x, of_, soon.y)));
        world.Store4(cutAt + 48u, asuint(which));
        world.Store2(cutAt + 64u, uint2(0u, asuint(least)));
    }
}
