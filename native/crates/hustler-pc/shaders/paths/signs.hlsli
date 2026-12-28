// From VIPT 0.3.4 by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later.
// Changed for NEAT: this file is new and stands on its hints and its light cache.
// What glows, neon, screens, lit panels, sends light to all around it. A ray finds a small bright one once in thousands
// and is then worth thousands: noise, or nothing. So the rays that do meet something that glows leave its place behind,
// and a part of all ways is sent there from then on.
//  - A spot is what glows in a box of the world of a metre, larger farther away: the smallest ellipsoid, or nearly
//    ("SPOT_WIDE"), that holds the places found on it. A tube makes a stick of it, a sign a flat disc.
//  - Each hint (hints.hlsli) keeps the two dozen spots that give the most there, and learns what really comes from each:
//    one behind a wall soon gets next to no ways.
//  - A way to a spot goes evenly through all of its ellipsoid as it is seen from there. How likely that is for any way is
//    known exactly, so a way counts by how likely all the sorts of ways together were to take it, whichever it was of,
//    and brings whatever it meets. No light is asked for by itself, so none can be counted twice; what is wrong or old
//    in a spot costs noise, never light; what no spot covers is found by chance as ever.
// (Several sorts of ways weighed together: Veach and Guibas 1995. Even samples of an ellipsoid, by a cone in the space where it
// is a ball: a linear change of space turns a solid angle by |det M| / |M d|^3.)
#define SPOT_LEAST 0.5     // what glows less than this many times the picture's usual light is no spot: it is found soon enough
#define SPOT_WIDE 2.5      // how many deviations an ellipsoid reaches: the corners of a rectangle lie at 2.45
#define SPOT_THIN 0.012    // half as thick as this at the least, in metres,
#define SPOT_FINE 0.0006   // and as this for each metre it is away
#define SPOT_BOX 8.0       // how large its box is near by, in the smallest cells of the light cache
#define SPOT_OFF 0.13      // and how far before a surface it is looked for, of that
#define SPOT_LONG 192.0    // how many finds a spot remembers
#define SPOT_OLD 240u      // for how many frames one stays that nothing met
#define SPOT_OUT 1.2       // from this near its ellipsoid on (squared, 1 is its skin) no ways are sent there
#define SPOT_SHARE 0.5     // the most of all ways that go to spots
#define SPOT_FAINT 0.1     // so much light from them, of the picture's usual, sends half of that
#define SPOT_BOUND 4.0     // how many times what is usual one way there may bring
#define SPOT_SHOWN 8.0     // how bright the picture has to show what only it knows of (a lamp's glass) for that to be a spot of its own, for mirrors alone
#define SPOT_MOST 65000.0  // and no spot counts as brighter: a headlight at night is so many times as bright as the road before it
#define NO_SPOT 0xffffffffu
#define SHOWN_ALONE 256u   // in the word of a spot's level: it is such a one

// (It grows far slower than those cells do. When it was 16 m large 90 m away, the signals over a crossing were one spot with all lamps beside them: hardly a way
// through that met any of them, so it was soon given up, and the wet road before them had no gleam of them at all.)
float spotSize(float away, out uint level)
{
    level = away > 160.0 ? (away > 640.0 ? 3u : 2u) : away > 20.0 ? 1u : 0u;
    return CELL_M * SPOT_BOX * float(1u << level);
}
uint2 spotKey(int3 c, uint level) // ("level" with SHOWN_ALONE)
{
    uint h = hash32(uint(c.x) ^ hash32(uint(c.y) ^ hash32(uint(c.z) ^ hash32(level + 0x7d0e5a31u))));
    return uint2(hash32(h ^ (uint(c.x) * 0x9e3779b1u + uint(c.y) * 0x85ebca77u + uint(c.z) * 0xc2b2ae3du + level)) | 1u, h & (SPOTS - 4u));
}
// How bright light is for all this: by how much more than the picture's usual, as the eye sees its noise.
float spotBright(float3 light) { float v = felt(light) * gCam.exposure / gLevel; return isfinite(v) ? min(v, SPOT_MOST) : 0.0; }
// The box of a place (absolute) that faces that way.
int3 spotBox(float3 at, float3 n, float size) { return int3(floor((at + n * (SPOT_OFF * size)) / size)); } // (what lies between two is always in the same)
// A ray met something that glows. New spots, and what is found of the others, wait beside what is known until "signs"
// takes them in at the end of the frame: until then no spot changes, or "aim" and "settle" would not mean the same ones.
void spotSeen(float3 p, float3 n, float3 light, bool alone, uint turn)
{
    float bright = spotBright(light);
    if (!SIGNS || !(bright > SPOT_LEAST)) return;
    uint level, spot = NO_SPOT, seen = 0u, best = 4u, age = 8u, i;
    float3 at = p + gCam.position;
    float size = spotSize(length(p), level);
    int3 c = spotBox(at, n, size);
    if (alone) level |= SHOWN_ALONE;
    uint2 key = spotKey(c, level);
    [loop] for (i = 0u; i < 4u; i++)
    {
        uint3 v = world.Load3(spotAt(key.y + i));
        if ((v.z ? v.z : v.x) == key.x) { spot = key.y + i; seen = v.y; break; }
        uint its = v.x == 0u ? 0xffffffffu : gTick - v.y;
        if (v.z == 0u && its > age) { age = its; best = i; }
    }
    if (spot == NO_SPOT)
    {
        if (best == 4u) return;
        uint old;
        spot = key.y + best; seen = gTick - 1u;
        world.InterlockedCompareExchange(spotAt(spot) + 8u, 0u, key.x, old);
        if (old != 0u && old != key.x) return;
        if (old == 0u) world.Store4(spotAt(spot) + 112u, uint4(asuint(c), level));
    }
    // (Of many rays that meet the same one some do, or they would stand in line for it.)
    if (seen == gTick && (turn & 7u)) return;
    if (seen != gTick) world.Store(spotAt(spot) + 4u, gTick);
    uint3 q = min(uint3(saturate(((at - float3(c) * size) / size + SPOT_OFF) / (1.0 + 2.0 * SPOT_OFF)) * 1024.0), 1023u);
    world.Store2(spotAt(spot) + 128u + ((turn >> 3) & 15u) * 8u, uint2(0x80000000u | q.x | q.y << 10 | q.z << 20, packEnd(n) | f32tof16(bright) << 16));
}

