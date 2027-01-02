// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// The title's own base colours, read as its resolve programs read them: the
// material's texture list and constants, the palette row of the instance, the
// vertex colours and the paint layers.
#include "rules.hlsli"
static uint4 gLists; // material buffer, instance table: slot, shift
static uint4 gLooks; // instance looks, tint rows
static bool gKnown;
static uint gVb, gVs;
static uint3 gV;
static float3 gW3;
static float gArea, gFoot;
static bool gShaped;

static bool gVarnish = false; // it is painted: see "varnish"
static float2 gFinish;        // how much of a metal it is, and how rough
static float2 gCoat = 0.0;    // clearcoat second layer: weight, perceptual roughness (vehicles)
// How it shines, for whoever asks beside its colour ("gAsks"): that is known, and then stands in "gFinish"; what else than metal
// of it mirrors is 0.04 and 0.04 times "gSheen".
static bool gAsks = false, gFinished = false;
static float gSheen;
#define NO_SHEEN 0xffffffffu
// For the log: which numbers that is not known of.
void unshone(uint number)
{
    uint kind = ruleOf(number & 511u) & 7u, at = OFF_GLOSS + 16u + ((number >> 5) & 15u) * 4u, bit = 1u << (number & 31u), old_;
    if (kind != 0u && kind != 6u && !(world.Load(at) & bit)) world.InterlockedOr(at, bit, old_);
}

static uint gListed; // the tick "materials" noted all of these in
#ifdef FACTS
uint2 noted(uint at) { return facts.Load2(at); } // ("tellFacts" has looked at them)
#else
uint2 noted(uint at) { uint2 view = world.Load2(at); return stands(view.x, gListed) ? view : 0u; }
#endif
void materialHeader(uint4 lists, uint4 looks, uint listed) // (what stands at 944, 960 and 976)
{
    gListed = listed;
    bool4 good = stand4(uint4(lists.xz, looks.xz), listed);
    gLists = select(good.xxyy, lists, 0u); gLooks = select(good.zzww, looks, 0u);
    gKnown = gListed != 0u && all(gLists.xz != 0u) && all(gLooks.xz != 0u);
}
#ifdef FACTS
void materialFacts()
{
    gKnown = facts.Load(FACT_HEAD + 8u) != 0u; gListed = facts.Load(FACT_HEAD + 56u);
    gLists = facts.Load4(FACT_HEAD + 16u); gLooks = facts.Load4(FACT_HEAD + 32u);
}
#endif
uint rawWord(uint2 view, uint at) { ByteAddressBuffer b = ResourceDescriptorHeap[view.x]; return b.Load(at + view.y); }
uint4 rawWord4(uint2 view, uint at) { ByteAddressBuffer b = ResourceDescriptorHeap[view.x]; return b.Load4(at + view.y); }
uint matWord(uint at) { return rawWord(gLists.xy, at); }
float matReal(uint at) { return asfloat(matWord(at)); }
uint3 vertexAt(uint header)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
    uint f = b.Load(header + gVs);
    return ((f >> 3) & 60u) * gV + ((f >> 7) & 0x1fffffcu) + gVs;
}
float4 bytes4(uint v) { return float4(v & 255u, (v >> 8) & 255u, (v >> 16) & 255u, v >> 24); }
float4 vertexColour(uint header)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
    uint3 at = vertexAt(header);
    return (bytes4(b.Load(at.x)) * gW3.x + bytes4(b.Load(at.y)) * gW3.y + bytes4(b.Load(at.z)) * gW3.z) / 255.0;
}
uint3 paletteIndex(uint shift, uint form) // ("form": the word at 4 of what stands at its corners)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
    uint3 at = ((form >> 3) & 60u) * gV + ((form >> 7) & 0x1fffffcu) + gVs;
    return (uint3(b.Load(at.x), b.Load(at.y), b.Load(at.z)) >> shift) & 255u;
}
uint3 paletteIndex(uint shift) { ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)]; return paletteIndex(shift, b.Load(4u + gVs)); }
struct Uv { float2 at, e, f; };
Uv coordinates(uint header)
{
    float2 a, b, c;
    uint2 view = uint2(gVb, gVs);
    pairsBy(view, formOf(view, header), gV, a, b, c);
    Uv u; u.at = a * gW3.x + b * gW3.y + c * gW3.z; u.e = b - a; u.f = c - a;
    if (!all(isfinite(u.at))) { u.at = 0; u.e = 0; u.f = 0; }
    return u;
}
Uv either(bool first, Uv a, Uv b)
{
    Uv u; u.at = select(first, a.at, b.at); u.e = select(first, a.e, b.e); u.f = select(first, a.f, b.f);
    return u;
}
Uv moved(Uv u, float2 scale, float2 shift) { u.at = u.at * scale + shift; u.e *= scale; u.f *= scale; return u; }
// Which level of a picture shows what a ray sees that is so wide there. By how close the
// texels lie on this very triangle; where its size is not known by what the title takes for
// all its rays: 256 texels a metre, and never less than a picture of 16 across. (Taken as
// coarse as that at once, roads and pavements ran into one colour in mirrors.)
float levelOf(float density, float foot, float mips)
{
    if (density > 0.0) return clamp(log2(max(density * foot, 1.0)), 0.0, max(mips - 1.0, 0.0));
    return clamp(log2(max(256.0 * foot, 1.0)), 0.0, max(mips - 5.0, 0.0));
}
// Whether there is a view of that number at all. None (0, or all ones) is as good as any; another that cannot be says that what named it is no list.
bool named(uint slot)
{
    if (slot >= NOTHING && slot != 0x7ffffffu) { gAmiss = min(slot, 0xffffffu) | 0xff000000u; gAmissOf |= gReads; }
    return slot != 0u && slot < NOTHING;
}
uint kindHere(uint handle) { return kindOf(min(handle & 0x7ffffffu, NOTHING)); }
float4 tap(uint handle, uint kind, Uv u, float4 none) // ("kind": "kindHere" of it, for who asks for several at once)
{
    uint slot = handle & 0x7ffffffu;
    if (!named(slot) || !flatBy(slot, kind, IS_COLOUR)) return none;
    Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    float2 size; float mips;
    t.GetDimensions(0, size.x, size.y, mips);
    if (size.x < 1.0) return none;
    float2 e = u.e * size, f = u.f * size;
    float density = gShaped ? sqrt(abs(e.x * f.y - e.y * f.x) / max(gArea, 1e-6)) : 0.0;
    float4 v = t.SampleLevel(wrapLinear, u.at, levelOf(density, gFoot, mips));
    return all(isfinite(v)) ? v : none;
}
float4 tap(uint handle, Uv u, float4 none) { return tap(handle, kindHere(handle), u, none); }
float3 paletteTint(uint handle, uint kind, uint row, uint3 index)
{
    uint slot = handle & 0x7ffffffu;
    if (!named(slot) || !rowBy(slot, kind, IS_ROW)) return 1.0;
    Texture1D<float4> p = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    uint w; p.GetDimensions(w);
    uint k = w & 7u, rows = w >> (8u - k);
    if (rows == 0u) return 1.0;
    uint from = min(row, rows - 1u) * (256u >> k);
    float3 v = p.Load(int2(from + index.x, 0)).rgb * gW3.x + p.Load(int2(from + index.y, 0)).rgb * gW3.y
             + p.Load(int2(from + index.z, 0)).rgb * gW3.z;
    return all(isfinite(v)) ? v : 1.0;
}
float3 paletteTint(uint handle, uint row, uint3 index) { return paletteTint(handle, kindHere(handle), row, index); }
// How this instance looks: the title's number for that.
uint lookOf(uint instance) { return rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 20u); }
// A word of what a thing brings along for each of its kind that stands somewhere ("rows": where that list is, among the materials' own or in a view of its own).
bool ownWord(uint rows, uint at, out uint its)
{
    its = 0u;
    if (rows == 0xffffffffu) return false;
    [branch] if (rows >> 31)
    {
        uint2 view = bytesOf(rows, IS_LIST);
        if (view.x == 0u || view.x == NO_BYTES) return false;
        ByteAddressBuffer own = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
        its = own.Load(at + view.y);
    }
    else its = matWord(rows + at);
    return true;
}
// Materials of things that stand in series ("prop_batch" and its kin): the 64 bytes that each of them has
// of its own say which row, not their kind. All figures in the bay were yellow in the water.
static const uint SERIES[12] = { 0x08000000u, 0x00010200u, 0x00000000u, 0x20040102u, 0x00000800u, 0x00000040u, 0x00800040u, 0x00200000u, 0x90040002u, 0x02000060u, 0x00000080u, 0x00000002u };
bool inSeries(uint number) { return number < 384u && ((SERIES[min(number >> 5, 11u)] >> (number & 31u)) & 1u) != 0u; }
uint seriesRow(uint instance, uint else_)
{
    // (With no such list the title has it from the scene.)
    uint its, rows = rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 56u);
    if (!ownWord(rows, (instance & 1023u) << 6 | 52u, its)) return else_;
    its >>= 24;
    return its & 128u ? 0u : its;
}
// Which row of its palettes this instance wears; the material's own if none.
uint tintRow(uint number, uint instance, uint constants)
{
    float row = asfloat(rawWord(gLooks.zw, (rawWord(gLooks.xy, lookOf(instance) * 48u) & 65535u) << 3)), own = matReal(constants);
    uint its = uint(clamp(select(row >= 0.0, row, own), 0.0, 65535.0));
    [branch] if (inSeries(number)) its = seriesRow(instance, its);
    return its;
}
// A picture as its surface wears it now: turned, shifted or scaled by a matrix of
// this very thing (scrolling signs, or the one ad of a sheet that a screen shows).
Uv carried(Uv u, uint instance, uint at, float2 part)
{
    uint2 table = facts.Load2(OFF_MOVES);
    float which = matReal(at);
    uint look = rawWord(gLooks.xy, lookOf(instance) * 48u + 4u);
    if (!stands(table.x, gListed) || table.x == 0u || !(which >= 0.0)) return u;
    uint row = (look >> 16) * 96u + min(uint(which), 3u) * 12u + table.y;
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(table.x)];
    float3 x = asfloat(b.Load3(row)), y = asfloat(b.Load3(row + 48u));
    if (!all(isfinite(x)) || !all(isfinite(y)) || !(any(x.xy != 0.0) || any(y.xy != 0.0))) return u;
    Uv v;
    v.at = float2(dot(x.xy, u.at), dot(y.xy, u.at)) + float2(x.z, y.z) * part;
    v.e = float2(dot(x.xy, u.e), dot(y.xy, u.e));
    v.f = float2(dot(x.xy, u.f), dot(y.xy, u.f));
    return v;
}
// Things that stand in series: each may show a cell of its own of the picture.
//  constants: how far each is from the next; then from where (2), how large (2), whole ones
Uv celled(Uv u, uint number, uint instance, uint constants)
{
    uint apart = constants + (number == 34u ? 72u : (number == 322u ? 76u : (number == 167u ? 68u : 24u)));
    uint from = constants + (number == 167u ? 72u : ((number == 34u || number == 322u) ? 80u : 32u));
    float4 cell = asfloat(rawWord4(gLists.xy, from));
    float2 start = cell.xy, size = cell.zw, n = round(size);
    float far = matReal(apart);
    size = select(matWord(from + 16u) != 0u, select(n == 0.0, 0.0, n / select(size == 0.0, 1.0, size)), size);
    uint4 table = facts.Load4(OFF_MOVES + 8u); // "series"
    if (table.x != 0u && stands(table.x, table.w))
    {
        ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(table.x)];
        uint3 own = b.Load3((instance & 1023u) * 128u + 108u + table.y);
        float2 step_ = float2(f16tof32(own.x & 65535u), f16tof32(own.x >> 16)) * far;
        if (own.z >> 31 && all(abs(step_) < 64.0)) start += step_;
    }
    if (!all(isfinite(start)) || !all(isfinite(size))) return u;
    return moved(u, size, -start * size);
}
// What the material of that number does to its coordinates, either set of them.
Uv placed(Uv u, uint number, uint instance, uint constants)
{
    uint how = (MOVES[number >> 2] >> ((number & 3u) * 8u)) & 255u;
    if (how == 0u) return u;
    if (how & 64u) u = celled(u, number, instance, constants);
    if ((how & 63u) == 0u) return u;
    return carried(u, instance, constants + ((how & 63u) - 1u) * 4u, (how & 128u) ? float2(matReal(constants + 4u), matReal(constants + 8u)) : 1.0);
}
float smooth3(float x) { return x * x * (3.0 - 2.0 * x); }
float3 linearOf(float3 c) { return select(c > 0.04045, pow(max((c + 0.055) / 1.055, 0.0), 2.4), c / 12.92); }

