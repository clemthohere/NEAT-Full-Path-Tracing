// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Changed for NEAT: this file is new and stands on its rays and on how it reads the title's records.
// Windows with a room behind them (the title's materials 64, 178, 220 and 288). There is none: its programs find out what a look through the pane would meet in a
// box behind it, and take that from a picture of a room and one of the light in it. Here the same is done for whatever a ray sees through one, a mirror's above all.
// Which of the rooms are lit, how strongly and in which colour is as the main picture has it (crates/larp-shader/src/emit/window_rooms.rs, from larp-more-better
// #437, GPL-3.0-or-later, which has it from crsN/crsn-nightlight-fix). Read from the title's programs for these materials; what hangs before the pane, letters and
// frost, and how a thick one bends the look are left out.
// Where a constant is that those of 178 and 220 have at that byte.
uint roomAt(uint number, uint at)
{
    if (number == 64u) return at + (at < 84u ? 0u : (at < 156u ? 8u : (at >= 236u && at <= 264u ? 20u : 16u)));
    if (number == 288u) return at - (at < 356u ? 48u : 52u);
    return at;
}

int cellOf(float p, float parts) { return int(floor(p * parts)); }
uint noiseOf(uint key, uint salt) { uint v = salt + key * 747796405u; return (v ^ (v >> 16)) * 277803737u; }
#define RARE(noise, share) ((noise) < uint((share) * 4294967296.0))
// How the lamp of the room is that has its middle there (in the world); none is lit where it is black.
float3 roomLit(float3 at)
{
    uint day = WINDOWS_NIGHT & 0x1ffffu, percent = WINDOWS_NIGHT >> 17;
    // Houses have their colours together; two sorts of them are offices.
    uint house = uint(cellOf(at.x, 1.0 / 120.0)) + uint(cellOf(at.y, 1.0 / 184.0)) * 0x85ebca6bu, sort = noiseOf(house, 6157u);
    bool cool = RARE(sort, 0.29), neutral = RARE(sort, 0.47), glass = RARE(sort, 0.13) != RARE(sort, 0.22), office = glass || neutral != RARE(sort, 0.635);
    int storey = cellOf(at.z - 0.3, 1.0 / 3.3);
    uint column = uint(cellOf(at.x, 0.1)) + uint(cellOf(at.y, 0.1)) * 0x27d4eb2du, room = column + uint(storey) * 0x165667b1u;
    // Of eight rooms one above the other as many are lit as should be, and rows of an office together.
    uint stack = (office && RARE(noiseOf(column, 0xea83931bu), 0.68) ? house : column) + uint(storey & ~7) * 0x165667b1u;
    uint rank = noiseOf(stack + day * 0x9e3779b9u, 0xac564b05u) + uint(storey) * 0x60000000u;
    rank = (rank & 0xe0000000u) | (noiseOf(room + day * 0x9e3779b9u, 0x75b326a1u) & 0x1fffffffu);
    uint lamp = noiseOf(room, 0xd1b54a35u), power = lamp << 12;
    float strong = office ? (RARE(power, 0.38) ? 0.5 : 0.96) : (RARE(power, 0.38) ? 0.2 : (RARE(power, 0.79) ? 0.51 : 1.0));
    float3 colour = cool ? float3(0.43, 0.85, 1.0) : (neutral ? float3(0.98, 0.96, 0.93) : float3(1.0, 0.60, 0.255));
    if (cool ? RARE(lamp, 0.105) : RARE(lamp, 0.245)) colour = neutral ? float3(1.0, 0.79, 0.53) : float3(0.90, 0.97, 1.0);
    if (RARE(lamp, 0.046)) colour = RARE(lamp, 0.012) ? float3(0.91, 0.065, 1.0) : float3(0.105, 0.98, 0.77);
    if (office) colour = glass ? float3(0.70, 1.18, 1.06) : float3(1.0, 0.61, 0.24);
    // Stairs are lit all night.
    uint shaft = uint(cellOf(at.x + 3.0, 1.0 / 6.0)) + uint(cellOf(at.y, 1.0 / 6.0)) * 0x27d4eb2du;
    if (RARE(noiseOf(shaft, 0x5c129a73u), 0.012) || shaft == 2651563954u || shaft == 97513701u || shaft == 1434044223u) return float3(0.76, 0.93, 0.93);
    return (rank >> 8) < percent * 167773u ? colour * strong : 0.0;
}
// One of its pictures for all around, as a ray sees it that is so wide where a room is so large.
float3 aroundRoom(uint handle, float3 way, float large)
{
    uint slot = handle & 0x7ffffffu;
    if (!named(slot) || !isRound(slot, IS_COLOUR)) return 0.0;
    TextureCube<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    float2 size; float mips;
    t.GetDimensions(0, size.x, size.y, mips);
    float3 v = t.SampleLevel(wrapLinear, way, clamp(log2(max(size.x * gFoot / large, 1.0)), 0.0, max(mips - 1.0, 0.0))).rgb;
    return all(isfinite(v)) ? max(v, 0.0) : 0.0;
}
// What shines through the pane, before the exposure. "own": the colour of what is on the pane, its frame or a curtain; "row": where GLOWS has its lamp, if it does.
float3 lookIn(uint number, int row, uint record, uint instance, float3 place, float3 n, float3 d, float3 own)
{
    uint list = recordWord(record, 64), c = recordWord(record, 96);
    float facing = -dot(d, n);
    if (list == 0u || !(facing > 0.0)) return 0.0;
    #define ROOM(at) matReal(c + roomAt(number, at))
    bool block = number == 178u, one = number == 288u;
    // (The lamp of that one first: it asks for much, and nothing else has to be kept meanwhile.)
    float3 lamp = !one ? 1.0 : (row < 0 ? 0.0 : titleGlow(uint(row), record, instance, facing));
    if (!any(lamp > 0.0)) return 0.0;
    // How large the box is: how many rooms side by side, floors, and rooms one behind the other. Either the corners say it all, or the constants do.
    ByteAddressBuffer vb = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
    uint said_ = vb.Load(vertexAt(52u).x);
    uint4 its = uint4(said_ & 255u, (said_ >> 8) & 255u, (said_ >> 16) & 255u, said_ >> 24);
    bool told = round(ROOM(364u)) == 1.0;
    float2 uv = coordinates(56u).at, more = coordinates(60u).at;
    float side = told ? 1.0 - more.y : ROOM(340u), deep = side * (told ? float(its.y) * (5.0 / 255.0) : ROOM(336u));
    float high = told ? side * (block ? 1.0 : more.x) : ROOM(340u) * (block ? 1.0 : ROOM(344u));
    float beside = max(round(float(its.w) * (20.0 / 255.0)), 1.0), across = ROOM(328u);
    float3 many = float3(round(across) >= 1.0 ? beside * across : max(across + beside - 1.0, 1.0), max(round(ROOM(332u)), 1.0),
                         1.0 + (told ? float(its.x >> 2) : round(float(its.x) * 0.125)));
    float3 box = float3(side * beside, high * many.y, deep * many.z);
    if (!all(box > 0.01) || !all(box < 10000.0)) return 0.0;
    // Where the look comes in and where it goes, in parts of the box: to the side its picture runs, up, and out of the wall.
    float3 up = float3(0.0, 0.0, 1.0), p, way;
    if (block)
    {
        // (A whole block of them: the corners say where in it they are, and it stands turned.)
        float turned, straight;
        sincos(coordinates(64u).at.x * (PI / 180.0), turned, straight);
        float3 q = float3(uv.x, 1.0 - uv.y, more.x);
        p = float3(straight * q.y + turned * q.x, q.z, turned * q.y - straight * q.x) / box;
        way = float3(straight * d.y + turned * d.x, d.z, turned * d.y - straight * d.x) / box;
    }
    else
    {
        up -= n * dot(up, n);
        if (dot(up, up) < 1e-3) return 0.0;
        up = normalize(up);
        float3 along = cross(up, n);
        if (!(vb.Load(vertexAt(72u).x) >> 30)) along = -along;
        p = float3(uv.x - 0.5, (0.5 - uv.y) * side / box.y, 0.5);
        way = float3(dot(d, along), dot(d, up), -facing) / box;
        place += gCam.position - along * (p.x * box.x) + up * (side * (uv.y - 0.5));
    }
    // (Of the blocks the main picture shows all lit.)
    float3 lit = block ? 1.0 : roomLit(place);
    if (!any(lit > 0.0)) return 0.0;

    // How much of the pane is open: its frame and what stands on it are its own picture, dirt and curtains the second.
    Uv first = coordinates(12u), other = first;
    float dirt;
    if (one) first = placed(first, number, instance, c);
    else
    {
        other = coordinates(16u);
        Uv over = either(ROOM(84u) == 1.0, first, other);
        first = either(matReal(c + 28u) == 1.0, first, other);
        float2 scale = float2(ROOM(88u), ROOM(92u));
        over.at = float2(over.at.x * scale.x, 1.0 - (1.0 - over.at.y) * scale.y); over.e *= scale; over.f *= scale;
        dirt = tap(matWord(list + 20u), over, 0.0).w;
    }
    float shut = tap(matWord(list), first, float4(0, 0, 0, 1)).w;
    if (one) dirt = shut;
    if (!(shut < 1.0) || !(dirt <= 0.98)) return 0.0;
    float open = 1.0 - shut, curtain = saturate(1.24389 * (shut - 0.19607)) + (shut > 0.0980392 && shut < 0.176471 ? 0.4 : 0.0);
    if (ROOM(388u) == 1.0 && ROOM(396u) == 1.0)
    {
        curtain = saturate(1.18605 * ((one ? shut * matReal(c + 316u) : dirt) - 0.156863));
        float thin = 1.0 - curtain;
        open *= thin * thin * thin;
    }
    if (shut > 0.05 && ROOM(392u) == 1.0) open *= ROOM(408u) * (shut > 0.156863 ? 0.1 - 0.1 * saturate(1.18605 * (shut - 0.156863)) : 1.0 - 0.9 * saturate(6.375 * shut));

    // Out of the box again: what is there. Each room has the whole of the picture.
    float3 far = select(abs(way) > 1e-6, (sign(way) * 0.5 - p) / way, 1e9);
    float t = max(min(far.x, min(far.y, far.z)), 0.0);
    float3 q = p + way * t, cell = frac((q + 0.5) * many) * 2.0 - 1.0;
    if (t == far.x) cell.x = sign(way.x);
    else if (t == far.y) cell.y = sign(way.y);
    else cell.z = sign(way.z);
    uint quarter = (told ? its.x : uint(round(float(its.y) / 85.0))) & 3u;
    float2 turn = quarter == 0u ? float2(0.0, 1.0) : (quarter == 1u ? float2(1.0, 0.0) : (quarter == 2u ? float2(0.0, -1.0) : float2(-1.0, 0.0)));
    float3 look = float3(turn.x * cell.z - turn.y * cell.x, turn.y * cell.z + turn.x * cell.x, cell.y);
    float3 seen = aroundRoom(matWord(list + (one ? 24u : 16u)), look, side), light = aroundRoom(matWord(list + (one ? 36u : 44u)), look, side);
    // People and things, flat, a little behind the pane.
    float away = ROOM(348u) * deep / facing;
    float2 there = p.xy + way.xy * away;
    if (its.z != 255u && away < t && all(abs(there) < 0.5))
    {
        uint which = its.z < 151u ? its.z / 15u : 9u, part = which / 2u + 1u;
        float2 on = frac(many.xy * float2(0.5 + there.x, 0.5 - there.y)) * 0.5;
        if (which & 1u) on.x = 0.5 - on.x;
        on += float2(part == 2u || part >= 4u ? 0.5 : 0.0, part >= 3u ? 0.5 : 0.0);
        float4 thing = 0.0;
        uint slot = matWord(list + (one ? 32u : 28u)) & 0x7ffffffu;
        if (named(slot) && isFlat(slot, IS_COLOUR))
        {
            Texture2D<float4> t_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
            float2 size; float mips;
            t_.GetDimensions(0, size.x, size.y, mips);
            thing = t_.SampleLevel(wrapLinear, on, clamp(log2(max(size.x * 0.5 * gFoot / side, 1.0)), 0.0, max(mips - 1.0, 0.0)));
        }
        float much = saturate(thing.w / max(ROOM(356u), 1e-3));
        seen = lerp(seen, thing.rgb, much); light = lerp(light, ROOM(372u), much);
    }

    // Its lamp, and what the glass keeps back.
    float3 kept = lerp(1.0, own, ROOM(300u)), strong = kept;
    if (one) strong *= lamp;
    else
    {
        strong *= tap(matWord(list + 48u), first, 0.0).rgb * ROOM(264u);
        float by = ROOM(352u);
        if (by > 0.0) strong *= pow(saturate(facing), by);
    }
    float rough = saturate(saturate(1.0 - tap(matWord(list + (one ? 4u : 36u)), first, 0.0).w - matReal(c + (one ? 212u : (number == 64u ? 256u : 236u)))) + matReal(c + (one ? 100u : 56u)));
    float thick = max(ROOM(304u) + ROOM(312u) * rough, 0.0), least = ROOM(324u), slant = ROOM(320u);
    if (least >= 0.0) thick = lerp(least, thick, vertexColour(4u).w);
    thick = max(thick + abs(slant) * (min(ROOM(316u), thick * (slant > 0.0 ? 1.0 / max(facing, 1e-4) : facing)) - thick), 0.0);
    float3 glass = exp2(-1.4427 * thick * float3(ROOM(288u), ROOM(292u), ROOM(296u)) * (1.0 - own * ROOM(300u)));
    float3 all_ = lerp(seen, own, curtain) * light * strong * glass * (open * lit);
    return all(isfinite(all_)) ? clamp(all_, 0.0, 65000.0) : 0.0;
    #undef ROOM
}