// The spot a place belongs to, with whose turn it is above its number.
uint spotOf(float3 p, float3 n, bool alone)
{
    uint level;
    float size = spotSize(length(p), level);
    uint2 key = spotKey(spotBox(p + gCam.position, n, size), level | (alone ? SHOWN_ALONE : 0u));
    [loop] for (uint i = 0u; i < 4u; i++) if (world.Load(spotAt(key.y + i)) == key.x) return (key.y + i) | (world.Load(spotAt(key.y + i) + 12u) & 7u) << 12;
    return NO_SPOT;
}

#ifdef TILE_SPOTS
// The pixels of a tile go by two hints at the most ("aim"). Each hint keeps two dozen spots and sixteen more for mirrors, and all of them weighed by each pixel,
// twice a frame, took a fifth of the time all of this takes. So a tile chooses TILE_EACH of both sorts for its 64 pixels ("tileChosen"): those that give the most
// at one of them, by chance where they are alike, others in each frame. "settle" goes by the same as "aim" (OFF_NEARBY). Which ones these are is noise and never
// light, as with all of this: a way counts by how likely it was to be taken by those that were there.
#define TILE_EACH 8u
#define TILE_ALL (2u * TILE_EACH)
#define TILE_LEAN 0.3   // so much the pixels of a tile may lean to each other
#define TILE_BEST 0.1   // how much it counts what a spot gave the best of the pixels there lately ("nearBest")
#define TILE_SURE 3.0   // and so many times as much as at that one place all of them may give at others of the tile
groupshared uint gsSpotHint[2], gsSpotRow[2u * TILE_ALL], gsSpotPlace[2u * TILE_ALL]; // which hints, what they keep of the chosen spots, which of its own each is
groupshared uint4 gsSpotAt[2u * TILE_ALL], gsSpotIs[2u * TILE_ALL];
groupshared uint3 gsSpotLean[2u * TILE_ALL];
groupshared float gsSpotKey[NEAR_ALL];
groupshared uint gsSpotTile[8]; // as OFF_NEARBY has it
uint nearbyAt(uint2 tile) { return OFF_NEARBY + (tile.y * ((gFull.x + 7u) >> 3) + tile.x) * 32u; }
#endif
// A spot as it is seen from a place. "i", "l": the ellipsoid, as the triangle of a matrix that makes it of a ball: what
// is on its diagonal, turned over, and the three below that.
struct Spot { bool there; float3 to, i, l, face; float worth; };
Spot spotFrom(uint which, uint4 a, uint4 b, uint3 c, float3 from)
{
    Spot s;
    s.there = b.w >> 24 == (0x80u | ((which >> 12) & 7u));
    s.to = asfloat(a.xyz) - gCam.position - from; s.worth = asfloat(a.w);
    s.i = asfloat(b.xyz); s.l = asfloat(c);
    s.face = endFace(b.w & 65535u) * (float((b.w >> 16) & 255u) / 255.0);
    return s;
}
Spot spotFrom(uint which, float3 from)
{
    uint at = spotAt(which & (SPOTS - 1u));
    return spotFrom(which, world.Load4(at + 16u), world.Load4(at + 32u), world.Load3(at + 48u), from);
}
float3 ballOf(Spot s, float3 v)
{
    float x = v.x * s.i.x, y = (v.y - s.l.x * x) * s.i.y;
    return float3(x, y, (v.z - s.l.y * x - s.l.z * y) * s.i.z);
}
float3 outOfBall(Spot s, float3 v) { return float3(v.x / s.i.x, s.l.x * v.x + v.y / s.i.y, s.l.y * v.x + s.l.z * v.y + v.z / s.i.z); }
// The cone around a ball of 1 that is so far away (squared): 1 less its cosine.
float ballCone(float v2) { float s2 = 1.0 / v2; return s2 / (1.0 + sqrt(max(1.0 - s2, 0.0))); }
// How much light it may send there: what is known to come from it, squared ("worth"), by how large it is seen and how much
// before the surface it lies. "v": where its middle is for its ball. "lean": the surface may lean by so much, and be near it.
float spotWeight(Spot s, float worth_, float3 n, float lean, out float3 v)
{
    v = ballOf(s, s.to);
    float v2 = dot(v, v), d2 = dot(s.to, s.to), wide = PI;
    if (!s.there || !(d2 > 1e-8) || !isfinite(v2)) return 0.0;
    if (v2 > SPOT_OUT) { float k2 = v2 / d2; wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (s.i.x * s.i.y * s.i.z), 6.28318530718); }
    else if (lean == 0.0) return 0.0;
    float3 l = s.to * rsqrt(d2);
    float r = min(sqrt(wide * INV_PI), 1.0) + lean;
    // (What faces one way sends nothing behind it. A tube has no such way: its is short.)
    float before = saturate((dot(n, l) + r) / (1.0 + r)) * saturate((1.0 - length(s.face) - dot(s.face, l) + 0.5 * lean) * 8.0 + 0.2);
    float w = sqrt(worth_) * wide * before;
    return isfinite(w) ? w : 0.0;
}
// How likely a way to it is this one, if all to it are as likely.
float spotChance(Spot s, float3 v, float3 d)
{
    float3 u = ballOf(s, d), c = cross(u, v);
    float u2 = dot(u, u);
    if (!(dot(u, v) > 0.0) || !(dot(c, c) <= u2)) return 0.0;
    return s.i.x * s.i.y * s.i.z / (6.28318530718 * ballCone(dot(v, v)) * u2 * sqrt(u2));
}
float3 spotWay(Spot s, float3 v, float2 u)
{
    float v2 = dot(v, v), h = u.x * ballCone(v2), r = sqrt(max(h * (2.0 - h), 0.0)), phi = 6.28318530718 * u.y;
    float3 m = v * rsqrt(v2), t, k;
    frame(m, t, k);
    return normalize(outOfBall(s, m * (1.0 - h) + (t * cos(phi) + k * sin(phi)) * r));
}

