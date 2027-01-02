// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Hints: from where light comes to a place, learned from what the rays of the
// frames before found there. Most of the rays go by them, the others all around
// as ever, and each counts by how likely both together were to send it: the
// light is the same, but a small bright spot is no longer found by one ray in a
// hundred that is then worth a hundred. (Path guiding.) A hint is a table of 8 x
// 8 ways, all around the place, for a box of space and one of its six sides. The
// four ways that most comes from are known in 4 x 4 parts each: a way of the table
// is 25 degrees wide, a window at the other end of a room 5 to 10, and seven rays
// of ten went beside it into the wall.
#define HINT_LEAST 48.0 // from so many finds on a hint is followed
#define NO_HINT 0xffffffffu
#define HINT_KEEP 0.97
#define CUT_KEEP 0.99
#define CUT_SOON 0.9
#define CUT_STRAY 2.5
#define CUT_RARE 20.0 // and this many times darker than the long mean before the last frames are believed
#define CUT_ONE 8.0 // one frame counts for no more than so many times that among them
#define CUT_MOST 40000.0 // what one ray may tell, by how bright the picture is
#define CUT_UNIT 3.2 // so many parts of that are 1 in the sums
#define CUT_LEAST 256.0
// What a hint has in its third word: how much it knows (half), what usually
// comes there (half, but its last 3 bits) and the side it is of; or, before it was
// ever worked out, only the side.
#define HINT_NEW 0xfffffff0u
float hintKnows(uint v) { return v >= HINT_NEW ? 0.0 : f16tof32(v & 65535u); }
float hintUsual(uint v) { return f16tof32(((v >> 16) & 0x1fffu) << 3); }
// Whether a place with that hint has so little of the day that it asks cells of its own ("gInner", cache.hlsli).
#define INNER 0.02 // of what the sun gives what faces it
uint innerBy(uint hint)
{
    if (hint >= HINTS || !sunHigh()) return 0u;
    uint v = world.Load(OFF_HINT + hint * 16u + 8u);
    if (!(hintKnows(v) >= HINT_LEAST)) return 0u;
    return PI * hintUsual(v) * gLevel / max(gCam.exposure, 1e-20) < INNER * lum(asfloat(facts.Load3(64))) ? 1u : 2u;
}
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
        [loop] for (uint j = 0; j < HINT_BYTES; j += 16u) world.Store4(OFF_HINT_WAY + to * HINT_BYTES + j, world.Load4(OFF_HINT_WAY + from * HINT_BYTES + j));
        uint4 cut = world.Load4(OFF_HINT_CUT + from * CUT_BYTES + 32u);
        float2 soon = cutSoon(cut.w);
        world.Store4(OFF_HINT_CUT + to * CUT_BYTES + 48u, world.Load4(OFF_HINT_CUT + from * CUT_BYTES + 48u));
        world.Store3(OFF_HINT_CUT + to * CUT_BYTES + 68u, world.Load3(OFF_HINT_CUT + from * CUT_BYTES + 68u));
        world.Store4(OFF_HINT_CUT + to * CUT_BYTES + 32u, uint4(cut.xyz, packCut(soon.x, min(cutWays(cut.w), HINT_HEIR), min(soon.y, 0.25 * HINT_HEIR))));
    }
    else { knew = uint2(HINT_NEW | side, 0u); world.Store(OFF_HINT_CUT + to * CUT_BYTES + 72u, 0u); }
    if (SIGNS)
    {
        // What glows there ("signs") as well: spots know by themselves whether they still are the same.
        uint near_ = nearAt(to), i_;
        bool goes_on = hintKnows(knew.x) >= HINT_LEAST;
        [unroll] for (i_ = 1u; i_ < 2u + (NEAR_ALL + NEAR_SHOWN) / 4u; i_++) world.Store4(near_ + i_ * 16u, goes_on ? world.Load4(nearAt(from) + i_ * 16u) : 0u);
        [unroll] for (i_ = 2u + (NEAR_ALL + NEAR_SHOWN) / 4u; i_ < NEAR_BYTES / 16u; i_++) world.Store4(near_ + i_ * 16u, 0u);
        world.Store(near_ + 16u, 0u); world.Store(near_ + 28u, 0u);
        world.Store4(near_, uint4(asuint(at), goes_on ? world.Load(nearAt(from) + 12u) : 0u));
    }
    bool same = hintKnows(knew.x) >= HINT_LEAST;
    world.Store3(at_ + 4u, uint3(gTick, knew.x, same ? knew.y & 0xff000000u : 0u));
    world.Store2(OFF_HINT_UP + to * 8u, uint2(0u, same ? world.Load(OFF_HINT_UP + from * 8u + 4u) & (0xff000000u | HINT_UP_KNOWN) : 0u));
    world.Store(OFF_HINT_SKY + to * 4u, same ? world.Load(OFF_HINT_SKY + from * 4u) & HINT_OPENED : 0u);
    return to;
}
// The boxes double in size 10, 20, 40 m away. On both sides of that some pixels go by the one size and
// some by the next, others in each frame: each size gives a wall a little more or less light, and a line
// across it went along with the camera. ("away" is how far a place is, not how deep in the picture: it
// stays what it is when the camera only turns, and the cells of the light cache ask by it too.)
#define HINT_BAND 0.5 // how wide that is, in doublings
float hintFar(float away, uint turn) { return away * exp2(HINT_BAND * (float(hash32(turn ^ 0x5bd1e995u) >> 8) / 16777216.0 - 0.5)); }
// The hint of a place, or of one beside it, if it knows enough.
uint hintNear(float3 p, float3 n, float away, uint turn)
{
    away = hintFar(away, turn);
    float3 t, k; frame(n, t, k);
    uint level, side = hintSide(n, turn);
    float size = 4.0 * cellSize(away, level);
    float2 u = (float2(turn & 65535u, turn >> 16) / 65536.0 - 0.5) * size;
    // (Both rows of four at once, and with them how much each knows.)
    uint3 one = hintKey(p + gCam.position + t * u.x + k * u.y, n, side, size, level), two = hintKey(p + gCam.position, n, side, size, level), first[4], second[4];
    uint2 hint = NO_HINT, knows = 0u;
    uint i;
    [unroll] for (i = 0u; i < 4u; i++) { first[i] = world.Load3(OFF_HINT + (one.y + i) * 16u); second[i] = world.Load3(OFF_HINT + (two.y + i) * 16u); }
    [unroll] for (i = 4u; i-- > 0u;)
    {
        bool2 its = bool2(first[i].x == one.x, second[i].x == two.x);
        hint = select(its, uint2(one.y, two.y) + i, hint); knows = select(its, uint2(first[i].z, second[i].z), knows);
    }
    // (One beside it that has only begun does not stand before its own.)
    if (hintKnows(knows.x) >= HINT_LEAST) return hint.x;
    if (hintKnows(knows.y) >= HINT_LEAST) return hint.y;
    if (level < 15u)
    {
        uint coarse = hintFind(hintKey(p + gCam.position, n, side, size * 2.0, level + 1u));
        if (coarse != NO_HINT && hintKnows(world.Load(OFF_HINT + coarse * 16u + 8u)) >= HINT_LEAST) return coarse;
    }
    return NO_HINT;
}
uint hintBin(float3 d) { uint2 q = min(uint2(octEncode(d) * 8.0), 7u); return q.y * 8u + q.x; }
float3 hintWay(uint bin, float2 u) { return octDecode((float2(bin & 7u, bin >> 3) + u) / 8.0); }
// How much of a table's way lies before a surface.
float hintFaces(float3 way, float3 n) { return saturate((dot(way, n) + 0.2) / 1.2); }
// Which ways of a hint's table are known more finely: a byte for each of the four, its number and 128, or nothing.
#define FINER 4u
uint finesOf(uint hint) { return world.Load(OFF_HINT_CUT + hint * CUT_BYTES + 72u); }
// Which of the four a way of the table is; FINER: none.
uint fineOf(uint fines, uint bin)
{
    bool4 its = (uint4(fines, fines >> 8, fines >> 16, fines >> 24) & 255u) == (bin | 128u);
    return its.x ? 0u : its.y ? 1u : its.z ? 2u : its.w ? 3u : FINER;
}
// Where in the table it stands: the 64 first, then the four in their parts.
uint hintPlace(uint fines, float3 d)
{
    uint2 q = min(uint2(octEncode(d) * 32.0), 31u), c = q >> 2, p = q & 3u;
    uint bin = c.y * 8u + c.x, fine = fineOf(fines, bin);
    return fine < FINER ? 64u + fine * 16u + p.y * 4u + p.x : bin;
}
// Where in a way of the table one of its parts lies ("u": where in that).
float2 finePart(uint part, float2 u) { return (float2(part & 3u, part >> 2) + u) * 0.25; }
// How bright what comes from that way is there, by the mean of the squares ("teach"): what fills a 64th of a table's way by an eighth of its light.
float hintFrom(uint hint, float3 d) { return asfloat(world.Load(OFF_HINT_WAY + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u)) * gLevel / max(gCam.exposure, 1e-20); }
float hintTotal(uint packed) { return asfloat((packed & 0x3ffffu) << 13); }
// How likely the hint a pixel took was to send a ray that way.
float hintChance(uint packed, float3 d, float3 n)
{
    // (What a way of the table is worth is the mean of its parts.)
    uint hint = packed >> 18, at = OFF_HINT_WAY + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u;
    float its = asfloat(world.Load(at)) * hintFaces(hintWay(hintBin(d), 0.5), n), s = abs(d.x) + abs(d.y) + abs(d.z);
    return 16.0 * its / (hintTotal(packed) * s * s * s);
}
float sq(float x) { return x * x; }
// The mean of the squares is learned: a way is worth more rays the more what
// comes from there differs, not only the more there is.
void teach(uint hint, float3 d, float3 came, uint dice)
{
    uint at = OFF_HINT_NEW + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u, old;
    float s = lum(came) * gCam.exposure / gLevel;
    s = isfinite(s) ? clamp(s, 0.0, 2048.0) : 0.0;
    float luck = float(dice >> 8) * 0x1p-24;
    world.InterlockedAdd(at, uint(s * s * 0.125 + luck), old);
    world.InterlockedAdd(at + 4u, 1u, old);
}
// How much of the sky is seen from there, 0 to 1: indoors next to nothing.
float openThere(uint hint) { return float(world.Load(OFF_HINT + hint * 16u + 12u) >> 24) / 255.0; }
// The ways of a table that go up: those within some 45 degrees of the zenith.
bool goesUp(uint bin) { return hintWay(bin, 0.5).z > 0.7; }
// How much of a place is outdoors, 0 to 1. A big window lets in as much sky as a
// porch does, but there is a ceiling over the place: none of it comes from above.
// A place that sees much of the sky is outdoors whatever is over it.
float outThere(uint hint)
{
    float open_ = openThere(hint), some = smoothstep(0.03, 0.12, open_);
    uint up = world.Load(OFF_HINT_UP + hint * 8u + 4u);
    return up & HINT_UP_KNOWN ? some * max(smoothstep(0.05, 0.3, float(up >> 24) / 255.0), smoothstep(0.3, 0.5, open_)) : 0.0;
}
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
// no less, whatever each one lost: the mean of the light is divided by the mean of how much falls on them.) "left": how bright what was left of it is.
void teachCut(uint hint, float3 cut, float left, float3 lean, float stays, float3 n, uint ways, uint dice)
{
    uint at = OFF_HINT_CUT + hint * CUT_BYTES, old;
    Cut c = cutOf(hint);
    float falls = cutFalls(c, n), as_ = gCam.exposure / gLevel, high = max(cut.x, max(cut.y, cut.z)) * as_;
    float luck = float(dice >> 8) * 0x1p-24; // (up or down by chance: the parts are coarse beside what a dark corner has)
    world.InterlockedAdd(at + 12u, ways, old);
    world.InterlockedAdd(at + 28u, uint(falls * float(ways) * 1024.0 + 0.5), old);
    if (left > 0.0) world.InterlockedAdd(at + 80u, uint(min(left * as_, CUT_MOST) * CUT_UNIT + luck), old);
    if (!(high > 0.0) || !isfinite(high)) return;
    as_ *= CUT_UNIT * min(CUT_MOST / high, 1.0);
    uint3 v = uint3(cut * as_ + luck);
    int3 w = int3(floor(lean * as_ + luck));
    if (v.x) world.InterlockedAdd(at, v.x, old);
    if (v.y) world.InterlockedAdd(at + 4u, v.y, old);
    if (v.z) world.InterlockedAdd(at + 8u, v.z, old);
    if (w.x) world.InterlockedAdd(at + 16u, uint(w.x), old);
    if (w.y) world.InterlockedAdd(at + 20u, uint(w.y), old);
    if (w.z) world.InterlockedAdd(at + 24u, uint(w.z), old);
    // (Of a way of which a third was left, what faces there a third as much would have had nothing cut.)
    uint least = uint(stays * cutFaces(c, n) * as_ + luck);
    if (least) world.InterlockedAdd(at + 64u, least, old);
}
// The mean of it, how much falls on the mean pixel, and how bright what was left is on the mean. (false: not known yet, and nothing is to be cut there)
bool cutKnown(uint hint, out float3 back, out float face, out float left)
{
    uint4 v = world.Load4(OFF_HINT_CUT + hint * CUT_BYTES + 32u);
    uint falls = world.Load(OFF_HINT_CUT + hint * CUT_BYTES + 60u), stays = world.Load(OFF_HINT_CUT + hint * CUT_BYTES + 76u);
    bool known = cutWays(v.w) > CUT_LEAST && all(isfinite(asfloat(v.xyz)));
    face = max(asfloat(falls), 1e-3);
    left = asfloat(stays) * (gLevel / max(gCam.exposure, 1e-20));
    if (!isfinite(left)) left = 0.0;
    back = known ? asfloat(v.xyz) * (gLevel / max(gCam.exposure, 1e-20)) : 0.0;
    return known;
}
// Once a frame: what was found goes into the tables.
groupshared float2 gsTold[64], gsFine[64]; // of each way, and of each part of the four: the mean of the squares, and of how many
groupshared uint gsCame[64], gsFineCame[64], gsFines;
// What takes all 64 ways is added up in each wave, then from wave to wave, however many lanes those have.
groupshared float4 gsWaveTold[64]; // what came by how well it is known; that, 1 a way at most; how often; how much of its ways lies before the hint's side
groupshared uint2 gsWaveCame[64];  // rays, those of them that went up
groupshared float gsWaveWorth[64];
groupshared uint gsWaves[2];
groupshared float gsHintChanged;
// What is kept and what the last frame found are in its steps of how bright a picture is. By how much such a step is another in this frame ("settings"): else what
// the hints give back on a wall went up and down with whatever else came into the picture.
static float gStep = 1.0;
float2 hintTold(uint at, uint2 found, bool new_, float keep)
{
    uint kept = new_ ? 0u : world.Load(at + 4u);
    float had = min(f16tof32(kept >> 16), 512.0) * keep, many = had + float(found.y), mean = many > 0.0 ? sq(gStep) * (sq(f16tof32(kept)) * had + float(found.x) * 8.0) / many : 0.0;
    return isfinite(mean) ? float2(mean, many) : 0.0;
}
uint packTold(float2 told) { return f32tof16(min(sqrt(max(told.x, 0.0)), 60000.0)) | f32tof16(min(told.y, 60000.0)) << 16; }
float hintWorth(float2 told, float else_, float least) { return sqrt(max((told.x * told.y + else_) / (told.y + 1.0), least)) + 1e-9; }
// What a part of one of the four is worth. Half a metre beside, where the hint counts too, a window stands a little further: some of what is known of the parts
// next to it counts for it, and it is never quite forgotten.
float fineWorth(uint fine, uint part, float mean, float usual)
{
    uint at = fine * 16u, x = part & 3u, y = part >> 2;
    float beside = gsFine[at + y * 4u + max(x, 1u) - 1u].x + gsFine[at + y * 4u + min(x + 1u, 3u)].x + gsFine[at + (max(y, 1u) - 1u) * 4u + x].x + gsFine[at + min(y + 1u, 3u) * 4u + x].x;
    return hintWorth(float2(0.8 * gsFine[at + part].x + 0.05 * beside, gsFine[at + part].y), mean, max(0.01 * mean, 0.0004 * usual));
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void hints(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    gTick = facts.Load(0);
    gStep = asfloat(facts.Load(120));
    if (!(gStep > 0.0)) gStep = 1.0;
    uint hint = group.y * 256u + group.x, at = OFF_HINT_WAY + hint * HINT_BYTES + lane * 8u, new_ = OFF_HINT_NEW + hint * HINT_BYTES + lane * 8u, i;
    uint4 head = world.Load4(OFF_HINT + hint * 16u);
    bool now = head.x != 0u && gTick - head.y <= 1u, first = head.z >= HINT_NEW;
    if (!now) return; // (all of a group alike: none waits for the others then)
    if (lane == 0u)
    {
        gsWaves[0] = gsWaves[1] = 0u;
        float ch = asfloat(facts.Load(992));
        if (!(ch >= 0.0) || !isfinite(ch)) ch = 0.0;
        if (QUICK)
        {
            gFull = facts.Load2(16);
            gCam = factCamera(FACT_CAM);
            float3 hw = asfloat(world.Load3(nearAt(hint)));
            if (all(isfinite(hw)) && any(hw != 0.0))
            {
                float3 p = hw - gCam.position;
                if (gridLampDirty(p) || gridDoorDirty(p)) ch = max(ch, 0.8);
                axes(FACT_CAM);
                float deep = dot(p, gZ);
                if (deep > 0.05)
                {
                    float2 uv = float2(dot(p, gX), -dot(p, gY)) / deep * 0.5 + 0.5;
                    if (all(uv >= 0.0) && all(uv < 1.0))
                        ch = max(ch, tileChangeOf(uint2(uv * float2(gFull)) >> 3));
                }
            }
        }
        gsHintChanged = ch;
    }
    GroupMemoryBarrierWithGroupSync();
    float keep_ = QUICK ? lerp(HINT_KEEP, 0.35, saturate(2.0 * gsHintChanged)) : HINT_KEEP;
    uint fines = first ? 0u : finesOf(hint), slot = lane >> 4, mine = (fines >> (slot * 8u)) & 255u;
    uint2 found = world.Load2(new_), finer = world.Load2(new_ + 512u);
    float2 ownTold = hintTold(at, found, first, keep_);
    uint ownCame = found.y;
    gsTold[lane] = ownTold; gsCame[lane] = ownCame;
    gsFine[lane] = mine ? hintTold(at + 512u, finer, first, keep_) : 0.0;
    gsFineCame[lane] = mine ? finer.y : 0u;
    world.Store2(new_, 0u); world.Store2(new_ + 512u, 0u);
    GroupMemoryBarrierWithGroupSync();
    // Of one known in its parts, all of them together.
    uint fine = fineOf(fines, lane);
    if (fine < FINER)
    {
        float2 told = 0.0;
        uint came_ = 0u;
        [unroll] for (i = 0u; i < 16u; i++) { told += gsFine[fine * 16u + i]; came_ += gsFineCame[fine * 16u + i]; }
        ownTold = float2(told.x / 16.0, told.y); ownCame = came_;
        gsTold[lane] = ownTold; gsCame[lane] = ownCame;
    }
    uint side = first ? head.z & 7u : head.z >> 29, wave;
    float faces = hintFaces(hintWay(lane, 0.5), sideWay(side));
    float4 told_ = WaveActiveSum(float4(ownTold.x * min(ownTold.y, 1.0), min(ownTold.y, 1.0), ownTold.y, faces));
    uint2 came_ = WaveActiveSum(uint2(ownCame, goesUp(lane) ? ownCame : 0u));
    if (WaveIsFirstLane()) { InterlockedAdd(gsWaves[0], 1u, wave); gsWaveTold[wave] = told_; gsWaveCame[wave] = came_; }
    GroupMemoryBarrierWithGroupSync();
    float2 all_ = 0.0;
    [loop] for (i = 0u; i < gsWaves[0]; i++) all_ += gsWaveTold[i].xy;
    float usual = all_.x / max(all_.y, 1e-3);
    float baseWorth = sqrt(max((ownTold.x * ownTold.y + usual) / (ownTold.y + 1.0), 0.0004 * usual));
    float worth_ = WaveActiveSum(faces * baseWorth);
    if (WaveIsFirstLane()) { InterlockedAdd(gsWaves[1], 1u, wave); gsWaveWorth[wave] = worth_; }
    if (lane == 0u)
    {
        // Which four those are: one way a frame takes the place of one that has less than half as much.
        float3 up = sideWay(side);
        float most_ = 0.0, least = 1e30;
        uint best = 64u, worst = 0u;
        [loop] for (i = 0u; i < 64u; i++)
        {
            float its = gsTold[i].y >= 4.0 && fineOf(fines, i) == FINER ? gsTold[i].x * hintFaces(hintWay(i, 0.5), up) : 0.0;
            if (its > most_) { most_ = its; best = i; }
        }
        [unroll] for (i = 0u; i < FINER; i++)
        {
            uint its_ = (fines >> (i * 8u)) & 255u;
            float its = its_ ? gsTold[its_ & 63u].x * hintFaces(hintWay(its_ & 63u, 0.5), up) : -1.0;
            if (its < least) { least = its; worst = i; }
        }
        gsFines = best < 64u && most_ > 2.0 * least ? (fines & ~(255u << (worst * 8u))) | (best | 128u) << (worst * 8u) : fines;
    }
    GroupMemoryBarrierWithGroupSync();
    // Of ways that nothing is known of: what is usual here.
    float mean_ = baseWorth + 1e-9;
    if (fine < FINER && fineOf(gsFines, lane) == fine)
    {
        mean_ = 0.0;
        [unroll] for (i = 0u; i < 16u; i++) mean_ += fineWorth(fine, i, ownTold.x, usual) / 16.0;
    }
    world.Store2(at, uint2(asuint(mean_), packTold(ownTold)));
    uint its = (gsFines >> (slot * 8u)) & 255u;
    if (its)
    {
        // (One that has just become one of them begins as it was, all parts alike.)
        float2 whole_ = gsTold[its & 63u];
        if (its == mine) world.Store2(at + 512u, uint2(asuint(fineWorth(slot, lane & 15u, whole_.x, usual)), packTold(gsFine[lane])));
        else world.Store2(at + 512u, uint2(asuint(hintWorth(whole_, usual, 0.0004 * usual)), packTold(float2(whole_.x, clamp(whole_.y / 16.0, 0.25, 4.0)))));
    }
    if (lane == 0u && (first || gsFines != fines)) world.Store(OFF_HINT_CUT + hint * CUT_BYTES + 72u, gsFines);
    if (lane == 0u)
    {
        // All that comes to a surface of its side, by what the ways before it are
        // worth: the bound on a ray there ("settle") goes by it.
        told_ = 0.0; came_ = 0u; worth_ = 0.0;
        [loop] for (uint j = 0u; j < gsWaves[0]; j++) { told_ += gsWaveTold[j]; came_ += gsWaveCame[j]; }
        [loop] for (uint j = 0u; j < gsWaves[1]; j++) worth_ += gsWaveWorth[j];
        uint came = came_.x, rose = came_.y;
        world.Store(OFF_HINT + hint * 16u + 8u, packKnows(told_.z, worth_ / max(told_.w, 1e-3), side));
        uint cutAt = OFF_HINT_CUT + hint * CUT_BYTES;
        uint4 cut = world.Load4(cutAt), by_ = world.Load4(cutAt + 16u), kept = head.z >= HINT_NEW ? 0u : world.Load4(cutAt + 32u);
        float4 which = head.z >= HINT_NEW ? 0.0 : asfloat(world.Load4(cutAt + 48u));
        float least = head.z >= HINT_NEW ? 0.0 : asfloat(world.Load(cutAt + 68u));
        uint2 stayed = world.Load2(cutAt + 76u);
        float left = head.z >= HINT_NEW || !isfinite(asfloat(stayed.x)) ? 0.0 : asfloat(stayed.x) * gStep;
        if (!all(isfinite(asfloat(kept.xyz))) || !all(isfinite(which)) || !isfinite(least)) { kept = 0u; which = 0.0; least = 0.0; }
        float unit = gStep / CUT_UNIT;
        float3 back = asfloat(kept.xyz) * gStep, told = float3(cut.xyz) * unit;
        float was_ = lum(back);
        which.xyz *= was_; least *= was_;
        float ways = float(cut.w), of_ = cutWays(kept.w);
        float2 soon = cutSoon(kept.w) * float2(gStep, 1.0);
        // Lamps that go on or off (992 or per-tile change): it is found
        // anew then, what is known at once much less.
        float changed = QUICK ? gsHintChanged : asfloat(facts.Load(992));
        float anew = changed >= 0.0 ? saturate(2.0 * changed) : 0.0;
        of_ = min(of_, 1e6) * lerp(CUT_KEEP, 0.02, anew); soon.y = min(soon.y, 1e6) * lerp(CUT_SOON, 0.02, anew);
        back = of_ + ways > 0.0 ? (back * of_ + told) / (of_ + ways) : 0.0;
        which = of_ + ways > 0.0 ? (which * of_ + float4(float3(int3(by_.xyz)) * unit, float(by_.w) / 1024.0)) / (of_ + ways) : 0.0;
        left = of_ + ways > 0.0 ? (left * of_ + float(stayed.y) * unit) / (of_ + ways) : 0.0;
        least = of_ + ways > 0.0 ? (least * of_ + float(world.Load(cutAt + 64u)) * unit) / (of_ + ways) : 0.0;
        least = min(least / max(lum(back), 1e-20), 0.95);
        which.xyz /= max(max(lum(back), length(which.xyz)), 1e-20);
        float just = of_ > CUT_LEAST ? min(lum(told), CUT_ONE * max(was_, lum(back)) * ways) : lum(told);
        soon.x = soon.y + ways > 0.0 ? (soon.x * soon.y + just) / (soon.y + ways) : 0.0;
        of_ += ways; soon.y += ways;
        // Such rays are few, and what a few frames say of them comes and goes: a
        // whole wall was seen to breathe with it. So the long mean counts, unless
        // the last frames are far from it: then the light did change, and it follows.
        // (A small lamp far away is found by one ray in some thousand, for a box of space every thirtieth frame. That one frame is no change, and that nothing
        // came since is none either: believed as one, the mean went up at once and was gone ten frames later.)
        float l = lum(back), held = clamp(l, soon.x / CUT_STRAY, soon.x * CUT_RARE);
        if (held != l) { back *= l > 0.0 ? held / l : 0.0; of_ = min(of_, 2.0 * soon.y); }
        // Over as many frames as it takes, the rays and those that got to the sky alike.
        uint sky = world.Load(OFF_HINT + hint * 16u + 12u), was = sky >> 24, ago = world.Load(OFF_HINT_SKY + hint * 4u);
        came += ago & ~HINT_OPENED;
        if (came >= HINT_OPEN)
        {
            uint now_ = uint(saturate(float(sky & 0xffffffu) / float(came)) * 255.0 + 0.5);
            was = !(ago & HINT_OPENED) ? now_ : was < now_ ? was + max((now_ - was) / 16u, 1u) : was > now_ ? was - max((was - now_) / 16u, 1u) : was;
            world.Store(OFF_HINT + hint * 16u + 12u, was << 24);
            ago = HINT_OPENED; came = 0u;
        }
        world.Store(OFF_HINT_SKY + hint * 4u, (ago & HINT_OPENED) | came);
        // The same for those that went up. What looks down sends none: how open it
        // is says all of it.
        uint2 up_ = world.Load2(OFF_HINT_UP + hint * 8u);
        rose += up_.y & 0xffffu;
        if (side == 5u) world.Store2(OFF_HINT_UP + hint * 8u, uint2(0u, 0xff000000u | HINT_UP_KNOWN));
        else if (rose >= HINT_UP_LEAST)
        {
            uint now_ = uint(saturate(float(up_.x) / float(rose)) * 255.0 + 0.5), had_ = up_.y >> 24;
            had_ = !(up_.y & HINT_UP_KNOWN) ? now_ : had_ < now_ ? had_ + max((now_ - had_) / 16u, 1u) : had_ > now_ ? had_ - max((had_ - now_) / 16u, 1u) : had_;
            world.Store2(OFF_HINT_UP + hint * 8u, uint2(0u, had_ << 24 | HINT_UP_KNOWN));
        }
        else world.Store(OFF_HINT_UP + hint * 8u + 4u, (up_.y & 0xffff0000u) | rose);
        world.Store4(cutAt, 0u);
        world.Store4(cutAt + 16u, 0u);
        world.Store4(cutAt + 32u, uint4(asuint(back), packCut(soon.x, of_, soon.y)));
        world.Store4(cutAt + 48u, asuint(which));
        world.Store2(cutAt + 64u, uint2(0u, asuint(least)));
        world.Store2(cutAt + 76u, uint2(asuint(left), 0u));
    }
}