// How one picture says that a material shines: how much of a metal it is, how rough (below 0: there is no picture), and "gSheen". (The
// title roughens what is seen at a slant a little more, and has scratches and dirt over some: left out, as the colour leaves them out.)
float3 sheenOf(uint picture, Uv u, uint constant)
{
    uint amiss = gAmiss, amissOf = gAmissOf; // (without it a thing is no other colour)
    float4 m = tap(picture, u, float4(0.0, -1.0, 0.0, 0.0));
    gAmiss = amiss; gAmissOf = amissOf;
    return float3(m.xy, constant < NO_SHEEN ? matReal(constant) : 0.0);
}
void finished(float3 sheen)
{
    float more = asfloat(facts.Load(OFF_GLOSS));
    gFinish = float2(saturate(sheen.x), saturate(sheen.y + (abs(more) <= 1.0 ? more : 0.0)));
    gSheen = clamp(sheen.z, -1.0, 24.0);
    gFinished = sheen.y >= 0.0 && all(isfinite(sheen));
}

// A base and one to three layers over it, each where its mask and the vertices'
// red leave it: which settings are where, says LAYERS.
float3 layered(uint list, uint constants, Uv uv0, uint row, uint which)
{
    #define PLACE(word, byte) ((((word) >> ((byte) * 8u)) & 255u) * 4u)
    #define SET(word, byte) matReal(constants + PLACE(word, byte))
    uint at = which * LAYER_ROW, h = LAYERS[at], whole = LAYERS[at + 1u], many = min(h & 255u, 3u);
    Uv uv1 = coordinates(16u);
    uint palette = matWord(list + 4u);
    float3 ta = paletteTint(palette, row, paletteIndex(16u)), tb = paletteTint(palette, row + 1u, paletteIndex(24u));
    float3 colour = tap(matWord(list), either(SET(h, 1u) == 1.0, uv0, uv1), float4(1, 1, 1, 1)).rgb;
    colour *= lerp(1.0, SET(h, 3u) > 1.05 ? tb : ta, saturate(SET(h, 2u)));
    // How each shines goes the way of its colour.
    uint2 shine = gAsks ? uint2(LAYERS_SHINE[which * 2u], LAYERS_SHINE[which * 2u + 1u]) : 0xffffffffu;
    bool told = shine.x != 0xffffffffu;
    float3 sheen = 0.0;
    if (told) { sheen = sheenOf(matWord(list + PLACE(shine.x, 0u)), either(SET(h, 1u) == 1.0, uv0, uv1), constants + PLACE(shine.y, 0u)); told = sheen.y >= 0.0; }
    float red = vertexColour(48u).r, most = SET(whole, 0u), from = SET(whole, 1u), part = red;
    if (many > 1u) red = saturate(min(most, 3.0) * red + from);
    [loop] for (uint i = 0u; i < many; i++)
    {
        // Of several, each has its stretch of the red.
        if (many == 2u) part = saturate(i ? 2.0408163 * (red - 0.51) : 2.0 * red);
        else if (many == 3u) part = saturate(i == 0u ? 3.0 * red : (i == 1u ? 3.0 * (red - 0.34) : 3.0612247 * (red - 0.6733333)));
        if (many > 1u && !(part > 0.0)) break;
        uint x = LAYERS[at + 2u + i * 3u], y = LAYERS[at + 3u + i * 3u], z = LAYERS[at + 4u + i * 3u], w = constants + PLACE(z, 0u);
        uint amissM = gAmiss, amissOfM = gAmissOf;
        float4 mask = tap(matWord(list + PLACE(x, 1u)), either(SET(y, 2u) == 1.0, uv0, uv1), 0.0);
        gAmiss = amissM; gAmissOf = amissOfM;
        float amount = dot(mask, float4(matReal(w), matReal(w + 4u), matReal(w + 8u), matReal(w + 12u)));
        if (SET(y, 3u) != 0.0) amount = 1.0 - amount;
        amount = saturate(amount * part + part);
        float hard = SET(z, 1u), q = 1.0 / max(0.001, hard * hard);
        amount = saturate(amount / max(0.01, (1.0 - q) * amount + q));
        if (many == 1u) amount = saturate(amount * most + from);
        if (!(amount > 0.004)) continue;
        Uv over = either(SET(x, 2u) == 1.0, uv0, uv1);
        float su = SET(x, 3u), sv = SET(z, 3u);
        over.at = float2(over.at.x * su, 1.0 - sv * (1.0 - over.at.y)); over.e *= float2(su, sv); over.f *= float2(su, sv);
        float4 b = tap(matWord(list + PLACE(x, 0u)), over, float4(1, 1, 1, 0));
        if (SET(z, 2u) == 0.0) amount *= b.a;
        colour = lerp(colour, b.rgb * lerp(1.0, SET(y, 1u) > 1.05 ? tb : ta, saturate(SET(y, 0u))), saturate(amount));
        if (!told) continue;
        float3 its = sheenOf(matWord(list + PLACE(shine.x, i + 1u)), over, constants + PLACE(shine.y, i + 1u));
        told = its.y >= 0.0;
        sheen = lerp(sheen, its, saturate(amount));
    }
    if (told) finished(sheen);
    return colour;
}
// One of the four paints of a wall, as often as it covers the place.
float3 walls(uint list, uint c, Uv uv0, float u, uint moved16)
{
    uint late = c + moved16 * 16u - 128u; // where those after 288 are, less that
    Uv uv1 = coordinates(16u), uv2 = coordinates(56u);
    float ma = matReal(c + 112u), pa = matReal(c + 120u);
    float3 m = tap(matWord(list + 8u), either(ma == 1.0, uv0, either(ma == 2.0, uv1, uv2)), float4(1, 0, 0, 0)).rgb;
    float4 paint = vertexColour(48u);
    float4 w = lerp(float4(m, saturate(1.0 - m.x - m.y - m.z)), float4(paint.rgb, saturate(1.0 - paint.r - paint.g - paint.b)), paint.a);
    w = max(w, 0.0);
    float sum = w.x + w.y + w.z + w.w;
    uint i = 0u;
    if (sum > 1e-4)
    {
        u *= sum;
        i = u < w.x ? 0u : (u < w.x + w.y ? 1u : (u < w.x + w.y + w.z ? 2u : 3u));
    }
    static const uint at[4] = { 56u, 48u, 36u, 52u };
    bool first = matReal(c + 32u + 4u * i) == 1.0;
    float4 place = float4(matReal(c + (first ? 0u : 16u)), matReal(c + (first ? 4u : 20u)), matReal(c + (first ? 8u : 24u)), matReal(c + (first ? 12u : 28u)));
    Uv uv = either(first, uv0, uv1);
    float4 t = tap(matWord(list + at[i]), moved(uv, place.xy, place.zw), float4(0.5, 0.5, 0.5, 1));
    if (gAsks)
    {
        // (None is of metal: there the picture has how high it is.)
        static const uint rough[4] = { 16u, 0u, 20u, 4u };
        float3 sheen = sheenOf(matWord(list + rough[i]), moved(uv, place.xy, place.zw), c + 80u + 4u * i);
        finished(float3(0.0, sheen.yz));
    }
    float3 before = t.rgb;
    float4 tint = vertexColour(4u);
    if (matReal(late + 384u) != 0.0)
    {
        float3 over = linearOf(tint.rgb) * matReal(late + 352u + 4u * i);
        before = lerp(before, matReal(late + 336u + 4u * i) == 1.0 ? saturate(over * t.rgb) : over * lum(t.rgb), saturate(matReal(late + 368u + 4u * i)));
    }
    float3 hue = tap(matWord(list + 64u), either(pa == 1.0, uv0, either(pa == 2.0, uv1, uv2)), float4(1, 1, 1, 1)).rgb * matReal(late + 304u + 4u * i);
    float strong = saturate(matReal(late + 320u + 4u * i));
    float3 after = lerp(before, matReal(late + 288u + 4u * i) == 1.0 ? saturate(hue * before) : hue * lum(before), strong);
    return lerp(after, before, saturate(tint.a));
}
// Vehicles: each part (the vertex's alpha) wears one of the paints of its
// instance: a colour, three that turn into each other, or a row of the
// material's table of paints that change. Where between its ends a paint is, the
// second colour of the part's own picture says; and the picture itself may lie
// over the paint. The title's own rule ("standard_vehicle_2lyr").
// Parked and far cars wear a simpler material (10), their rims another (186).
// How much of the picture lies over the paint each program keeps in a place of
// its own: read from another's, the picture showed raw (yellow bodies, red rims,
// pink lamps), for it holds places in the paint, not colours.
void unruled(uint number)
{
    // For the log: which numbers no rule is known for.
    uint old_;
    if (!((world.Load(OFF_UNKNOWN + (number >> 5) * 4u) >> (number & 31u)) & 1u)) world.InterlockedOr(OFF_UNKNOWN + (number >> 5) * 4u, 1u << (number & 31u), old_);
}
static float3 gShines;        // what its paint and its marks give off by themselves
uint pictureOf(uint record, uint list, uint place) { return list != 0u ? matWord(list + place * 4u) : recordWord(record, 52); }
// Whose paint does: as the title's resolve programs of these two have it (of the other vehicles' none was read).
bool shinyPaint(uint number) { return number == 58u || number == 156u; }
// Stripes, signs and names over the paint, each in a frame of its own. The
// title's: a picture that is the colour, or says where three colours go.
void marked(uint2 rows, uint which, inout float3 colour)
{
    uint at = which * 64u + rows.y;
    ByteAddressBuffer b = ResourceDescriptorHeap[rows.x];
    uint4 w = b.Load4(at);
    uint form = w.x & 255u, picture = b.Load(at + 36u);
    if (picture == 0u) return;
    Uv u = coordinates(form < 3u ? (form == 1u ? 12u : 16u) : (form > 3u ? 60u : 56u)), v;
    float2 x = float2(f16tof32(w.z), f16tof32(w.z >> 16)), y = float2(f16tof32(w.w), f16tof32(w.w >> 16));
    v.at = float2(dot(u.at, x), dot(u.at, y)) + float2(f16tof32(w.y), f16tof32(w.y >> 16));
    v.e = float2(dot(u.e, x), dot(u.e, y)); v.f = float2(dot(u.f, x), dot(u.f, y));
    if (any(v.at <= 0.0) || any(v.at >= 1.0)) return;
    float4 c = tap(picture, v, 0.0);
    float much = c.a;
    float3 its = c.rgb * c.a, shines = its * float(b.Load(at + 32u) & 255u) / 255.0;
    if (asfloat(b.Load(at + 48u)) != 0.0)
    {
        uint3 of = b.Load3(at + 20u);
        float4 one = bytes4(of.x) / 255.0, two = bytes4(of.y) / 255.0, three = bytes4(of.z) / 255.0;
        float3 k = c.rgb * float3(one.a, two.a, three.a);
        much = saturate((k.x + k.y + k.z) * c.a);
        its = saturate((one.rgb * k.x + two.rgb * k.y + three.rgb * k.z) * c.a);
        k *= bytes4(b.Load(at + 32u)).xyz / 255.0;
        shines = (one.rgb * k.x + two.rgb * k.y + three.rgb * k.z) * c.a;
    }
    gShines = gShines * (1.0 - much) + max(shines, 0.0);
    colour = colour * (1.0 - much) + its * much;
}
bool carPart(uint number)
{
    return number == 1u || number == 10u || number == 16u || number == 40u || number == 58u || number == 145u || number == 147u || number == 156u
        || number == 186u || number == 191u || number == 204u || number == 264u || number == 300u;
}
// Those that glow (the numbers of GLOWS below), a bit each. Others that were bright in pictures give off nothing by their own resolve programs: lamps
// shine on them, or through them (31, 77, 98, 118, 120, 132, 150, 169, 216, 236, 278, 325). Windows with a room behind them (64, 178, 220, 288): "lookIn", rooms.hlsli.
// Not read: 265, 80, 84, 138, 172, 315, 320.
static const uint GLOWING[16] = { 0x0u, 0x2004u, 0x1u, 0x24100000u, 0x40000000u, 0x440080u, 0x10000000u, 0x4000u, 0x10002000u, 0x1000001u, 0x4u, 0x40u, 0x0u, 0x0u, 0x0u, 0x0u };
bool glowing(uint number) { return number < 512u && ((GLOWING[number >> 5] >> (number & 31u)) & 1u); }
bool roomy(uint number) { return number == 64u || number == 178u || number == 220u || number == 288u; }
// Materials whose colour takes long to find: vehicles, people, layers of paint,
// walls, and what glows. "shade" (-DLIGHT_ONES) leaves them to "shadeHeavy", for in
// one program for all every ray pays for what the longest needs to remember.
bool heavy(uint head)
{
    uint number = head >> 22;
    if (!gKnown || number >= 512u) return false;
    uint kind = ruleOf(number) & 7u;
    return carPart(number) || glowing(number) || kind == 2u || kind == 3u || kind == 6u || (kind == 0u && (head & 7u) == 2u);
}
// One colour that goes over into a second and a third.
float3 threeCoats(uint2 coats, uint coat, float along)
{
    return (bytes4(rawWord(coats, coat + 4u)).rgb * saturate(1.0 - 2.0 * along)
          + bytes4(rawWord(coats, coat + 80u)).rgb * saturate(1.0 - 2.0 * abs(along - 0.5))
          + bytes4(rawWord(coats, coat + 156u)).rgb * saturate(2.0 * along - 1.0)) / 255.0;
}
// Dust, mud, wear, rust, and 3-coat clearcoat roughness on vehicles.
float eased(float x) { x = saturate(x); return x * x * (3.0 - 2.0 * x); }
float rise(float x, float from, float to) { x -= from; return x == 0.0 ? 0.0 : eased(x / (to - from)); }
float grown(float x, float2 from, float power) { float k = rise(x, from.x, from.y); return power == 0.0 ? 1.0 : (k > 0.0 ? pow(k, power) : 0.0); }
float pickOf(float3 v, uint which) { return which == 2u ? v.z : (which == 1u ? v.y : v.x); }
// Dust, grime along the edges, spray from the wheels and mud: what is said of this
// vehicle, times a picture of where each gathers, times how low on the body it is.
void soiled(uint list, uint look, uint flags, bool spared, float bare, inout float3 colour, inout float2 finish, inout float2 coat, inout float fold)
{
    uint2 states = noted(OFF_STATES);
    if (list == 0u || states.x == 0u || (flags & 4u)) return;
    uint stateIdx = rawWord(gLooks.xy, look * 48u + 36u) >> 16;
    if (stateIdx == 0xffffu) return;
    ByteAddressBuffer b = ResourceDescriptorHeap[states.x];
    uint bytes;
    b.GetDimensions(bytes);
    uint s = states.y + stateIdx * 1580u;
    if (s < states.y || bytes < 960u || s > bytes - 960u) return;
    float much = asfloat(b.Load(s + 536u));
    if (!(much > 0.0) || !isfinite(much)) return;
    float size = asfloat(b.Load(s + 956u));
    if (!isfinite(size)) return;
    uint amiss = gAmiss, amissOf = gAmissOf;
    float3 mask = tap(matWord(list + 72u), moved(coordinates(16u), size * asfloat(b.Load(s + 484u)), 0.0), 0.0).xyz, on = vertexColour(48u).rgb;
    float4 low = asfloat(b.Load4(s + 512u)), one = asfloat(b.Load4(s + 828u)), two = asfloat(b.Load4(s + 844u)), all4 = asfloat(b.Load4(s + 392u)), lots = asfloat(b.Load4(s + 412u));
    float2 edges = asfloat(b.Load2(s + 440u)), span = asfloat(b.Load2(s + 700u));
    float from = asfloat(b.Load(s + 552u));
    float mud = grown(on.r, asfloat(b.Load2(s + 496u)), two.w) * mask.z * two.z * all4.w;
    float grime = max(grown(on.r, asfloat(b.Load2(s + 528u)), one.y) * mask.x * one.x * all4.x, spared ? 0.0 : mask.x * asfloat(b.Load(s + 352u)));
    grime = max(grime, max(grown(on.r, low.zw, one.w) * mask.y * one.z * all4.y, grown(on.r, low.xy, two.y) * mask.z * two.x * all4.z));
    grime = max(grime, edges.y * saturate((bare * on.b - from) / max(1.0 - from, 1e-4)));
    [branch] if (lots.x != 0.0 || edges.x != 0.0)
    {
        float3 p = tap(matWord(list + 20u), coordinates(60u), 0.5).xyz;
        uint2 which = b.Load2(s + 736u);
        grime += lots.x * (pickOf(p, which.x) - 0.5) * saturate(on.b * 2.0 - 1.0) + edges.x * (pickOf(p, which.y) - 0.5) * saturate(1.0 - 2.0 * on.b);
    }
    [branch] if (!(flags & 0x10000u) && any(lots.yzw != 0.0))
    {
        float3 p = tap(matWord(list + 36u), moved(coordinates(56u), size * asfloat(b.Load(s + 488u)), 0.0), 0.5).xyz - 0.5;
        grime += lots.y * saturate(1.0 - 2.0 * on.g) * p.x + lots.z * saturate(4.0 * on.g - 3.0) * p.y + lots.w * saturate(2.0 * on.g - 1.0) * p.z;
    }
    gAmiss = amiss; gAmissOf = amissOf;
    float all_ = much * max(lerp(span.x, span.y, max(saturate(grime), mud)), mud);
    mud *= much;
    if (!(all_ > 0.0) || !isfinite(all_)) return;
    float4 wet = asfloat(b.Load4(s + 748u)), at = asfloat(b.Load4(s + 660u)), its = asfloat(b.Load4(s + 324u));
    float2 hides = asfloat(b.Load2(s + 692u)), fills = asfloat(b.Load2(s + 556u));
    float damp = rise(on.r, wet.y - wet.z, wet.y) * max(asfloat(b.Load(s + 620u)) * mud, wet.x), dull = rise(all_, asfloat(b.Load(s + 872u)), 1.0);
    float3 nextColour = lerp(colour, asfloat(b.Load3(s + 240u)) * max(1.0 - wet.w * damp, 0.0), rise(all_, hides.x, hides.y));
    float2 nextFinish = float2(
        lerp(finish.x, its.z, rise(all_, at.x, at.y)),
        lerp(finish.y, lerp(its.x, asfloat(b.Load(s + 764u)), damp), rise(all_, at.z, at.w)));
    float2 nextCoat = saturate(coat + dull * float2(-asfloat(b.Load(s + 40u)), asfloat(b.Load(s + 200u))));
    float nextFold = lerp(fold, 1.0, mud == fills.x ? 0.0 : saturate((mud - fills.x) / (fills.y - fills.x)));
    if (all(isfinite(nextColour))) colour = max(nextColour, 0.0);
    if (all(isfinite(nextFinish))) finish = saturate(nextFinish);
    if (all(isfinite(nextCoat))) coat = nextCoat;
    if (isfinite(nextFold)) fold = saturate(nextFold);
}
// A paint's picture: along it, the row and which of the pile.
float3 coatOf(uint table, uint row, float along)
{
    table &= 0x7ffffffu;
    if (!named(table) || !isFlat(table, IS_ROW) || (row & 0xffffu) == 0xffffu) return 0.0;
    Texture2DArray<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(table)];
    float3 v = t.SampleLevel(wrapLinear, float3(clamp(along, 0.004, 0.996), (float(row & 255u) + 0.5) / 256.0, float((row >> 8) & 255u)), 0.0).rgb;
    return all(isfinite(v)) ? v : 0.0;
}
// Wear. Where the vertex colours and a picture say so the paint is gone: to the bare
// metal, the third coat of each paint, rusty or not; around it to the undercoat, the second.
float3 rubbed(uint2 said, uint at, float3 seen, float3 on)
{
    float3 v = saturate(on * (bytes4(rawWord(said, at)).rgb * seen + bytes4(rawWord(said, at + 4u)).rgb) / 255.0), hard = bytes4(rawWord(said, at + 8u)).rgb;
    return select(v > 0.0, pow(max(v, 1e-6), 100.0 / max(0.0015379 * hard * hard, 0.001)), 0.0);
}
float past(float v, uint word, uint from) { return (v * 255.0 - float((word >> from) & 255u)) / max(float((word >> (from + 8u)) & 255u), 0.001); }
bool worn(uint2 said, uint row, uint look, uint flags, uint list, bool far, float spots, out float bare, out float under, out float2 along)
{
    bare = 0.0; under = 0.0; along = 0.0;
    uint2 states = noted(OFF_STATES);
    uint how = said.x ? rawWord(said, row + 48u) : 0u;
    if (list == 0u || states.x == 0u || !(how & 1u) || (flags & 768u) == 768u) return false;
    uint stateIdx = rawWord(gLooks.xy, look * 48u + 36u) >> 16;
    if (stateIdx == 0xffffu) return false;
    ByteAddressBuffer b = ResourceDescriptorHeap[states.x];
    uint bytes;
    b.GetDimensions(bytes);
    uint s = states.y + stateIdx * 1580u;
    if (s < states.y || bytes < 960u || s > bytes - 960u) return false;
    float2 most = asfloat(b.Load2(s + 544u));
    if (!(max(most.x, most.y) > 0.0) || !all(isfinite(most))) return false;
    uint which = b.Load(s + 944u), a = rawWord(said, row + 36u), c = rawWord(said, row + 20u);
    float3 on = vertexColour(which == 1u ? 48u : (which == 2u ? 52u : 4u)).rgb;
    float size = asfloat(b.Load(s + 956u));
    if (!isfinite(size)) return false;
    Uv u = coordinates(16u);
    uint amiss = gAmiss, amissOf = gAmissOf;
    float3 seen = tap(matWord(list + (far ? 32u : 40u)), moved(u, size * f16tof32(a), float2((a >> 16) & 255u, a >> 24) / 255.0), 0.0).rgb;
    if (!(flags & 512u))
    {
        float3 m = rubbed(said, row + 24u, seen, on);
        float4 v = float4(m, f16tof32(rawWord(said, row + 52u)) * spots);
        uint2 p = uint2(rawWord(said, row + 64u), rawWord(said, row + 68u)), q = uint2(rawWord(said, row + 80u), rawWord(said, row + 84u));
        float4 soft = 255.0 / max(bytes4(rawWord(said, row + 88u)), 0.001);
        bare = saturate(most.x * saturate(saturate(past(v.x, p.x, 0u)) + saturate(past(v.y, p.y, 0u)) + saturate(past(v.z, p.y, 16u)) + saturate(past(v.w, p.x, 16u))));
        along.x = max(saturate(saturate(past(v.x, q.x, 0u) * soft.x) + saturate(past(v.y, q.y, 0u) * soft.y) + saturate(past(v.z, q.y, 16u) * soft.z)), saturate(past(v.w, q.x, 16u) * soft.w));
    }
    if (!(flags & 256u) && bare < 1.0)
    {
        if (!(how & 2u)) seen = tap(matWord(list + (far ? 64u : 76u)), moved(u, size * f16tof32(c), float2((c >> 16) & 255u, c >> 24) / 255.0), 0.0).rgb;
        uint p = rawWord(said, row + 72u);
        float3 m = rubbed(said, row + 8u, seen, float3(saturate(on.x - (on.y + on.z) * float((p >> 16) & 255u) / 255.0), on.yz));
        float all_ = saturate(m.x + m.y + m.z);
        under = min(saturate(past(all_, p, 0u)) * max(most.y, 0.0), 1.0) * (1.0 - bare);
        along.y = saturate(past(all_, rawWord(said, row + 76u), 0u));
    }
    gAmiss = amiss; gAmissOf = amissOf;
    if (!all(isfinite(float4(bare, under, along)))) { bare = 0.0; under = 0.0; along = 0.0; return false; }
    return bare + under > 0.0;
}
bool painted(uint number, uint family, uint record, uint instance, out float3 colour)
{
    colour = 0.05; gShines = 0.0;
    if (number == 16u || number == 147u) return true;                  // tyres
    bool rim = number == 156u || number == 40u || number == 186u, far = number == 10u;
    bool ours = rim || far || number == 1u || number == 58u || number == 300u || number == 264u || number == 145u || number == 191u || number == 204u;
    // One whose number was never seen, but the title calls it a vehicle.
    if (!ours && !(family == 2u && ((ruleOf(number)) & 7u) == 0u)) return false;
    colour = rim ? 0.30 : 0.28;
    if (!ours) unruled(number);
    // 255: none, or not known.
    uint over = (number == 156u || number == 40u) ? 196u : (number == 204u ? 224u : ((!ours || number == 191u) ? 255u : 208u));
    uint2 coats = noted(OFF_WORN + 32u), said = noted(OFF_PATH + 568u);
    uint row_ = ((instance >> 10) & 8191u) * 68u;
    uint paints = rawWord(gLists.zw, row_ + 48u) & 0x7ffffffu;
    // As the title does: a vehicle without paints of its own wears the plain ones.
    if (paints == 0u) paints = facts.Load(OFF_WORN + 24u) & 0x7ffffffu;
    uint2 its = bytesOf(paints, IS_LIST);
    if (coats.x == 0u || paints == 0u || its.x == NO_BYTES) return true;
    ByteAddressBuffer vb = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
    ByteAddressBuffer p = ResourceDescriptorHeap[NonUniformResourceIndex(paints)];
    uint shift = its.y, part = vb.Load(vertexAt(4u).x) >> 24;
    uint paint = p.Load(part * 4u + shift), first = p.Load(1024u + shift);
    // An empty list is no paint: the first of all coats made every car alike.
    if (first == 0u) return true;
    if (paint >= 256u) paint = 0u;
    // (One that the camera does not show may have no list for now, nor numbers: of its pictures only the one that its record names is known then.)
    uint list = recordWord(record, 64), constants = recordWord(record, 96);
    bool listed_ = list != 0u;
    Uv lies = coordinates(16u);
    if (listed_ && matReal(constants + 20u) == 1.0) lies = coordinates(12u);
    gReads = 1u;
    float4 own = tap(pictureOf(record, list, 0u), lies, 0.5);
    float along = saturate(own.y);
    uint coat = (first + paint) * 228u, rgb = rawWord(coats, coat + 16u) & 0xffffffu;
    uint which_ = said.x != 0u ? rawWord(said, (first + paint) * 100u + 48u) : 0u;
    if (rgb != 0u)
    {
        colour = bytes4(rgb).rgb / 255.0;
        if (which_ & 0x10000000u)
            colour = threeCoats(coats, coat, along);
    }
    else
    {
        uint row = rawWord(coats, coat + 20u), table = listed_ ? matWord(list + (far ? 28u : 32u)) & 0x7ffffffu : 0u;
        gReads = 2u;
        if (table == 0u || table >= NOTHING || !isFlat(table, IS_ROW) || (row & 0xffffu) == 0xffffu) return true; // (all ones: none)
        // A pile of pictures: the row's second byte says which. Read as how
        // blurred the first one is, whole cars came out magenta.
        colour = coatOf(table, row, along);
    }
    // Paint may shine by itself, evenly or as its picture has it: which of its colours do is said beside it, how much in the coat.
    uint much = rawWord(coats, coat + 72u) >> 24;
    if (SIGNS && much != 0u && shinyPaint(number))
    {
        if (which_ & 0x100u) gShines += bytes4(rgb).rgb / 255.0;
        if (which_ & 0x40000000u) gShines += own.rgb;
        if (which_ & 0x20000000u) gShines += threeCoats(coats, coat, along);
        gShines *= float(much) / 255.0;
    }
    if (over != 255u && listed_) colour = lerp(colour, own.rgb, saturate(matReal(constants + over)));
    // How much of a metal, and how rough: from, to, as a picture says; and how
    // much light gets into the folds. 3-coat finish, clearcoat roughness, wear/rust,
    // and dirt/mud.
    float fold = 1.0;
    float3 wear = 0.5;
    float2 coated = 0.0; // how much varnish there is on it, and how rough that is
    if (number != 191u)
    {
        gReads = 4u;
        wear = tap(listed_ ? matWord(list + (far ? 60u : 68u)) : 0u, lies, float4(0.5, 0.5, 1.0, 1.0)).xyz;
        // (A paint that turns from one into the next is all three of them, each for its part.)
        bool turns = (which_ & 0x10000000u) != 0u;
        float3 parts = turns ? float3(saturate(1.0 - 2.0 * along), saturate(1.0 - 2.0 * abs(along - 0.5)), saturate(2.0 * along - 1.0)) : float3(1.0, 0.0, 0.0);
        gFinish = 0.0;
        [loop] for (uint i = 0u; i < (turns ? 3u : 1u); i++)
        {
            float4 finish = bytes4(rawWord(coats, coat + i * 76u + 24u)) / 255.0;
            uint top = rawWord(coats, coat + i * 76u + 60u);
            if ((top >> 24) & 1u) finish.zw = float((top >> 16) & 255u) / 255.0; // as rough everywhere
            gFinish += parts[i] * float2(lerp(finish.x, finish.y, wear.x), lerp(finish.z, finish.w, wear.y));
            coated += parts[i] * float2(top & 255u, (top >> 8) & 255u) / 255.0;
        }
        gVarnish = true;
        fold = wear.z;
    }
    uint flags = rawWord(gLists.zw, row_ + 16u), look = rawWord(gLists.zw, row_ + 20u);
    float bare, under;
    float2 how;
    if (listed_ && ours && !rim && number != 191u && worn(said, (first + paint) * 100u, look, flags, list, far, own.z, bare, under, how))
    {
        uint table = matWord(list + (far ? 28u : 32u)), third = coat + 152u, second = coat + 76u;
        gReads = 2u;
        float3 metal = lerp(bytes4(rawWord(coats, third + 16u)).rgb / 255.0, coatOf(table, rawWord(coats, third + 20u), saturate(own.x)), how.x);
        float keep = saturate(1.0 - bare - under);
        colour = colour * keep + metal * bare + coatOf(table, rawWord(coats, second + 20u), how.y) * under;
        float4 a = bytes4(rawWord(coats, third + 24u)) / 255.0, b = bytes4(rawWord(coats, second + 24u)) / 255.0;
        gFinish = gFinish * keep + float2(lerp(a.x, a.y, wear.x), lerp(a.z, a.w, wear.y)) * bare + float2(lerp(b.x, b.y, wear.x), lerp(b.z, b.w, wear.y)) * under;
        coated.x *= keep;
    }
    if (ours && !rim && !far)
    {
        uint marks = rawWord(gLists.zw, row_ + 60u) & 0x7ffffffu;
        if (marks == 0u) marks = facts.Load(OFF_WORN + 28u) & 0x7ffffffu;
        uint2 rows = noted(OFF_WORN + 40u);
        // (All ones: it has none. Asked for as a list, that was told to the log as a picture that is none, with an atomic addition for every ray to a car.)
        uint2 where_ = marks < NOTHING ? bytesOf(marks, IS_LIST) : uint2(NO_BYTES, 0u);
        if (rows.x != 0u && marks != 0u && where_.x != NO_BYTES)
        {
            ByteAddressBuffer m = ResourceDescriptorHeap[NonUniformResourceIndex(marks)];
            uint2 which = uint2(m.Load(part * 16u + 8u + where_.y), m.Load(part * 16u + where_.y)) & 65535u;
            gReads = 8u;
            if (which.x) marked(rows, which.x, colour);
            if (which.y) marked(rows, which.y, colour);
        }
    }
    if (number != 191u)
    {
        // Preserve base paint/metal finish separately from the dielectric clearcoat layer ("varnish" / "truth").
        if (listed_ && ours && !rim && !far) soiled(list, look, flags, (which_ & 8u) != 0u, 1.0 - own.y, colour, gFinish, coated, fold);
        gCoat = all(isfinite(coated)) ? float2(saturate(coated.x), clamp(coated.y, 0.02, 1.0)) : 0.0;
        if (gAsks) { gFinished = all(isfinite(gFinish)); gSheen = 0.0; }
        colour *= fold;
    }
    return true;
}
// People. What they wear is a mask and up to three rows of a palette, which of
// them is said for each; or, of several cloths, a picture of which cloth is
// where, and of each a dark, a middle and a light colour (its print is left out).
//  how: 0, 4 the place of the mask; 8 and more, less 4, that of a picture that is
//  the colour itself: skin, faces, eyes; 32 cloths, 33 a weapon's; 34 someone far
//  away; 35 a thing of one colour, which its word "who" says
// Whom the camera does not show, one behind it whom a window mirrors, has no list, but the same picture and palette stand in the
// record for the title's own rays. (Without them all people in windows were white dolls.)
// Someone far away wears no cloths, but 512 bytes of one table for all: 64 colours (nothing, blue, green, red), and which of them each of 256 places
// has. How red a corner is says its place; or, by a bit of "who", all three of its colours do, 21 places each. (Without it such people were grey dolls.)
float3 farOne(uint who)
{
    uint slot = facts.Load(OFF_WORN + 60u), own = (who >> 4) & 0x1fffe00u;
    if (slot == 0u || !(slot > 606783u ? gTick - gListed <= 2u && !AGED : looked(kindOf(viewOf(slot)) == TEXELS, slot, IS_ROW))) return 0.2;
    Buffer<uint> table = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    float3 said = vertexColour(4u).rgb * 255.0;
    uint3 part = uint3(round(said / 12.0));
    uint place = (who >> 29) & 1u ? uint(round(said.r)) : part.r + (said.g >= 6.0 ? 21u + part.g : 0u) + (said.b >= 6.0 ? 42u + part.b : 0u);
    uint at = own + table[own + 256u + place] * 4u;
    return linearOf(float3(table[at + 3u], table[at + 2u], table[at + 1u]) / 255.0);
}
float3 person(uint record, uint instance, uint how)
{
    uint list = recordWord(record, 64);
    if (how >= 8u && how < 32u) return tap(pictureOf(record, list, how - 4u), coordinates(12u), float4(0.3, 0.2, 0.15, 1)).rgb;
    uint who = rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 52u);
    if (how == 34u) return farOne(who);
    if (how == 35u) return float3((who >> 13) & 63u, (who >> 19) & 31u, (who >> 24) & 31u) / float3(63.0, 31.0, 31.0);
    uint2 worn = noted(OFF_WORN), cloths = select(how == 33u, noted(OFF_WORN + 16u), noted(OFF_WORN + 8u));
    if (worn.x == 0u || cloths.x == 0u) return 0.2;
    uint mine = (((who >> 13) & 8191u) + ((recordWord(record, 92) >> 8) & 255u)) * 48u;
    if (how >= 32u)
    {
        // (Theirs, too, stand in the record itself where there is no list. Those of thing number 0, plain white, were taken for them.)
        uint at = how == 32u && list != 0u ? rawWord(worn, mine + 28u) : recordWord(record, 56), which;
        if (rawWord(cloths, at + 3600u) & (1u << (((recordWord(record, 108) >> 24) + 1u) & 31u)))
        {
            uint slot = rawWord(cloths, at) & 0x7ffffffu;
            if (slot == 0u || slot >= NOTHING || !isFlat(slot, IS_COLOUR)) return 0.2;
            Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
            uint2 size; t.GetDimensions(size.x, size.y);
            which = uint(63.0 * t.Load(int3(int2(frac(coordinates(12u).at) * float2(size)), 0)).x);
        }
        else
        {
            ByteAddressBuffer vb = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
            which = uint(0.2470588 * float((vb.Load(vertexAt(4u).x) >> 8) & 255u));
        }
        at += min(which, 7u) * 16u;
        // How light its weave is, over all of it.
        float weave = 0.5;
        uint slot = rawWord(cloths, at + 1936u) & 0x7ffffffu;
        if (slot != 0u && slot < NOTHING && isFlat(slot, IS_COLOUR))
        {
            Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
            weave = saturate(t.SampleLevel(wrapLinear, 0.5, 16.0).y);
        }
        float4 mid = bytes4(rawWord(cloths, at + 2324u)) / 255.0;
        float3 end = bytes4(rawWord(cloths, at + (weave < 0.5 ? 2320u : 2328u))).rgb / 255.0;
        return lerp(weave, lerp(mid.rgb, end, abs(weave - 0.5) * 2.0), mid.a);
    }
    float4 mask = tap(pictureOf(record, list, how), coordinates(12u), float4(0.0, 0.5, 0.0, -1.0));
    float3 m = mask.xyz, unknown = mask.w < 0.0 ? 0.2 : m;
    uint slot = recordWord(record, 60) & 0x7ffffffu, rows = rawWord(worn, mine + 4u);
    if (slot == 0u || slot >= NOTHING || !isFlat(slot, IS_ROW) || (rows & 255u) == 255u) return unknown;
    Texture2D<float4> p = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    float step_ = asfloat(rawWord(worn, mine)), along = clamp(m.y, 0.002, 0.998);
    float3 colour = p.SampleLevel(wrapLinear, float2(along, step_ * (0.5 + float(rows & 255u))), 0.0).rgb;
    uint second = (rows >> 8) & 255u, third = (rows >> 16) & 255u;
    if (second != 255u) colour = lerp(colour, p.SampleLevel(wrapLinear, float2(along, step_ * (0.5 + float(second))), 0.0).rgb, m.x);
    if (third != 255u) colour = lerp(colour, p.SampleLevel(wrapLinear, float2(along, step_ * (0.5 + float(third))), 0.0).rgb, m.z);
    return colour;
}
// Things without pictures: each part has a colour of its own, in rows of 64 bytes that the thing
// brings along. Those of things that bring none lie in a table of the title's we do not have.
//  at: 52 its colour; 60 how it shines
bool said(uint number, uint instance, uint at, out float4 its)
{
    its = 0.0;
    uint rows = rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 56u);
    at += (instance & 1023u) * 64u;
    // Ruled materials (e.g. 27, 287) whose instance lacks a per-part table fall back cleanly without polluting materials_without_a_rule.
    if (rows == 0xffffffffu && ruleOf(number & 511u) == 0u) unruled(number);
    if (!ownWord(rows, at, rows)) return false;
    its = bytes4(rows) / 255.0;
    return true;
}
// The first eight pictures of a thing's material, which nearly all of them are ("titleColour").
static uint4 gFirst, gNext;
uint fromList(uint list, uint k)
{
    uint4 v = select((k & 4u) != 0u, gNext, gFirst);
    uint2 w = select((k & 2u) != 0u, v.zw, v.xy);
    uint its = select((k & 1u) != 0u, w.y, w.x);
    [branch] if (k > 7u) its = matWord(list + k * 4u);
    return its;
}
// Verified normal-map texture slot in the material's list, or 0 where not known.
// Matches the engine's deferred G-buffer layout (PS_DeferredTextured / PS_DeferredTexturedStdNC: spec slot + 1).
uint normalSlotOf(uint number)
{
    if (number >= 512u) return 0u;
    uint row = FINISHES[(SHINES_AS[number >> 2] >> ((number & 3u) * 8u)) & 31u];
    uint how = row & 255u, pic = (row >> 8) & 255u;
    return (how == 1u || how == 4u) && pic >= 1u ? pic + 1u : 0u;
}
// How a material shines that one picture, or none, says it of: "uv0" as its colour has it.
void shines(uint number, uint instance, uint list, uint constants, Uv uv0)
{
    uint row = FINISHES[(SHINES_AS[number >> 2] >> ((number & 3u) * 8u)) & 31u], how = row & 255u, constant = constants + (row >> 16) * 4u;
    if (how == 0u) return;
    if (how == 3u)
    {
        float4 its = 0.0;
        if (matReal(constant) == 0.0) its.zw = float2(matReal(constant + 4u), matReal(constant + 8u));
        else if (!said(number, instance, 60u, its))
        {
            float2 fallback = float2(matReal(constant + 4u), matReal(constant + 8u));
            if (!all(isfinite(fallback)) || any(fallback < 0.0) || any(fallback > 1.0)) return;
            its.zw = fallback;
        }
        finished(float3(its.zw, 0.0));
        return;
    }
    float3 sheen = sheenOf(fromList(list, (row >> 8) & 255u), uv0, (row >> 16) == 255u ? NO_SHEEN : constant);
    if (how == 2u && sheen.y >= 0.0)
    {
        if (number == 251u) sheen.y = lerp(sheen.y, saturate(sheenOf(gNext.y, coordinates(16u), NO_SHEEN).y), vertexColour(48u).g);
        sheen.xy = float2(0.0, 1.0 - sheen.y);
    }
    if (how == 4u && sheen.y >= 0.0) sheen.y = 0.0;
    finished(sheen);
}
// What of a material's pictures are found by a list, which a thing may lack for now ("person"): then it has the colour the title's own rays know ("albedo").
bool byList(uint number)
{
    uint rule = ruleOf(number & 511u), kind = rule & 7u;
    return kind != 0u && kind != 6u && (rule & 135u) != 135u;
}
// False where the material's program is not one of those known.
bool titleColour(uint4 head, uint record, uint instance, float u, out float3 colour)
{
    colour = 0;
    uint number = head.x >> 22;
    if (!gKnown || number >= 512u) return false;
#ifndef LIGHT_ONES
    if (painted(number, head.x & 7u, record, instance, colour)) return true;
#endif
    uint rule = ruleOf(number), kind = rule & 7u;
    if (kind == 0u)
    {
        if (rule != 0u)
        {
            // Road signs: the board. Their letters, each drawn from a list, are left out.
            uint board = recordWord(record, 96) + (rule >> 3);
            colour = saturate(float3(matReal(board), matReal(board + 4u), matReal(board + 8u)));
            return true;
        }
        unruled(number);
        return false;
    }
    uint list = recordWord(record, 64), constants = recordWord(record, 96), others = recordWord(record, 56);
    constants = select(kind == 3u, others, constants);
    gFirst = rawWord4(gLists.xy, list); gNext = rawWord4(gLists.xy, list + 16u);
    // (Which row of its palettes this instance wears is found on the way to where on its pictures the place is: three words, each by the one before. The material's
    // own if none.)
    float row_ = asfloat(rawWord(gLooks.zw, (rawWord(gLooks.xy, lookOf(instance) * 48u) & 65535u) << 3)), row1 = matReal(constants);
    Uv uv0 = placed(coordinates(12u), number, instance, constants);
#ifndef LIGHT_ONES
    if (kind == 6u) { colour = person(record, instance, rule >> 3); return true; }
    if (kind == 3u) { colour = walls(list, constants, uv0, u, rule >> 3); return true; }
#endif
    if (gAsks && kind != 2u) shines(number, instance, list, constants, uv0);
    if (kind == 7u)
    {
        if (rule & 128u)
        {
            float4 its;
            bool known = said(number, instance, 52u, its);
            colour = its.rgb;
            return known;
        }
        colour = tap(fromList(list, (rule >> 3) & 7u), uv0, float4(0.3, 0.3, 0.3, 1)).rgb;
        // Ground of two sorts: how much of the second, the vertices' green says.
        if (rule & 64u) colour = lerp(colour, tap(gNext.w, coordinates(16u), float4(0.3, 0.3, 0.3, 1)).rgb, vertexColour(48u).g);
        return true;
    }
    uint row = uint(clamp(select(row_ >= 0.0, row_, row1), 0.0, 65535.0));
    [branch] if (inSeries(number)) row = seriesRow(instance, row);
#ifndef LIGHT_ONES
    if (kind == 2u) { colour = layered(list, constants, uv0, row, rule >> 3); return true; }
#endif
    uint palette = select(kind == 1u, gFirst.z, select(kind == 5u, gFirst.w, gFirst.y)), picture = select(kind == 5u, gFirst.y, gFirst.x);
    uint kind1 = kindHere(palette), kind2 = kindHere(picture);
    float3 tint = paletteTint(palette, kind1, row, paletteIndex(16u));
    if (kind == 4u) { colour = tint; return true; }
    float3 base = tap(picture, kind2, uv0, float4(1, 1, 1, 1)).rgb;
    uint edge = EDGES[rule >> 3];
    if (edge != 0u)
    {
        // Worn edges: the tint gives way, or another paint takes over.
        uint at = constants + (edge >> 16) * 4u;
        float3 paint = float3(matReal(at), matReal(at + 4u), matReal(at + 8u));
        float width = select((edge & 255u) == 255u, 0.0, matReal(constants + (edge & 255u) * 4u));
        float amount = matReal(constants + ((edge >> 8) & 255u) * 4u);
        if (width != 0.0 || amount != 0.0)
        {
            float wear = 0.0;
            if (width != 0.0) 
            {
                uint amissW = gAmiss, amissOfW = gAmissOf;
                float4 its = tap(select(kind == 5u, gNext.x, gFirst.y), uv0, select(kind == 5u, 0.0, 1.0).xxxx);
                gAmiss = amissW; gAmissOf = amissOfW;
                wear = select(kind == 5u, its.z, 1.0 - its.w);
            }
            float keep = 1.0 - wear * width, sharp = smooth3(saturate(2.0 * keep));
            tint = lerp(1.0, tint, amount * (sharp - keep) + keep);
            tint = lerp(tint, linearOf(paint), saturate(amount * smooth3(saturate(1.0 - 2.0 * wear * width))));
        }
    }
    colour = saturate(tint * base);
    return true;
}