// What a hint keeps of a spot: which (12 bits) and whose turn it was there (3), what came from it on the mean, squared (11, 0:
// nothing is kept here), from how many ways (6).
uint nearPack(uint which, float worth_, float ways) { return (which & 0x7fffu) | uint(clamp((log2(max(worth_, 1e-20)) + 16.0) * 42.6 + 0.5, 1.0, 2047.0)) << 15 | uint(clamp(ways, 0.0, 63.0)) << 26; }
bool nearHas(uint e) { return ((e >> 15) & 2047u) != 0u; }
float nearWorth(uint e) { return exp2(float((e >> 15) & 2047u) / 42.6 - 16.0); }
uint nearRow(uint hint, uint j) { return nearAt(hint) + 32u + j * 4u; }
uint nearBest(uint hint, uint j) { return nearAt(hint) + 32u + (NEAR_ALL + j) * 4u; } // (of those for mirrors: "nearPick")
uint nearTold(uint hint, uint j) { return nearAt(hint) + 32u + (NEAR_ALL + NEAR_SHOWN) * 4u + j * 8u; }
// How many of all ways go to spots, by what comes from them and what else there is.
float spotShare(uint hint, float sum)
{
    float x = sum * INV_PI, share = SPOT_SHARE * x / (x + SPOT_FAINT + 0.3 * hintUsual(world.Load(OFF_HINT + hint * 16u + 8u)));
    return share > 0.02 ? share : 0.0;
}
// One of a hint's spots, and what the hint keeps of it (false: it has no more). "tile": one of those the tile has chosen, those for mirrors from TILE_EACH on.
#ifdef TILE_SPOTS
uint tileRow(uint hint, uint j) { return j + (hint == gsSpotHint[0] ? 0u : TILE_ALL); }
#endif
bool nearSpot(bool tile, uint hint, uint j, float3 from, out uint e, out Spot s)
{
    s = (Spot)0;
#ifdef TILE_SPOTS
    [branch] if (tile)
    {
        uint i = tileRow(hint, j);
        e = gsSpotRow[i];
        if (!nearHas(e)) return false;
        s = spotFrom(e, gsSpotAt[i], gsSpotIs[i], gsSpotLean[i], from);
        return true;
    }
#endif
    e = world.Load(nearRow(hint, j));
    if (!nearHas(e)) return false;
    s = spotFrom(e, from);
    return true;
}
// Which of its own a hint calls it.
uint nearPlace(bool tile, uint hint, uint j)
{
#ifdef TILE_SPOTS
    if (tile) return gsSpotPlace[tileRow(hint, j)];
#endif
    return j;
}
#ifdef TILE_SPOTS
// For "settle": what "aim" has chosen for the tile.
void tileSpots(uint2 tile, uint lane)
{
    if (lane >= 2u * TILE_ALL) return;
    uint slot = lane / TILE_ALL, k = lane % TILE_ALL, e = 0u;
    uint4 v = world.Load4(nearbyAt(tile) + slot * 16u);
    uint hint = (v.x & 0xffffu) - 1u, place = k < 4u ? (v.y >> (k * 8u)) & 255u : k < TILE_EACH ? (v.z >> ((k - 4u) * 8u)) & 255u
        : k - TILE_EACH < v.x >> 16 ? ((v.w >> ((k - TILE_EACH) * 4u)) & 15u) + NEAR_SPOTS + 1u : 0u;
    if (k == 0u) gsSpotHint[slot] = hint;
    if (place && hint < HINTS) e = world.Load(nearRow(hint, place - 1u));
    gsSpotRow[lane] = e; gsSpotPlace[lane] = place - 1u;
    if (!nearHas(e)) return;
    uint at = spotAt(e & (SPOTS - 1u));
    gsSpotAt[lane] = world.Load4(at + 16u); gsSpotIs[lane] = world.Load4(at + 32u); gsSpotLean[lane] = world.Load3(at + 48u);
}
#endif
#ifdef TILE_SPOTS
// Two spots that a pixel keeps for its own mirror, beside those of its hint. A hint has its eight for one of the many ways its place faces: on a curb, on the side of
// a bus, on blades of grass each pixel mirrors something else. The lamp in it was met by chance once in a hundred frames, a white dot, or was cut to nearly nothing
// where nothing else is as bright. Now whoever meets one remembers it, and the pixels around ask each other for theirs ("ownPick"): in a few frames all of
// a streak know what stands in it. (What ReSTIR does with whole ways. What is kept here is only where to look: each way is weighed by how likely it was,
// as all are, so nothing old or wrong in it brings light that is not there.)
#define OWN_SPOTS 2u
#define OWN_NONE 0x7fffu
#define OWN_FOUND 0x8000u
#define OWN_FAR 13.0 // pixels: the one that is asked for its own is no farther away than that, each way
static uint2 gPair = OWN_NONE;
uint ownAt(uint index) { return OFF_OWN + index * 4u; }
bool ownAny() { return any((gPair & OWN_NONE) != OWN_NONE); }
#endif
// For who sends ways out: what each of a hint's spots weighs at a place. ("from": where the rays start.)
struct Spots { float weight[NEAR_SPOTS]; float sum, share; uint first; }; // ("first": 0, or TILE_EACH: they are those for its mirror)
#ifdef TILE_SPOTS
#define TILE_LIGHT TILE_EACH
#else
#define TILE_LIGHT NEAR_SPOTS // (nobody asks)
#endif
Spots spotsFor(bool tile, uint hint, float3 from, float3 n)
{
    Spots o = (Spots)0;
    [loop] for (uint j = 0u; j < (tile ? TILE_LIGHT : NEAR_SPOTS); j++)
    {
        uint e; Spot s;
        if (!nearSpot(tile, hint, j, from, e, s)) break;
        float3 v;
        o.weight[j] = spotWeight(s, nearWorth(e), n, 0.0, v);
        o.sum += o.weight[j];
    }
    o.share = spotShare(hint, o.sum);
    return o;
}
// A way to one of them (false: none, and the way is the other sorts').
bool spotTaken(bool tile, uint hint, Spots o, float3 from, float pick, float2 u, inout float3 d)
{
    float left = pick * o.sum;
    uint j = 0u, last = 0u, e;
    [loop] for (; j < (tile ? TILE_LIGHT + 2u : NEAR_SPOTS); j++) if (o.weight[j] > 0.0) { last = j; left -= o.weight[j]; if (left < 0.0) break; }
    Spot s;
#ifdef TILE_SPOTS
    [branch] if (o.first && last >= TILE_EACH) s = spotFrom(last == TILE_EACH ? gPair.x : gPair.y, from);
    else
#endif
    if (!nearSpot(tile, hint, o.first + last, from, e, s)) return false;
    float3 v = ballOf(s, s.to);
    if (!s.there || !(dot(v, v) > SPOT_OUT)) return false;
    // (As the row of rays keeps it. One that this puts out of the ellipsoid would count as a way of the other sorts.)
    float3 way = unpackNormal(packNormal(spotWay(s, v, u)));
    if (!(spotChance(s, v, way) > 0.0)) return false;
    d = way;
    return true;
}
// For who takes in what the ways found, "count" of them from ray "first" on: how likely ways to spots were to go each one's
// way, and which of them that would have been.
#define SPOT_WAYS 9u
struct SpotsMet { float chance[SPOT_WAYS]; uint which[SPOT_WAYS]; float sum, share; };
SpotsMet spotsMet(bool tile, uint hint, float3 from, float3 n, uint firstWay, uint count)
{
    SpotsMet o = (SpotsMet)0;
    float3 d[SPOT_WAYS];
    float most[SPOT_WAYS];
    uint k;
    count = min(count, SPOT_WAYS);
    [unroll] for (k = 0u; k < SPOT_WAYS; k++) { d[k] = 0.0; most[k] = 0.0; }
    [loop] for (k = 0u; k < count; k++) d[k] = unpackNormal(world.Load(firstWay + k * 8u + 4u));
    [loop] for (uint j = 0u; j < (tile ? TILE_LIGHT : NEAR_SPOTS); j++)
    {
        uint e; Spot s;
        if (!nearSpot(tile, hint, j, from, e, s)) break;
        uint place = nearPlace(tile, hint, j);
        float3 v;
        float w = spotWeight(s, nearWorth(e), n, 0.0, v);
        if (!(w > 0.0)) continue;
        o.sum += w;
        [loop] for (k = 0u; k < count; k++)
        {
            float its = w * spotChance(s, v, d[k]);
            o.chance[k] += its;
            if (its > most[k]) { most[k] = its; o.which[k] = place; }
        }
    }
    o.share = spotShare(hint, o.sum);
    [loop] for (k = 0u; k < count; k++) o.chance[k] = o.share > 0.0 && isfinite(o.chance[k]) ? o.chance[k] / o.sum : 0.0;
    return o;
}
// Of a way there and the others together: how likely it was. Then how much of that is the others', and what
// a way of that kind may bring on top of the bound the others have (by hints that know nothing of what it goes for).
float spotMixed(SpotsMet o, uint k, float others) { return (1.0 - o.share) * others + o.share * o.chance[k]; }
float spotLeft(SpotsMet o, uint k, float others) { return o.share > 0.0 && o.chance[k] > 0.0 ? saturate((1.0 - o.share) * others / spotMixed(o, k, others)) : 1.0; }
float spotSpare(SpotsMet o) { return o.share > 0.0 ? SPOT_BOUND * o.sum * INV_PI / o.share * gLevel / max(gCam.exposure, 1e-20) : 0.0; }
#ifdef TILE_SPOTS
// A rough mirror shows what glows as a wide faint gleam: the lamps of a street in wet asphalt. Its ways met a bulb once in thousands, and the bound on what one may
// bring took nearly all of that away. So some of them go to the spots as well, each spot by how much of it stands in that mirror; one that the mirror's own ways
// find often enough, as all in a smooth one, is left to those. Each hint has a few spots of its own for this ("signsNear"): a street lamp far down the road gives next to
// no light here, and yet its gleam is the brightest thing on the asphalt.
struct Lobe { Pixel s; float3 r; float alpha, seen; }; // the way it mirrors; how wide ("mirrorWay"), how much of its facets the eye sees
#define LOBE_LEAST 0.004 // smoother mirrors send none
#define SHOWN_WIDER 0.12 // so much wider a place's mirror is taken for all the pixels around it ("wideLobe")
bool dull_(Pixel s) { return mirrorSpread(s.rough) * (1.0 - abs(s.much)) > LOBE_LEAST; }
bool shownAny(uint hint) { return nearHas(gsSpotRow[tileRow(hint, TILE_EACH)]); } // whether the tile has any for mirrors
Lobe lobeOf(Pixel s)
{
    Lobe b;
    b.s = s; b.r = 2.0 * s.nv * s.n - s.back; b.alpha = max(mirrorSpread(s.rough), LOBE_LEAST);
    b.seen = 0.5 / (s.nv + stretch(s, b.alpha, s.back));
    return b;
}
// How likely "mirrorWay" is to go there.
float lobeChance(Lobe b, float3 d) { return dot(d, b.s.n) > 0.0 ? facets(b.s, b.alpha, normalize(d + b.s.back)) * b.seen : 0.0; }
// ("gives": how much of its light there is in the mirror, all in all.)
float lobeWeight(Spot s, float worth_, Lobe b, out float3 v, out float gives)
{
    v = ballOf(s, s.to); gives = 0.0;
    float v2 = dot(v, v), d2 = dot(s.to, s.to);
    if (!s.there || !(d2 > 1e-8) || !(v2 > SPOT_OUT) || !isfinite(v2)) return 0.0;
    float k2 = v2 / d2, wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (s.i.x * s.i.y * s.i.z), 6.28318530718);
    // (By the way to it that is the nearest to the mirrored one.)
    float3 l = s.to * rsqrt(d2), off = b.r - l * dot(b.r, l);
    float away = length(off), its = dot(b.r, l) > 0.0 && away <= sqrt(wide * INV_PI) ? 1.0 : sqrt(wide * INV_PI) / max(away, 1e-6);
    float met = wide * lobeChance(b, its >= 1.0 ? b.r : normalize(l + off * its)); // how often the mirror's own ways meet it, 1 and more: nearly always
    gives = sqrt(worth_) * min(met, 1.0) * saturate((1.0 - length(s.face) - dot(s.face, l)) * 8.0 + 0.2);
    if (!isfinite(gives)) gives = 0.0;
    return gives / (1.0 + 16.0 * met * met);
}
// How a place mirrors, as the pixels around may too: they face a little other ways.
Lobe wideLobe(float3 from, float3 n, float rough)
{
    Pixel s = (Pixel)0;
    s.back = -normalize(from); s.n = n;
    s.nv = dot(s.n, s.back);
    if (s.nv < 0.02) { s.n = normalize(s.n + s.back * (0.02 - s.nv)); s.nv = max(dot(s.n, s.back), 0.02); }
    s.rough = rough;
    Lobe b = lobeOf(s);
    b.alpha = sqrt(sq(b.alpha) + sq(SHOWN_WIDER));
    b.seen = 0.5 / (s.nv + stretch(s, b.alpha, s.back));
    return b;
}
// For "aim": which of a hint's spots the tile goes by, by what they give at one of its places. (NO_HINT: none. The rows are empty before.)
void tileChosen(uint lane, uint slot, uint hint, float3 from, float3 n, float4 mirror, uint turn)
{
    uint e = 0u;
    uint4 at_ = 0u, is_ = 0u;
    uint3 lean = 0u;
    float key = 0.0;
    bool shown = lane >= NEAR_SPOTS;
    if (lane < NEAR_ALL)
    {
        if (hint != NO_HINT) e = world.Load(nearRow(hint, lane));
        [branch] if (nearHas(e))
        {
            uint at = spotAt(e & (SPOTS - 1u));
            at_ = world.Load4(at + 16u); is_ = world.Load4(at + 32u); lean = world.Load3(at + 48u);
            Spot s = spotFrom(e, at_, is_, lean, from);
            float worth_ = nearWorth(e);
            float3 v;
            if (shown)
            {
                lobeWeight(s, worth_, wideLobe(from, mirror.xyz, mirror.w), v, key);
                key += TILE_BEST * asfloat(world.Load(nearBest(hint, lane - NEAR_SPOTS))) * sqrt(worth_);
            }
            else key = spotWeight(s, worth_, n, TILE_LEAN, v);
            // (Up to twice or half as much, by chance.)
            key *= exp2(float(hash32(turn ^ (lane * 0x9e3779b1u)) >> 8) * 0x1p-23 - 1.0);
            if (!isfinite(key)) key = 0.0;
        }
        gsSpotKey[lane] = key;
    }
    GroupMemoryBarrierWithGroupSync();
    if (key > 0.0)
    {
        uint place = 0u, end = shown ? NEAR_ALL : NEAR_SPOTS;
        float sum = 0.0;
        [loop] for (uint j = shown ? NEAR_SPOTS : 0u; j < end; j++) { float its = gsSpotKey[j]; sum += its; place += its > key || (its == key && j < lane) ? 1u : 0u; }
        // (Where all together would get no way, by day nearly everywhere, no pixel needs to ask.)
        if (place < TILE_EACH && spotShare(hint, sum * (shown ? TILE_SURE * PI : TILE_SURE)) > 0.0)
        {
            uint i = slot * TILE_ALL + place + (shown ? TILE_EACH : 0u);
            gsSpotRow[i] = e; gsSpotAt[i] = at_; gsSpotIs[i] = is_; gsSpotLean[i] = lean; gsSpotPlace[i] = lane;
            if (shown) { InterlockedOr(gsSpotTile[slot * 4u + 3u], (lane - NEAR_SPOTS) << (place * 4u)); InterlockedAdd(gsSpotTile[slot * 4u], 0x10000u); }
            else InterlockedOr(gsSpotTile[slot * 4u + 1u + place / 4u], (lane + 1u) << ((place & 3u) * 8u));
        }
    }
    GroupMemoryBarrierWithGroupSync();
}
// Those that stand in a mirror: of the tile, then the pixel's own (true: there is one; "j" goes on to those where the tile has no more).
bool shownSpot(uint hint, inout uint j, float3 from, out float worth_, out Spot s)
{
    [branch] if (j < TILE_EACH)
    {
        uint e;
        if (nearSpot(true, hint, TILE_EACH + j, from, e, s)) { worth_ = nearWorth(e); return true; }
        j = TILE_EACH;
    }
    uint which = (j == TILE_EACH ? gPair.x : gPair.y) & OWN_NONE;
    s = (Spot)0; worth_ = 0.0;
    if (which == OWN_NONE) return false;
    s = spotFrom(which, from); worth_ = s.worth;
    return true;
}
Spots spotsFor(uint hint, float3 from, Lobe b)
{
    Spots o = (Spots)0;
    o.first = TILE_EACH;
    if (!dull_(b.s)) return o;
    [loop] for (uint j = 0u; j < TILE_EACH + OWN_SPOTS; j++)
    {
        Spot s; float worth_, gives; float3 v;
        if (!shownSpot(hint, j, from, worth_, s)) continue;
        o.weight[j] = lobeWeight(s, worth_, b, v, gives);
        o.sum += o.weight[j];
    }
    o.share = spotShare(hint, o.sum * PI);
    return o;
}
// Which two a pixel keeps for this frame: of what it had, and of what one beside it has met itself, those that stand out the most in its mirror. (The hint's
// own count for less: they have their ways already, but the next hint may lack them.)
void ownPick(uint index, float3 place, float3 from, Lobe b, uint hint)
{
    gPair = OWN_NONE;
    if (!dull_(b.s) || (world.Load(OFF_SPOTS) | world.Load(OFF_SPOTS + 4u)) == 0u) return;
    Camera old; float3 moved; float2 at, best = 0.0; float deep;
    if (!wasAt(place, old, moved, at, deep)) return;
    uint dice = hash32(index ^ hash32(gTick ^ 0x6a09e667u)), pair = 0u;
    int2 q = int2(at * float2(gFull)), far = int2(round((float2(dice & 65535u, dice >> 16) / 32768.0 - 1.0) * OWN_FAR));
    [loop] for (uint k = 0u; k < 2u * OWN_SPOTS; k++)
    {
        if (k == OWN_SPOTS) q += far;
        if (any(q < 0) || any(q >= int2(gFull))) break;
        if (!(k & 1u)) pair = world.Load(ownAt(uint(q.y) * gFull.x + uint(q.x)));
        uint its = (pair >> ((k & 1u) * 16u)) & 0xffffu, which = its & OWN_NONE;
        if (which == OWN_NONE || (k >= OWN_SPOTS && !(its & OWN_FOUND)) || any((gPair & OWN_NONE) == which)) continue;
        Spot s = spotFrom(which, from);
        float3 v; float gives, w = lobeWeight(s, s.worth, b, v, gives);
        [loop] for (uint j = 0u; j < TILE_EACH; j++) if (((gsSpotRow[tileRow(hint, TILE_EACH + j)] ^ which) & OWN_NONE) == 0u) { w *= 0.25; break; }
        if (!(w > best.y)) continue;
        if (k >= OWN_SPOTS) its = which;
        if (w > best.x) { best = float2(w, best.x); gPair = uint2(its, gPair.x); }
        else { best.y = w; gPair.y = its; }
    }
}
// What a mirror's way found, for those that are kept: "which" of them it went for (from NEAR_ALL on; others: none of them), the spot it met (NO_SPOT: none, or
// nothing bright). One that a way went for and did not find goes sooner or later: something stands before it. (Not at once: an ellipsoid is larger than what glows.)
void ownMet(uint which, uint met, float3 from, Lobe b, uint dice)
{
    if (which >= NEAR_ALL && which != NO_SPOT)
    {
        uint k = which - NEAR_ALL;
        if (met != NO_SPOT && ((gPair[k] ^ met) & OWN_NONE) == 0u) { gPair[k] |= OWN_FOUND; return; }
        if ((dice & 7u) < ((gPair[k] & OWN_FOUND) ? 1u : 3u)) gPair[k] = OWN_NONE;
    }
    if (met == NO_SPOT || (met & OWN_NONE) == OWN_NONE) return;
    met &= OWN_NONE;
    if ((gPair.x & OWN_NONE) == met) { gPair.x |= OWN_FOUND; return; }
    if ((gPair.y & OWN_NONE) == met) { gPair.y |= OWN_FOUND; return; }
    if ((gPair.x & OWN_NONE) == OWN_NONE) { gPair.x = met | OWN_FOUND; return; }
    if ((gPair.y & OWN_NONE) != OWN_NONE)
    {
        Spot its = spotFrom(met, from), has = spotFrom(gPair.y, from);
        float3 v; float gives;
        if (!(lobeWeight(its, its.worth, b, v, gives) > lobeWeight(has, has.worth, b, v, gives))) return;
    }
    gPair.y = met | OWN_FOUND;
}
// For who takes in what such a way found: by how much it counts for one of the mirror's own ("own": how much of that is theirs, 1 all), what it may bring on top of
// their bound, and which spot it would have gone to (as the hint has them, from NEAR_ALL on the pixel's own; NO_SPOT: none).
float lobeMet(uint hint, float3 from, Lobe b, float3 d, out float own, out float spare, out uint which)
{
    float sum = 0.0, chance = 0.0, most = 0.0, sure = 0.0;
    own = 1.0; spare = 0.0; which = NO_SPOT;
    [loop] for (uint j = 0u; j < TILE_EACH + OWN_SPOTS; j++)
    {
        Spot s; float worth_, gives; float3 v;
        if (!shownSpot(hint, j, from, worth_, s)) continue;
        float w = lobeWeight(s, worth_, b, v, gives);
        if (!(w > 0.0)) continue;
        sum += w;
        float its = w * spotChance(s, v, d);
        chance += its;
        if (its > 0.0) sure += gives;
        if (its > most) { most = its; which = j < TILE_EACH ? nearPlace(true, hint, TILE_EACH + j) : NEAR_ALL + j - TILE_EACH; }
    }
    float share = spotShare(hint, sum * PI), one = SPOT_BOUND * gLevel / max(gCam.exposure, 1e-20);
    spare = one * sure;
    if (!(share > 0.0)) { which = NO_SPOT; return 1.0; }
    float mirrors_ = lobeChance(b, d), all_ = (1.0 - share) * mirrors_ + share * (isfinite(chance) ? chance / sum : 0.0);
    if (!(all_ > 0.0)) return 1.0;
    own = saturate((1.0 - share) * mirrors_ / all_);
    spare += one * (1.0 - own) * sum / share;
    return mirrors_ / all_;
}
// What such a way may bring on top of the bound when it met a spot that its hint does not keep for mirrors, or that no way needs to be sent to: as much as stands
// of that spot in the mirror. (The blades of a lawn each mirror another way, a hint keeps what stands in one of them, and the gleam of a neon tube in all others was
// cut to a thirtieth.) What it met lies at "p", with that normal.
float lobeFound(float3 p, float3 n, float3 from, Lobe b)
{
    uint which = spotOf(p, n, false);
    if (which == NO_SPOT) return 0.0;
    Spot s = spotFrom(which, from);
    if (!s.there) return 0.0;
    float3 v; float gives;
    lobeWeight(s, s.worth, b, v, gives);
    if (dot(v, v) <= SPOT_OUT) gives = sqrt(s.worth); // (right at it)
    return isfinite(gives) ? SPOT_BOUND * gives * gLevel / max(gCam.exposure, 1e-20) : 0.0;
}
#endif
// What one way to a spot found, for the hint it went by: by how bright the spot is, in 1024 parts, no more than 16 times that. (A whole wall may
// ask one hint, and the sum has to hold.)
void spotTold(uint hint, uint j, float3 came, uint turn)
{
    uint at = nearTold(hint, j), old;
    float its = asfloat(world.Load(spotAt(world.Load(nearRow(hint, j)) & (SPOTS - 1u)) + 28u));
    world.InterlockedAdd(at, uint(min(sq(spotBright(came)) / max(its, 1e-6), 16.0) * 1024.0 + float(turn & 0xffffu) / 65536.0), old);
    world.InterlockedAdd(at + 4u, 1u, old);
}

