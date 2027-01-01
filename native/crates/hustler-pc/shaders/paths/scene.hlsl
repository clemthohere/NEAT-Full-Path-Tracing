// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Runs on the root signature of CS_ScreenProbes_TraceRays..WithFar
// (f22a76fcb967ee59): notes where this frame's material records are, and how far around
// the camera its near structure holds all there is.
cbuffer UserData : register(b0, space0) { uint4 ud[2]; };
ByteAddressBuffer lists : register(t252, space1);
ByteAddressBuffer shifts : register(t253, space1);
RWByteAddressBuffer world : register(u247, space1);
// The buffer that the table names there, and where in it: bit 31 says that it lies in the arena (render/views.rs).
uint2 viewAt(uint at)
{
    uint v = lists.Load(((ud[1].x + at) >> 5) << 2), slot = min(v, 999999u);
    return (v >> 31) ? uint2(606783u, v << 4) : uint2(slot, shifts.Load(slot << 2));
}
[numthreads(1, 1, 1)]
void records()
{
    uint2 view = viewAt(608u), said = viewAt(896u);
    world.Store4(32, uint4(view, world.Load(0), lists.Load(((ud[1].x + 608u) >> 5) << 2)));
    ByteAddressBuffer b = ResourceDescriptorHeap[view.x], constants = ResourceDescriptorHeap[said.x];
    world.Store(8, constants.Load(1992u + said.y));
    uint size; b.GetDimensions(size);
    world.Store(544, size);
    for (uint i = 0; i < 28; i++) world.Store(560 + 4 * i, b.Load(view.y + i * 116u));
}