// ----------------------------------------------------------- what glows
// Signs, screens, tubes, lit panels: as the title's resolve programs make
// their light. Places in the material's constants and texture list, 255 none:
//  number, picture, its turn, hour (day, night), colour, share of the base,
//  other coordinates, facing, power, mask
struct Glow { uint number, picture, turn, hour, colour, share, other, facing, power, mask; };
static const Glow GLOWS[16] = {
    { 122u, 24u, 52u, 24u, 32u, 44u, 64u, 76u, 80u, 255u },
    { 125u, 24u, 84u, 52u, 64u, 76u, 96u, 108u, 112u, 255u },
    { 284u, 24u, 216u, 188u, 196u, 208u, 228u, 240u, 244u, 255u },
    { 116u, 28u, 132u, 100u, 112u, 124u, 144u, 156u, 160u, 255u },
    { 34u, 24u, 52u, 24u, 32u, 44u, 64u, 108u, 112u, 255u },
    { 322u, 24u, 56u, 28u, 36u, 48u, 68u, 112u, 116u, 255u },
    { 238u, 28u, 52u, 24u, 32u, 44u, 255u, 72u, 80u, 24u },
    { 167u, 28u, 52u, 24u, 32u, 44u, 255u, 100u, 112u, 24u },
    { 312u, 32u, 52u, 24u, 32u, 44u, 255u, 84u, 96u, 24u },
    { 45u, 32u, 52u, 24u, 32u, 44u, 255u, 76u, 80u, 24u },
    { 358u, 255u, 255u, 24u, 255u, 44u, 255u, 76u, 80u, 255u },
    { 158u, 255u, 255u, 24u, 255u, 44u, 255u, 76u, 80u, 255u },
    { 182u, 28u, 52u, 24u, 32u, 44u, 64u, 76u, 80u, 255u },
    { 269u, 28u, 52u, 24u, 32u, 44u, 64u, 76u, 80u, 255u },
    { 288u, 40u, 52u, 24u, 32u, 44u, 64u, 76u, 80u, 255u }, // the lamp of a room behind a window
    { 1023u, 255u, 255u, 255u, 255u, 255u, 255u, 255u, 255u, 255u } };
