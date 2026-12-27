// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
//
// With path traced light our own rays go to the lamps, and the lamps they shine for are taken out of the title's tiles before it lights the
// picture (`lampsTaken` of the renderer's shaders/paths/instead.hlsl). A shadow the title's traces find for one of those is one nobody looks
// at, and cost 3.4 ms at night in a room at 1440p. So a program of ours says beforehand which they are (`lampsTold` there), in a buffer that
// is always in the same place of the view heap (`TOLD` of render/views.rs) and holds nothing while the light is the title's:
//   0     the title's number of the frame it was said for, and how many tiles of 8 x 8 a row of the picture has
//   16    for each of 512 lamps, by its place in the title's list: its name among ours, or ~0 for one that stays the title's
//   4096  for each tile the names of up to eight lamps whose bulb it shows, a byte each (0xff: none). On those ours leaves that lamp to the title.
#define TOLD_SLOT 606788u
#define TOLD_NAMES 16u
#define TOLD_FIT 4096u
#define NOT_TAKEN 0xffffffffu

// The name of lamp `light` among ours, if ours shines for it in this frame.
uint taken_lamp(uint light, uint frame_id)
{
    ByteAddressBuffer told = ResourceDescriptorHeap[TOLD_SLOT];
    if (frame_id == 0u || told.Load(0u) != frame_id)
    {
        return NOT_TAKEN;
    }
    return told.Load(TOLD_NAMES + (light << 2u));
}

// Whether the title lights this tile with that lamp all the same.
bool shows_its_bulb(uint name, uint2 tile)
{
    ByteAddressBuffer told = ResourceDescriptorHeap[TOLD_SLOT];
    uint2 fit = told.Load2(TOLD_FIT + (tile.y * told.Load(4u) + tile.x) * 8u);
    bool shown = false;
    [unroll] for (uint f = 0u; f < 8u; f++)
    {
        shown = shown || (((fit[f >> 2u] >> ((f & 3u) << 3u)) & 255u) == name);
    }
    return shown;
}
