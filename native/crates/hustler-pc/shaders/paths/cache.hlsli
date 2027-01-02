// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// The light cache: how much light falls on the surfaces of the world, kept in
// cells of space that grow with their distance from the camera, by the way they
// face. A path that lands on a known cell ends there with all the light of the
// place, however often it bounced before. Each frame some of the cells in use
// get new light ("cells"): the sun, lamps, and what one ray around finds, which
// ends on a cell itself. The idea of NVIDIA's SHaRC; the code is our own.
#define CELL_M 0.125      // the smallest, up to CELL_NEAR metres away
#define CELL_NEAR 10.0
#define CELL_SURE 3.0    // from so many turns of light on a cell is believed
#define CELL_OLD 7.0    // and no more than so many are remembered
#define FACING_SOFT 0.25  // how much a way it faces is blurred where it is asked
#define NO_CELL 0xffffffffu
// By day a room has what light comes in, and out there is a thousand times as much. A cell in a window's frame, on a sill, by a crack over a door lies half in here and
// half out there, and one answer for both is a lamp in the dark: behind the curtain of a bath there was three to five times the light there is. So who asks from a
// place that has little of the day has cells of its own ("innerBy"): what these know is what the ways from in there meet. 1: that is so; 2: it is not; 0: nobody knows.
static uint gInner = 0u;
float cellSize(float away, out uint level)
{
    level = uint(clamp(ceil(log2(max(away, 1e-3) / CELL_NEAR)), 0.0, 15.0));
    return CELL_M * float(1u << level);
}
// One of 54: the axis it is nearest to, and whether it leans to the others.
// Walls and floors are never on the edge of two.
uint facing(float3 n)
{
    float3 a = abs(n);
    uint axis = a.x > a.y && a.x > a.z ? 0u : a.y > a.z ? 1u : 2u;
    float3 m = axis == 0u ? n.xyz : axis == 1u ? n.yzx : n.zxy;
    uint u = m.y > 0.4 ? 2u : m.y < -0.4 ? 0u : 1u, v = m.z > 0.4 ? 2u : m.z < -0.4 ? 0u : 1u;
    return (axis * 2u + (m.x < 0.0 ? 1u : 0u)) * 9u + u * 3u + v;
}
// The key of a cell and the first of the eight places it can be at.
uint2 cellKey(float3 p, float3 n, float size, uint level)
{
    int3 c = int3(floor((p + n * (0.13 * size)) / size));
    uint side = level | facing(n) << 4 | (gInner == 1u ? 1024u : 0u) | (gOtherSide ? 2048u : 0u);
    uint h = hash32(uint(c.x) ^ hash32(uint(c.y) ^ hash32(uint(c.z) ^ hash32(side + 0x51ed270bu))));
    uint check = hash32(h ^ (uint(c.x) * 0x9e3779b1u + uint(c.y) * 0x85ebca77u + uint(c.z) * 0xc2b2ae3du + side)) | 1u;
    return uint2(check, h & (CELLS - 8u));
}
// Which of the eight it is, whose keys "a" and "b" are.
uint cellIn(uint2 key, uint4 a, uint4 b)
{
    bool4 c = a == key.x, d = b == key.x;
    uint low = select(c.x, 0u, select(c.y, 1u, select(c.z, 2u, 3u))), high = select(d.x, 4u, select(d.y, 5u, select(d.z, 6u, 7u)));
    return select(any(c), key.y + low, select(any(d), key.y + high, NO_CELL));
}
uint cellFind(uint2 key)
{
    uint4 a = world.Load4(OFF_KEY + key.y * 4u), b = world.Load4(OFF_KEY + key.y * 4u + 16u);
    return cellIn(key, a, b);
}
// The cell of a place (absolute), if there is one. "cellMade": else a new one, in the
// place of one that nothing asked for lately if there is no room.
uint cellSeen(float3 p, float3 n, float size, uint level) { return cellFind(cellKey(p, n, size, level)); }
uint cellMade(float3 p, float3 n, float size, uint level)
{
    uint2 key = cellKey(p, n, size, level);
    uint check = key.x, first = key.y, i;
    uint keys[8];
    uint4 a = world.Load4(OFF_KEY + first * 4u), b = world.Load4(OFF_KEY + first * 4u + 16u);
    keys[0] = a.x; keys[1] = a.y; keys[2] = a.z; keys[3] = a.w; keys[4] = b.x; keys[5] = b.y; keys[6] = b.z; keys[7] = b.w;
    [unroll] for (i = 0; i < 8u; i++) if (keys[i] == check) return first + i;
    a = world.Load4(OFF_ASKED + first * 4u); b = world.Load4(OFF_ASKED + first * 4u + 16u);
    uint asked[8];
    asked[0] = a.x; asked[1] = a.y; asked[2] = a.z; asked[3] = a.w; asked[4] = b.x; asked[5] = b.y; asked[6] = b.z; asked[7] = b.w;
    uint best = 8u, age = 8u;
    [unroll] for (i = 0; i < 8u; i++)
    {
        uint its = keys[i] == 0u ? 0xffffffffu : gTick - asked[i];
        if (its > age) { age = its; best = i; }
    }
    if (best == 8u) return NO_CELL;
    uint was = keys[best], old;
    best += first;
    world.InterlockedCompareExchange(OFF_KEY + best * 4u, was, check, old);
    if (old == check) return best;
    if (old != was) return NO_CELL;
    // The cells grow and shrink as the camera goes: the one that was there until now
    // says how much light there is, and new rays soon count for more than it does.
    // Else each step left dark squares on the walls.
    uint4 lit = 0u, lit1 = 0u;
    uint from = cellFind(cellKey(p, n, size * 2.0, level + 1u));
    bool grew = from == NO_CELL && level > 0u;
    if (grew && !FIX(FIX_SEED)) from = cellFind(cellKey(p, n, size * 0.5, level - 1u));
    if (grew && FIX(FIX_SEED))
    {
        // It covers several of the smaller ones: the mean of that at the place it is asked for and of
        // those around it on the surface, not the one alone (Tequila v2.0.0 6fe7e00c / Cobalt 1.0.5).
        float3 t, k, sum = 0.0, sum1 = 0.0;
        float parts = 0.0;
        frame(n, t, k);
        [loop] for (uint j = 0u; j < 5u; j++)
        {
            float3 q = j == 0u ? p : p + (((j & 1u) ? t : -t) + ((j & 2u) ? k : -k)) * (0.25 * size);
            uint one = cellFind(cellKey(q, n, size * 0.5, level - 1u));
            if (one == NO_CELL) continue;
            uint4 a_ = world.Load4(OFF_LIT + one * 32u), b_ = world.Load4(OFF_LIT + one * 32u + 16u);
            if (!(f16tof32(a_.w) >= CELL_SURE) || !all(isfinite(asfloat(a_.xyz))) || !all(isfinite(asfloat(b_.xyz)))) continue;
            if (parts == 0.0) { lit.w = (a_.w & 0xffff0000u) | f32tof16(CELL_SURE); lit1.w = b_.w; }
            sum += asfloat(a_.xyz); sum1 += asfloat(b_.xyz); parts += 1.0;
        }
        if (parts > 0.0) { lit.xyz = asuint(sum / parts); lit1.xyz = asuint(sum1 / parts); }
    }
    else if (from != NO_CELL)
    {
        lit = world.Load4(OFF_LIT + from * 32u); lit1 = world.Load4(OFF_LIT + from * 32u + 16u);
        if (f16tof32(lit.w) >= CELL_SURE) lit.w = (lit.w & 0xffff0000u) | f32tof16(CELL_SURE); else { lit = 0u; lit1 = 0u; }
    }
    world.Store4(OFF_LIT + best * 32u, lit);
    world.Store4(OFF_LIT + best * 32u + 16u, lit1);
    return best;
}
// 32 bytes each: the light that comes there straight from the sun and lamps, for
// how many turns it counts (half) and when it last had one (16 bits); the light
// that comes from all else, and how both go lately (2 halves).
struct Lit { bool known; float3 all, rest; }; // "rest": what of it has bounced
Lit litOf(uint cell, uint4 v, uint3 rest)
{
    Lit l;
    l.known = and(cell != NO_CELL, f16tof32(v.w) >= CELL_SURE);
    l.rest = select(l.known, asfloat(rest), 0.0);
    l.all = select(l.known, asfloat(v.xyz) + asfloat(rest), 0.0);
    l.known = and(l.known, all(isfinite(l.all)));
    return l;
}
Lit cellLight(uint cell)
{
    uint at = OFF_LIT + min(cell, CELLS - 1u) * 32u;
    uint4 v = world.Load4(at);
    uint3 rest = world.Load3(at + 16u);
    return litOf(cell, v, rest);
}
// What four places have at once: the keys of all are asked for together, and then their light.
struct Lit4 { Lit of[4]; };
Lit4 cellsLight(float3 p0, float3 p1, float3 p2, float3 p3, float3 n, float size, uint level)
{
    uint2 key[4] = { cellKey(p0, n, size, level), cellKey(p1, n, size, level), cellKey(p2, n, size, level), cellKey(p3, n, size, level) };
    uint4 a[4], b[4];
    uint cell[4], i;
    uint3 rest[4];
    [unroll] for (i = 0u; i < 4u; i++) { a[i] = world.Load4(OFF_KEY + key[i].y * 4u); b[i] = world.Load4(OFF_KEY + key[i].y * 4u + 16u); }
    [unroll] for (i = 0u; i < 4u; i++) cell[i] = cellIn(key[i], a[i], b[i]);
    [unroll] for (i = 0u; i < 4u; i++) { uint at = OFF_LIT + min(cell[i], CELLS - 1u) * 32u; a[i] = world.Load4(at); rest[i] = world.Load3(at + 16u); }
    Lit4 o;
    [unroll] for (i = 0u; i < 4u; i++) o.of[i] = litOf(cell[i], a[i], rest[i]);
    return o;
}
// The light on a place (from the camera) as the cache has it. Who asks leaves the place behind, for the light the cell gets next: one place each time, and
// what a cell says is the mean of them. A cell on a ledge, a frame or a balcony lies half in the sun, so it matters whose places they are: the rays of other cells, of
// ways that have bounced and of the haze see far more of what lies in the sun than the picture's do. There are many cells that one of the picture's rays meets only every
// few frames, and as long as the others chose in between a street's shade had up to twice the light it has, and a bath without a window in sight had the sun.
// So a place of the picture's own rays stays until they have another, and the others choose only where none of them asked for "PLACE_KEPT". With the place stands whose it
// is and since when, in the last bits of its height (two millimetres at most): bit 0 and four bits of the clock.
static bool gCoarse = false; // the way has bounced before, or comes from a cell
#define PLACE_TURN 2u // the clock goes on every four frames
#define PLACE_KEPT 8u // of those
uint placeOwn(float z, bool picture) { return (asuint(z) & ~31u) | (picture ? 1u | ((gTick >> PLACE_TURN) & 15u) << 1 : 0u); }
bool placeOfPicture(uint z) { return (z & 1u) != 0u; }
uint placeAge(uint z) { return ((gTick >> PLACE_TURN) - (z >> 1)) & 15u; }
#ifdef HAZE
#define PICTURES false
#else
#define PICTURES (!gCoarse)
#endif
Lit lightOn(float3 p, float3 n, float size, uint level)
{
    float3 at = p + gCam.position, t, k;
    uint dice = hash32((gSeed + gDimension) ^ gTick * 0x9e3779b9u);
    // One of the cells around, by how near they are: no edge of a cell shows. (Nor, on what is round, where one way to face ends and the next begins: walls and
    // floors are never near that.)
    frame(n, t, k);
    float2 u = float2(rnd(), rnd()) - 0.5;
    // (Both are looked for at once, and what is known of both is asked for at once.)
    uint2 key = cellKey(at, n, size, level), key1 = cellKey(at + (t * u.x + k * u.y) * size, n + FACING_SOFT * float3(u.y, -u.x, u.x + u.y), size, level);
    uint4 a = world.Load4(OFF_KEY + key.y * 4u), b = world.Load4(OFF_KEY + key.y * 4u + 16u), a1 = world.Load4(OFF_KEY + key1.y * 4u), b1 = world.Load4(OFF_KEY + key1.y * 4u + 16u);
    uint own = cellIn(key, a, b), beside = cellIn(key1, a1, b1);
    bool made_ = own == NO_CELL;
    [branch] if (made_) own = cellMade(at, n, size, level);
    uint to = OFF_LIT + min(beside, CELLS - 1u) * 32u, mine = min(own, CELLS - 1u), old = world.Load(OFF_ASKED + mine * 4u), whose = world.Load(OFF_PLACE + mine * 16u + 8u);
    a = world.Load4(to);
    uint3 rest = world.Load3(to + 16u);
    Lit l = litOf(beside, a, rest);
    if (own != NO_CELL)
    {
        bool first = false;
        if (old != gTick) { world.InterlockedMax(OFF_ASKED + own * 4u, gTick, old); first = old != gTick; }
        // (In a new one what stands there is another's; of one that nobody asked for as long as the clock goes around nobody knows how old it is. Of the picture's rays
        // that ask in the same turn of the clock each has one chance in four.)
        bool theirs = placeOfPicture(whose) && !made_ && gTick - old < 16u << PLACE_TURN;
        uint age = placeAge(whose);
        if (made_ || (PICTURES ? !theirs || age > 0u || !(dice & 3u) : first && (!theirs || age >= PLACE_KEPT)))
            world.Store4(OFF_PLACE + own * 16u, uint4((asuint(at.x) & ~1u) | (gOtherSide ? 1u : 0u), (asuint(at.y) & ~1u) | (gInner & 1u), placeOwn(at.z, PICTURES), packNormal(n)));
    }
    [branch] if (!l.known) l = cellLight(own);
    return l;
}
