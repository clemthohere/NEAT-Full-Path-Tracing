// From VIPT by noasden (https://github.com/noasden/VIPT), GPL-3.0-or-later, changed for NEAT.
// Runs on the root signature of shadowmask:CS_TraceShadowRays_Checkerboard
// (559d9f0184e15fe3): the size and the normals when no sun pass of this frame
// has named them. Same words as "sunInputs".
cbuffer UserData : register(b0, space0) { uint4 ud[3]; };
ByteAddressBuffer lists : register(t252, space1);
ByteAddressBuffer shifts : register(t253, space1);
RWByteAddressBuffer world : register(u247, space1);
uint slotOf(uint table, uint at) { return lists.Load(((table + at) >> 5u) << 2u); }

[numthreads(1, 1, 1)]
void nightInputs()
{
    if (world.Load(808) == 1u) return;
    // (Bit 31: it lies in the arena, render/views.rs.)
    uint e = slotOf(ud[1].y, 0x80u);
    bool placed = (e >> 31u) != 0u;
    uint s = placed ? e << 4u : shifts.Load(min(e, 999999u) << 2u);
    ByteAddressBuffer cam = ResourceDescriptorHeap[placed ? 606783u : min(e, 999999u)];
    float2 size = asfloat(cam.Load2(s + 68u));
    if (!all(size >= 64.0) || !all(size <= 8192.0)) return;
    world.Store3(800, uint3(uint2(size + 0.5), 2u));
    world.Store(868, min(slotOf(ud[1].x, 4672u), 999999u));
}