int glowRow(uint number)
{
    if (!glowing(number)) return -1;
    [loop] for (uint i = 0; i < 15u; i++) if (GLOWS[i].number == number) return int(i);
    return -1;
}
// The switch, dimmer, colour and blinking of this very sign.
float3 stateOf(uint instance)
{
    uint2 states = noted(OFF_PATH + 484u);
    if (states.x == 0u) return 1.0;
    uint look = rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 20u);
    uint at = (rawWord(gLooks.xy, look * 48u + 16u) >> 16) * 24u;
    uint rgb = rawWord(states, at + 4u), curve = rawWord(states, at + 12u);
    float3 v = asfloat(rawWord(states, at)) / 255.0 * bytes4(rgb).rgb;
    if (int(curve) >= 0)
    {
        uint a = rawWord(states, at + 16u) & 0x7ffffffu, b = rawWord(states, at + 20u) & 0x7ffffffu;
        float2 uv = float2(asfloat(rawWord(states, at + 8u)), asfloat(curve));
        if (a != 0u && a < NOTHING && isFlat(a, IS_ROW)) { Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(a)]; v *= t.SampleLevel(wrapLinear, uv, 0.0).rgb; }
        if (b != 0u && b < NOTHING && isFlat(b, IS_ROW)) { Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(b)]; v *= t.SampleLevel(wrapLinear, uv, 0.0).x; }
    }
    return all(isfinite(v)) ? max(v, 0.0) : 0.0;
}
// Things that stand in series (tubes, signs, screens) each have a light of their own, not that of their
// kind: its colour and how strong it is, or the colour that a group shares, or that of the lamp it belongs
// to. Read as the others are they all had one state, and that of something else: screens were dark in
// mirrors, or far too bright. "paint": the colour alone, which some of them wear.
// (One that blinks shines steadily here, and the flicker of its lamp is left out.)
bool inRow(uint number) { return number == 34u || number == 167u || number == 322u; }
float3 stateOfOne(uint instance, out float3 paint)
{
    paint = 0.0;
    uint row = ((instance >> 10) & 8191u) * 68u, each = (instance & 1023u) << 7;
    uint own = rawWord(gLists.zw, row + 56u), lamp = rawWord(gLists.zw, row + 60u), name, colour, power_;
    if (!ownWord(own, each + 116u, name) || !ownWord(own, each + 112u, colour) || !ownWord(own, each + 124u, power_)) return 0.0;
    uint way = (name >> 16) & 32767u;
    float power = asfloat(power_);
    paint = bytes4(colour).rgb / 255.0;
    if (name == 0xffffffffu || !(name & 32768u))
    {
        uint2 from = way < 248u ? noted(OFF_SHARED) : gLists.xy;
        // A build that does not say where the groups' colours are: as before, by its kind. Its own bytes are no colour here.
        if (way < 248u && from.x == 0u) { paint = 1.0; return stateOf(instance); }
        if (way < 248u || lamp != 0xffffffffu)
        {
            // (Neighbouring rays may ask the one and the other.)
            ByteAddressBuffer told = ResourceDescriptorHeap[NonUniformResourceIndex(from.x)];
            float4 v = asfloat(told.Load4(from.y + (way < 248u ? way * 16u : lamp + each + 32u)));
            // The less of it the more its own first byte says: towards grey.
            paint = lerp(v.rgb, dot(v.rgb, float3(0.2125, 0.7154, 0.0721)), paint.x);
            power *= v.w;
        }
        else if (way < 384u) paint = 0.0;
    }
    float3 its = paint * power;
    if (!all(isfinite(paint))) paint = 1.0;
    return all(isfinite(its)) ? max(its, 0.0) : 0.0;
}
// What a screen shows. Its other picture is the grid of its diodes, many times over
// the screen; this one has coordinates of its own, and a matrix that says which part
// of a sheet of ads is on. Read as the grid is, the sheet came out as many times.
float3 shown(Glow g, uint list, uint c, uint instance)
{
    Uv uv = coordinates(16u);
    if (g.number == 167u) uv = celled(uv, g.number, instance, c);
    Uv now = carried(uv, instance, c + 8u, 1.0);
    if (g.number == 45u)
    {
        // Wavy: another picture says how far off each point is.
        uv.at += matReal(c + 64u) * (tap(matWord(list + 28u), now, 0.5).xy * 2.0 - 1.0);
        return tap(matWord(list + g.mask), uv, 1.0).rgb;
    }
    float3 one = tap(matWord(list + g.mask), now, 1.0).rgb;
    if (g.number != 312u) return one;
    // A third picture that slides over it.
    Uv over = coordinates(56u);
    over.at += float2(matReal(c + 64u), matReal(c + 68u)) * asfloat(facts.Load(OFF_MOVES + 16u)) * 0.1591549;
    float4 two = tap(matWord(list + 28u), over, 0.0);
    float3 screen = 1.0 - saturate(1.0 - one) * saturate(1.0 - two.rgb), both = two.rgb;
    uint how = uint(max(matReal(c + 72u), 0.0));
    if (how == 1u) both = min(one, two.rgb);
    else if (how == 2u) both = one * two.rgb;
    else if (how == 3u) both = screen;
    else if (how == 4u) both = lerp(2.0 * one * two.rgb, 2.0 * screen - 1.0, round(one));
    else if (how > 4u) both = 1.0;
    return lerp(one, both, two.a);
}
float3 titleGlow(uint row, uint record, uint instance, float facing)
{
    Glow g = GLOWS[row];
    uint list = recordWord(record, 64), c = recordWord(record, 96);
    float day = matReal(c + g.hour), night = matReal(c + g.hour + 4u);
    float amount = night < 0.0 ? day : lerp(day, night, asfloat(facts.Load(OFF_PATH + 492u)));
    if (!(amount > 0.0) || !isfinite(amount)) return 0.0;
    float3 paint = 1.0, light = 0.0;
    [branch] if (inRow(g.number)) light = stateOfOne(instance, paint) * amount; else light = stateOf(instance) * amount;
    if (!any(light > 0.0)) return 0.0;
    if (g.facing != 255u) { float k = matReal(c + g.facing); if (k > 0.0) light *= pow(facing, k); }
    Uv uv0 = placed(coordinates(12u), g.number, instance, c), uv = uv0;
    if (g.other != 255u && round(matReal(c + g.other)) != 0.0) uv = placed(coordinates(16u), g.number, instance, c);
    float3 hue = g.number == 288u ? 1.0 : vertexColour(48u).rgb;
    if (g.colour != 255u) hue *= float3(matReal(c + g.colour), matReal(c + g.colour + 4u), matReal(c + g.colour + 8u));
    if (g.picture != 255u)
    {
        float2 r = float2(matReal(c + g.turn), matReal(c + g.turn + 4u));
        uv.at = float2(r.x * uv.at.x - r.y * uv.at.y, r.y * uv.at.x + r.x * uv.at.y);
        uv.e = float2(r.x * uv.e.x - r.y * uv.e.y, r.y * uv.e.x + r.x * uv.e.y);
        uv.f = float2(r.x * uv.f.x - r.y * uv.f.y, r.y * uv.f.x + r.x * uv.f.y);
        hue *= tap(matWord(list + g.picture), uv, 0.0).rgb;
    }
    if (g.mask != 255u) hue *= shown(g, list, c, instance);
    float3 p = float3(matReal(c + g.power), matReal(c + g.power + 4u), matReal(c + g.power + 8u));
    light *= select(p == 0.0, 1.0, pow(max(hue, 1e-8), p));
    float4 base = tap(matWord(list), uv0, float4(1, 1, 1, 1));
    // Nothing where its base is clear, but only if the material is cut out by it at all: others glow all over, however clear their base.
    // (At a pane it says how open that is; the panels of 116 leave the vertices out of it.)
    if ((recordWord(record, 0) & 256u) && g.number != 288u && (g.number == 116u ? 1.0 : vertexColour(4u).w) * base.w <= 0.0001) return 0.0;
    float share = matReal(c + g.share);
    if (share != 0.0)
    {
        float3 its = base.rgb; // as its palette tints it
        if (inRow(g.number) && matReal(c + (g.number == 167u ? 92u : 100u)) > 0.0) its *= paint;
        else if ((ruleOf(g.number) & 7u) == 1u) its *= paletteTint(matWord(list + 8u), tintRow(g.number, instance, c), paletteIndex(16u));
        light *= max((its - 1.0) * share + 1.0, 0.0);
    }
    return all(isfinite(light)) ? clamp(light, 0.0, 65000.0) : 0.0;
}