// Which spot a way met there, by what came (NO_SPOT: none, or that is not bright). "shown": it was the picture that had it.
uint spotMet(bool shown, float3 p, float3 n, float3 came)
{
    if (!(spotBright(came) > (shown ? 0.25 * SPOT_SHOWN : SPOT_LEAST))) return NO_SPOT;
    uint which = shown ? spotOf(p, n, true) : NO_SPOT;
    return which == NO_SPOT ? spotOf(p, n, false) : which;
}
// A way that did not go by them met something bright: if that is a spot, the hint should have it, for it is seen from there. ("mirror": it was one of a mirror's.)
void spotMissed(uint hint, bool mirror, uint which)
{
    if (which != NO_SPOT) world.Store(nearAt(hint) + (mirror ? 28u : 16u), which | 0x80000000u);
}

// Once a frame, when all rays are through: what was found goes into the spots.
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void signs(uint spot : SV_DispatchThreadID)
{
    header();
    if (spot >= SPOTS) return;
    uint at = spotAt(spot), k;
    uint4 head = world.Load4(at);
    bool anew = head.z != 0u;
    if (anew) head = uint4(head.z, gTick, 0u, head.w + 1u);
    else if (head.x == 0u) return;
    float3 mean = 0.0, squares = 0.0, mixed = 0.0, face = 0.0;
    float found = 0.0, bright = 0.0;
    [loop] for (k = 0u; k < 16u; k++)
    {
        uint2 v = world.Load2(at + 128u + k * 8u);
        if (!(v.x >> 31)) continue;
        float3 p = (float3(v.x & 1023u, (v.x >> 10) & 1023u, (v.x >> 20) & 1023u) + 0.5) / 1024.0 * (1.0 + 2.0 * SPOT_OFF) - SPOT_OFF - 0.5;
        found += 1.0; mean += p; squares += p * p; mixed += p.xxy * p.yzz; face += endFace(v.y & 65535u); bright += sq(f16tof32(v.y >> 16));
    }
    if (found > 0.0) [unroll] for (k = 0u; k < 8u; k++) world.Store4(at + 128u + k * 16u, 0u);
    if (anew ? found == 0.0 : gTick - head.y > SPOT_OLD)
    {
        // Nothing meets it any more: it is off, or gone.
        world.Store4(at, uint4(0u, 0u, 0u, head.w)); world.Store(at + 44u, 0u);
        return;
    }
    if (found > 0.0)
    {
        uint4 where = world.Load4(at + 112u);
        float had = 0.0;
        mean /= found; squares /= found; mixed /= found; face /= found; bright /= found;
        if (!anew)
        {
            uint4 a = world.Load4(at + 64u);
            uint b = world.Load(at + 44u);
            had = min(asfloat(a.x), SPOT_LONG);
            float part = found / (had + found);
            mean = lerp(asfloat(a.yzw), mean, part);
            squares = lerp(asfloat(world.Load3(at + 80u)), squares, part); mixed = lerp(asfloat(world.Load3(at + 96u)), mixed, part);
            face = lerp(endFace(b & 65535u) * (float((b >> 16) & 255u) / 255.0), face, part);
            bright = lerp(asfloat(world.Load(at + 28u)), bright, part);
        }
        had += found;
        world.Store4(at + 64u, uint4(asuint(had), asuint(mean)));
        world.Store3(at + 80u, asuint(squares)); world.Store3(at + 96u, asuint(mixed));
        // The ellipsoid of all that: as a matrix that is a triangle (Cholesky). Few finds say little of how large it is.
        float size = CELL_M * SPOT_BOX * float(1u << min(where.w & 255u, 15u)), doubt = 0.5 / had;
        float3 middle = (float3(asint(where.xyz)) + 0.5 + mean) * size;
        float thin = sq(max(SPOT_THIN, SPOT_FINE * distance(middle, gCam.position)) / size), wide = SPOT_WIDE * SPOT_WIDE;
        float3 x = wide * (max(squares - mean * mean, 0.0) + doubt * doubt / 12.0) + thin, y = wide * (mixed - mean.xxy * mean.yzz);
        float3 d, l;
        d.x = sqrt(x.x); l.x = y.x / d.x; l.y = y.y / d.x;
        d.y = sqrt(max(x.y - l.x * l.x, 0.25 * thin)); l.z = (y.z - l.x * l.y) / d.y;
        d.z = sqrt(max(x.z - l.y * l.y - l.z * l.z, 0.25 * thin));
        float straight = length(face);
        bool good = all(isfinite(middle)) && all(isfinite(d)) && all(isfinite(l)) && isfinite(bright) && isfinite(straight);
        if (!good) { world.Store4(at, uint4(0u, 0u, 0u, head.w)); world.Store(at + 44u, 0u); return; }
        world.Store4(at + 16u, uint4(asuint(middle), asuint(bright)));
        world.Store4(at + 32u, uint4(asuint(1.0 / (d * size)), packEnd(straight > 1e-3 ? face / straight : float3(0.0, 0.0, 1.0)) | uint(min(straight, 1.0) * 255.0) << 16 | (0x80u | (head.w & 7u)) << 24));
        world.Store3(at + 48u, asuint(l * size));
        if (anew) world.Store4(at, head);
    }
    uint row, alone = world.Load(at + 124u) & SHOWN_ALONE;
    world.InterlockedAdd(OFF_SPOTS + (alone ? 4u : 0u), 1u, row);
    if (row < SPOTS) world.Store(OFF_SPOTS + 16u + (alone ? SPOTS - 1u - row : row) * 4u, spot | (head.w & 7u) << 12);
}
// And behind it, which spots count for each hint that somebody asks: those that gave the most there, and the best of some
// others, each frame others.
#define NEAR_LOOKS 64u
#define NEAR_LEAN 0.4
#define NEAR_LEAST 0.002 // a spot that gives nothing there is asked again now and then: doors open
#ifdef TILE_SPOTS
// The same twice: for the light on a place, and for what stands in its mirror. There it is how the last pixel mirrors that said so, a little wider: its neighbours
// face other ways. Each frame that is another one, and wet asphalt faces a little everywhere: so a spot counts for as much as the best of these pixels had of it
// lately, or each of them would put out what the ones before it had found. (In the same sums on a processor the lists had half of all glitter, and nine tenths now.)
#define SHOWN_KEEP 0.95
#define SHOWN_DROPS 0.002 // one that gives less than this part of the best is not kept: each pixel asks all of them
struct Near { uint own[NEAR_SPOTS]; float gives[NEAR_SPOTS]; uint have, least; float got, tries; };
float nearGives(bool mirror, Spot s, float worth_, float3 n, Lobe b)
{
    float3 v; float gives;
    if (!mirror) return spotWeight(s, worth_, n, NEAR_LEAN, v);
    lobeWeight(s, worth_, b, v, gives);
    return gives;
}
void leastOf(inout Near o, uint room) { o.least = 0u; if (o.have == room) [loop] for (uint j = 1u; j < room; j++) if (o.gives[j] < o.gives[o.least]) o.least = j; }
void nearPick(uint hint, bool mirror, float3 from, float3 n, Lobe b, float comes, inout Near o)
{
    uint first = mirror ? NEAR_SPOTS : 0u, room = mirror ? NEAR_SHOWN : NEAR_SPOTS, j;
    o = (Near)0;
    [loop] for (j = 0u; j < room; j++)
    {
        uint e = world.Load(nearRow(hint, first + j)), at = nearTold(hint, first + j);
        uint2 told = world.Load2(at);
        if (told.y) world.Store2(at, 0u);
        if (!nearHas(e)) continue;
        Spot s = spotFrom(e, from);
        if (!s.there) continue;
        float worth_ = nearWorth(e), ways = float(e >> 26), new_ = float(told.y);
        if (ways == 0.0) worth_ = comes * s.worth;
        if (told.y)
        {
            float mean = float(told.x) / 1024.0 / new_ * s.worth;
            if (ways < 32.0) { o.got += new_ * min(mean / max(s.worth, 1e-6), 2.0); o.tries += new_; }
            float old = clamp(ways, 4.0, 48.0);
            worth_ = (worth_ * old + mean * new_) / (old + new_);
            ways = min(ways + new_, 63.0);
        }
        worth_ = max(worth_, NEAR_LEAST * s.worth);
        // (One that was tried and gave nothing makes room for any other.)
        float its = nearGives(mirror, s, worth_, n, b);
        if (mirror) its = max(its, asfloat(world.Load(nearBest(hint, j))) * SHOWN_KEEP * sqrt(worth_));
        o.gives[o.have] = ways > 8.0 && worth_ < 4.0 * NEAR_LEAST * s.worth ? 0.0 : its;
        o.own[o.have] = nearPack(e, worth_, ways);
        o.have++;
    }
    leastOf(o, room);
    // (Behind those that glow come those that the picture alone shows, the last first: they are for mirrors only.)
    uint glow_ = min(world.Load(OFF_SPOTS), SPOTS), many = mirror ? min(glow_ + world.Load(OFF_SPOTS + 4u), SPOTS) : glow_, looks = min(many, NEAR_LOOKS);
    uint start = hash32(hint ^ hash32(gTick)), missed = world.Load(nearAt(hint) + (mirror ? 28u : 16u));
    // The hint of a box right beside, each frame another: what is found there is mostly there for this one too. (All spots of a street are gone through in half a
    // second, and a road that comes into view had no gleam for as long.)
    uint head = world.Load(OFF_HINT + hint * 16u + 8u), side = head >= HINT_NEW ? head & 7u : head >> 29, level_;
    float3 t, k_; frame(n, t, k_);
    float2 off = (float2(start & 65535u, start >> 16) / 32768.0 - 1.0) * (6.0 * cellSize(length(from), level_));
    uint beside = hintAt(from + gCam.position + t * off.x + k_ * off.y, sideWay(side), side, length(from), false);
    [loop] for (uint k = missed ? 0u : 1u; k <= room + looks; k++)
    {
        // (First the one that a way found by chance: nothing stands before that.)
        uint which = missed & 0x7fffu;
        float promise = 1.0, ways = 32.0;
        if (k > room)
        {
            uint row = (start % many + k) % many;
            which = world.Load(OFF_SPOTS + 16u + (row < glow_ ? row : SPOTS - 1u - (row - glow_)) * 4u);
            promise = comes; ways = 0.0;
        }
        Spot s;
        if (k > 0u && k <= room)
        {
            uint e = beside == NO_HINT || beside == hint ? 0u : world.Load(nearRow(beside, first + k - 1u));
            if (!nearHas(e)) { k = room; continue; }
            which = e & 0x7fffu; ways = min(float(e >> 26), 8.0);
            s = spotFrom(which, from);
            promise = ways > 0.0 ? min(nearWorth(e) / max(s.worth, 1e-20), 1.0) : comes;
        }
        else s = spotFrom(which, from);
        promise *= s.worth;
        float its = nearGives(mirror, s, promise, n, b);
        // (By a little more, or two that are alike would take turns.)
        if (!(its > 0.0) || (o.have == room && !(its > 1.2 * o.gives[o.least]))) continue;
        bool known = false;
        [loop] for (j = 0u; j < o.have; j++) if (((o.own[j] ^ which) & 0x7fffu) == 0u) { known = true; break; }
        if (known) continue;
        uint to = o.have < room ? o.have++ : o.least;
        o.own[to] = nearPack(which, promise, ways); o.gives[to] = its;
        leastOf(o, room);
    }
}
void comesOf(uint packed, out float comes, out float sure)
{
    comes = f16tof32(packed & 65535u); sure = f16tof32(packed >> 16);
    if (!(sure > 0.0) || !isfinite(comes)) { comes = 0.3; sure = 8.0; }
}
uint cameOf(Near o, float comes, float sure)
{
    if (o.tries > 0.0) { sure = min(sure, 256.0); comes = (comes * sure + o.got) / (sure + o.tries); sure += o.tries; }
    return f32tof16(clamp(comes, 0.001, 1.0)) | f32tof16(min(sure, 60000.0)) << 16;
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void signsNear(uint hint : SV_DispatchThreadID)
{
    header();
    if (hint >= HINTS) return;
    uint4 head = world.Load4(OFF_HINT + hint * 16u), place = world.Load4(nearAt(hint));
    if (head.x == 0u || gTick - head.y > 1u || all(place.xyz == 0u)) return;
    float3 n = sideWay(head.z >= HINT_NEW ? head.z & 7u : head.z >> 29), from = asfloat(place.xyz) - gCam.position;
    // How much of what new ones promise does come: in a room with a street of signs outside next to nothing.
    float comes, sure;
    comesOf(place.w, comes, sure);
    uint j;
    Near o;
    nearPick(hint, false, from, n, (Lobe)0, comes, o);
    [unroll] for (j = 0u; j < NEAR_SPOTS / 4u; j++) world.Store4(nearRow(hint, 4u * j), uint4(o.own[4u * j], o.own[4u * j + 1u], o.own[4u * j + 2u], o.own[4u * j + 3u]));
    world.Store2(nearAt(hint) + 12u, uint2(cameOf(o, comes, sure), 0u));
    uint2 mirror = world.Load2(nearAt(hint) + 20u);
    float rough = f16tof32(mirror.x >> 16);
    uint row[NEAR_SHOWN], most[NEAR_SHOWN];
    [unroll] for (j = 0u; j < NEAR_SHOWN; j++) row[j] = most[j] = 0u;
    if (rough > 0.0 && rough <= 1.0)
    {
        Lobe b = wideLobe(from, endFace(mirror.x & 65535u), rough);
        comesOf(mirror.y, comes, sure);
        nearPick(hint, true, from, n, b, comes, o);
        world.Store(nearAt(hint) + 24u, cameOf(o, comes, sure));
        float best = 0.0;
        uint kept = 0u;
        [loop] for (j = 0u; j < o.have; j++) best = max(best, o.gives[j]);
        [loop] for (j = 0u; j < o.have; j++) if (o.gives[j] > SHOWN_DROPS * best) { row[kept] = o.own[j]; most[kept++] = asuint(o.gives[j] / sqrt(max(nearWorth(o.own[j]), 1e-20))); }
    }
    [unroll] for (j = 0u; j < NEAR_SHOWN / 4u; j++) world.Store4(nearRow(hint, NEAR_SPOTS + 4u * j), uint4(row[4u * j], row[4u * j + 1u], row[4u * j + 2u], row[4u * j + 3u]));
    [unroll] for (j = 0u; j < NEAR_SHOWN / 4u; j++) world.Store4(nearBest(hint, 4u * j), uint4(most[4u * j], most[4u * j + 1u], most[4u * j + 2u], most[4u * j + 3u]));
    world.Store(nearAt(hint) + 28u, 0u);
}
#endif
