

















































#define MAGIC 0x50543237u


#ifdef BIG
#define PIXELS 4980736u
#else
#define PIXELS 2097152u
#endif
#define OFF_CAM 128u
#define OFF_CNT 384u
#define OFF_MASK 512u
#define OFF_SKY 1024u
#define OFF_LAMP 16384u
#define LAMP_SIZE 96u

#define OFF_OLD 40960u


#define OFF_BEAM 49152u




#define OFF_FG 65536u

#define OFF_LIGHT (OFF_FG + PIXELS * 16u)

#define OFF_GLOW (OFF_LIGHT + PIXELS * 8u)


#define OFF_THRU (OFF_GLOW + PIXELS * 8u)




#define OFF_SUN (OFF_THRU + PIXELS * 4u)

#define OFF_GONE (OFF_SUN + PIXELS * 4u)

#define OFF_CLOUD (OFF_GONE + 4096u)
#define CLOUD_N 256u
#define OFF_FINE (OFF_CLOUD + 524288u) 
#define FINE_N 256u


uint lampMark(uint w12, uint w16, uint w24, uint w28, uint w44)
{
    return ((w16 & 511u) * 0x9e3779b1u ^ w12 * 0x85ebca77u ^ w28 * 0xc2b2ae3du ^ w44 * 0x27d4eb2fu ^ (w24 >> 30) * 0x165667b1u) & ~3u;
}
#define SAME_LAMP 6.0








#define OFF_CLIP (OFF_FINE + FINE_N * FINE_N * 8u)




#define OFF_FOG (OFF_CLIP + 65536u)
#define FOG_X 64u
#define FOG_Y 36u
#define FOG_Z 24u
#define FOG_CELLS (FOG_X * FOG_Y * FOG_Z)
#define FOG_NEAR 0.7
#define FOG_FAR 140.0
uint fogCell(uint3 c, uint side) { return OFF_FOG + 64u + (side * FOG_CELLS + (c.z * FOG_Y + c.y) * FOG_X + c.x) * 8u; }




float oursInHaze(float z, float2 rule)
{
    float at = rule.x * log2(rule.y * z + 1.0);
    return at < 1.0 ? saturate(20.0 * (at - 0.95)) : 1.0;
}


#define OFF_GRID (OFF_FOG + 64u + FOG_CELLS * 16u)
#define GRID_M 4.0
static const int3 GRID_N = int3(48, 48, 12);
uint gridAt(float3 p)
{
    int3 c = int3(floor(p / GRID_M)) + GRID_N / 2;
    if (any(c < 0) || any(c >= GRID_N)) return 0u;
    return OFF_GRID + uint((c.z * GRID_N.y + c.y) * GRID_N.x + c.x) * 32u;
}


#define OFF_SLOT (OFF_GRID + 884736u)






#define OFF_PATHS (OFF_SLOT + 1088u)
uint pathAt(uint index, uint side) { return OFF_PATHS + (side * PIXELS + index) * 16u; }
#define OFF_ENDS (OFF_PATHS + PIXELS * 32u)
uint endAt(uint index, uint side) { return OFF_ENDS + (side * PIXELS + index) * 4u; }



#define OFF_HELD (OFF_ENDS + PIXELS * 8u)
uint heldAt(uint index, uint side) { return OFF_HELD + (side * PIXELS + index) * 8u; }





#define OFF_CACHE (OFF_HELD + PIXELS * 16u)
#define CELLS 524288u
#define OFF_KEY (OFF_CACHE + 256u)
#define OFF_ASKED (OFF_KEY + CELLS * 4u)
#define OFF_PLACE (OFF_ASKED + CELLS * 4u)
#define OFF_LIT (OFF_PLACE + CELLS * 16u)
#define OFF_TODO (OFF_LIT + CELLS * 32u)
#define TODO_MAX 131072u









#define OFF_RAYS (OFF_TODO + TODO_MAX * 4u)
#define RAYS (PIXELS * 2u)
uint rayAt(uint i) { return OFF_RAYS + 64u + i * 8u; }
uint foundAt(uint i) { return OFF_RAYS + 64u + (RAYS + i) * 8u; }





#define OFF_STUFF (OFF_RAYS + 64u + RAYS * 16u)



#define STUFF_VELVET 0x400000u
#define STUFF_CLOTH 0x10000u
#define STUFF_PLANT 0xffffu
uint stuffAt(uint index) { return OFF_STUFF + index * 4u; }

#define STUFF_HAIR 0x4000000u
bool isHair(uint stuff, uint tick) { return (stuff & 0xfc7f0000u) == STUFF_HAIR && ((stuff >> 23) & 7u) == (tick & 7u); }






#define HINTS 16384u
#define OFF_HINT (OFF_STUFF + PIXELS * 4u)
#define OFF_HINT_WAY (OFF_HINT + HINTS * 16u)
#define HINT_BYTES 1024u 
#define OFF_HINT_NEW (OFF_HINT_WAY + HINTS * HINT_BYTES)
#define OFF_HINTED (OFF_HINT_NEW + HINTS * HINT_BYTES)




#define OFF_HINT_CUT (OFF_HINTED + PIXELS * 4u)
#define CUT_BYTES 84u




#define SEEN_N 16u
#define OFF_SEEN (OFF_HINT_CUT + HINTS * CUT_BYTES)
uint seenAt(uint2 tile, uint width, uint side) { return OFF_SEEN + 256u + ((tile.y * ((width + 7u) >> 3) + tile.x) * 2u + side) * SEEN_N * 8u; }




#define OFF_EVEN (OFF_SEEN + 256u + PIXELS / 4u * SEEN_N + 16384u * SEEN_N)
uint evenAt(uint2 tile, uint width, uint part) { return OFF_EVEN + ((tile.y * ((width + 7u) >> 3) + tile.x) * 3u + part) * 16u; }
uint evenStray(uint2 tile, uint width, uint side) { return evenAt(tile, width, 2u) + 8u + side * 4u; }




#define OFF_READY (OFF_EVEN + PIXELS / 4u * 3u + 49152u)
#define OFF_GRID_OF (OFF_READY + 17424u)








#define OFF_PURE (OFF_READY + 17456u)




#define OFF_SHORE (OFF_READY + 17664u)
#define SHORE_N 128
#define OFF_SHORE_WIDE (OFF_SHORE + 131072u)
#define SHORE_WIDE 16.0
uint shoreAt(int2 c) { return OFF_SHORE + uint((c.y & 127) * SHORE_N + (c.x & 127)) * 8u; }
uint shoreTag(int2 c) { return uint((c.x >> 7) & 15) | uint((c.y >> 7) & 15) << 4; }
uint wideAt(int2 c) { return OFF_SHORE_WIDE + uint((c.y & 15) * 16 + (c.x & 15)) * 8u; }
uint wideTag(int2 c) { return uint((c.x >> 4) & 15) | uint((c.y >> 4) & 15) << 4; }





#define OFF_GLASS (OFF_SHORE + 133120u)



#define OFF_FIT (OFF_GLASS + 256u + PIXELS * 20u)
uint fitAt(uint2 tile, uint width) { return OFF_FIT + (tile.y * ((width + 7u) >> 3) + tile.x) * 8u; }

#define OFF_NAME (OFF_FIT + PIXELS / 8u + 8192u)



#define OFF_RISE (OFF_NAME + 4096u)



#define OFF_WATER (OFF_RISE + 16u + PIXELS / 4u + 16384u)


#define OFF_FROM (OFF_WATER + 256u + PIXELS * 16u)
#define OFF_WENT (OFF_FROM + TODO_MAX * 16u)





#define OFF_AIR (OFF_WENT + TODO_MAX * 4u)
#define AIR_UP 8u
#define AIR_FAR 16u
#define AIR_NEAR 8.0
uint airAt(uint up, uint far) { return OFF_AIR + 16u + (up * AIR_FAR + far) * 8u; }
#define AIR_KEPT 120u 




#define OFF_SHOWN (OFF_AIR + 16u + AIR_UP * AIR_FAR * 8u)











#define SPOTS 4096u
#define NEAR_SPOTS 24u
#define NEAR_SHOWN 16u
#define NEAR_ALL (NEAR_SPOTS + NEAR_SHOWN)
#define NEAR_BYTES (32u + NEAR_ALL * 12u + NEAR_SHOWN * 4u)
#define OFF_SPOTS (OFF_SHOWN + 96u + PIXELS * 8u)
#define OFF_NEAR (OFF_SPOTS + 16u + SPOTS * 260u)
uint spotAt(uint i) { return OFF_SPOTS + 16u + SPOTS * 4u + i * 256u; }
uint nearAt(uint hint) { return OFF_NEAR + hint * NEAR_BYTES; }


#define OFF_DYE (OFF_NEAR + HINTS * NEAR_BYTES)
#define FILM_ALONE 1u 






#define SUNS 512u
#define OFF_SUNS (OFF_DYE + PIXELS * 4u)
uint sunAt(uint i) { return OFF_SUNS + 16u + SUNS * 4u + i * 128u; }
#define OFF_SUNLIT (OFF_SUNS + 16u + SUNS * 132u)







#ifdef BIG
#define MIST_X 240u
#define MIST_Y 108u
#else
#define MIST_X 160u
#define MIST_Y 90u
#endif
#define MIST_Z 64u
#define MIST_NEAR 0.5
#define MIST_CELLS (MIST_X * MIST_Y * MIST_Z)
#define OFF_MIST (OFF_SUNLIT + PIXELS * 4u)
#define OFF_MIST_SUM (OFF_MIST + 256u + MIST_CELLS * 24u)

#define MIST_SPOTS 16u
#define OFF_MIST_COLUMN (OFF_MIST_SUM + MIST_CELLS * 12u)


#define OFF_MIST_HAD (OFF_MIST_COLUMN + MIST_X * MIST_Y * 64u)
#define MIST_HAD (PIXELS / 4u + 4096u)
#define MIST_DEEP 32u
#define OFF_MIST_AIR (OFF_MIST_HAD + MIST_HAD * 8u)
#define MIST_AIR ((PIXELS / 256u + 512u) * MIST_DEEP)
uint mistColumn(uint2 c) { return OFF_MIST_COLUMN + (c.y * MIST_X + c.x) * 64u; }
uint mistCell(uint3 c, uint side) { return OFF_MIST + 256u + (side * MIST_CELLS + (c.y * MIST_X + c.x) * MIST_Z + c.z) * 12u; }
uint mistSum(uint3 c) { return OFF_MIST_SUM + ((c.y * MIST_X + c.x) * MIST_Z + c.z) * 12u; }



#define THINGS 8192u
#define WANTED_FOR 32u 
#define OFF_WANTED (OFF_MIST_AIR + MIST_AIR * 4u)

#define OFF_OWN (OFF_WANTED + THINGS * 8u)


#define OFF_NEARBY (OFF_OWN + PIXELS * 4u)




#define OFF_GLITTER (OFF_NEARBY + (PIXELS / 64u + 1024u) * 64u)
#define GLITTER_SPOT 0x10000000u
#define GLITTER_MET 0x20000000u
#define GLITTER_TURN 0x40000000u
#define GLITTER_IS 0x80000000u


#define OFF_FLUX (OFF_GLITTER + PIXELS * 16u)
#define FLUX_TILES (PIXELS / 64u + 1024u)









#define OFF_PLANE (OFF_FLUX + FLUX_TILES * 128u)
#define OFF_SHEETS (OFF_PLANE + PIXELS * 4u)
#define SHEETS 1024u



#define OFF_GLOWN (OFF_SHEETS + SHEETS * 8u)
#define GLOWN_N 64u
#define GLOWN_FAR 60.0
#define OFF_PARTS (OFF_GLOWN + 2u * GLOWN_N * 16u)
#define PARTS 48u
#define PART_SIZE 80u


#define OFF_SAID (OFF_PARTS + PARTS * PART_SIZE)
#define SAID_N 64u




#define OFF_WORST (OFF_SAID + SAID_N * 32u)




#define OFF_WHY (OFF_WORST + 96u)



#define OFF_THEIRS (OFF_WHY + 128u)
#define THEIR_HEIGHTS 64u

#define OFF_SHARP (OFF_THEIRS + 8192u)

#define OFF_ASKS (OFF_SHARP + 33554432u)
#define ASKS_SIZE 20u


#define OFF_POOL (OFF_ASKS + PIXELS * ASKS_SIZE)


#define OFF_SPARKS (OFF_POOL + SPOTS * 16u)
#define OFF_END (OFF_SPARKS + PIXELS * 8u)
float fogDepth(float k) { return FOG_NEAR * pow(FOG_FAR / FOG_NEAR, k / float(FOG_Z)); }
float mistDepth(float k) { return MIST_NEAR * pow(FOG_FAR / MIST_NEAR, k / float(MIST_Z)); }
float mistSlice(float z) { return float(MIST_Z) * log2(max(z, MIST_NEAR) / MIST_NEAR) / log2(FOG_FAR / MIST_NEAR); }
float fogSlice(float z) { return float(FOG_Z) * log2(max(z, FOG_NEAR) / FOG_NEAR) / log2(FOG_FAR / FOG_NEAR); }



#define OFF_PATH 9216u

#define OFF_LEAVES (OFF_PATH + 576u)



#define OFF_SILH 9792u
#define MARK(k) { uint at_; world.InterlockedAdd(OFF_PATH + 128u, 1u, at_); world.Store(OFF_PATH + 132u + (at_ & 63u) * 4u, (seen_.Load(0) << 8) | (k)); }

#define OFF_LOOK 9856u


#define OFF_HAZY 10000u




#define OFF_COVER 10032u

#define OFF_SIDES 10144u


#define OFF_TRUTH 10240u

#define OFF_UNKNOWN 10304u





#define OFF_WORN 10368u

#define OFF_MET 12480u


#define OFF_SHINES 13504u


#define OFF_MOVES 13904u


#define OFF_WRONG 13952u


#define OFF_CLOTH 14032u


#define OFF_BARE 14112u
#define BARE_N 6u


#define OFF_GLOSS 15360u


#define OFF_AMISS 15488u
#define AMISS_N 48u
#define SKY_N 32u
#define FAR_FADE 20000.0 
static const float PI = 3.14159265;
static const float INV_PI = 0.318309886;

float lum(float3 c) { return dot(c, float3(0.2126, 0.7152, 0.0722)); }
float most(float3 c) { return max(c.x, max(c.y, c.z)); }

float pureOf(float3 c) { return max(c.x, c.y) < 0.1 * c.z && isfinite(c.z) ? c.z : 0.0; }


float felt(float3 c) { return sqrt(dot(c * c, float3(0.3, 0.5, 0.2))); }
uint2 packHalf4(float3 rgb, float a)
{
    rgb = clamp(rgb, 0.0, 65000.0);
    a = clamp(a, 0.0, 65000.0);
    return uint2(f32tof16(rgb.x) | (f32tof16(rgb.y) << 16), f32tof16(rgb.z) | (f32tof16(a) << 16));
}
float4 unpackHalf4(uint2 v)
{
    return float4(f16tof32(v.x), f16tof32(v.x >> 16), f16tof32(v.y), f16tof32(v.y >> 16));
}
uint packNormal(float3 n)
{
    n /= abs(n.x) + abs(n.y) + abs(n.z);
    float2 e = n.xy;
    if (n.z < 0.0) e = (1.0 - abs(n.yx)) * float2(n.x >= 0.0 ? 1.0 : -1.0, n.y >= 0.0 ? 1.0 : -1.0);
    uint2 q = (uint2)round(saturate(e * 0.5 + 0.5) * 65535.0);
    return q.x | (q.y << 16);
}
float3 unpackNormal(uint v)
{
    float2 e = float2(v & 65535u, v >> 16) / 32767.5 - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = saturate(-n.z);
    n.xy += float2(n.x >= 0.0 ? -t : t, n.y >= 0.0 ? -t : t);
    return normalize(n);
}

float3 oct24(uint v)
{
    float2 e = 0.000488400517 * float2(v & 4095u, (v >> 12) & 4095u) - 1.0;
    float z = 1.0 - abs(e.x) - abs(e.y), f = saturate(-z);
    return normalize(float3(e + float2(e.x >= 0.0 ? -f : f, e.y >= 0.0 ? -f : f), z));
}

float2 octEncode(float3 d)
{
    d /= abs(d.x) + abs(d.y) + abs(d.z);
    float2 e = d.xy;
    if (d.z < 0.0) e = (1.0 - abs(d.yx)) * float2(d.x >= 0.0 ? 1.0 : -1.0, d.y >= 0.0 ? 1.0 : -1.0);
    return e * 0.5 + 0.5;
}
float3 octDecode(float2 uv)
{
    float2 e = uv * 2.0 - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float t = saturate(-n.z);
    n.xy += float2(n.x >= 0.0 ? -t : t, n.y >= 0.0 ? -t : t);
    return normalize(n);
}
struct Camera
{
    float3 x, y, z;   
    float3 position;  
    float exposure;
};



#define RS "RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED), RootConstants(num32BitConstants=8,b0), " \
    "UAV(u0), SRV(t5), SRV(t6), UAV(u3), SRV(t0), SRV(t1), SRV(t2), SRV(t7), SRV(t3), SRV(t4), " \
    "StaticSampler(s0,filter=FILTER_MIN_MAG_MIP_LINEAR,addressU=TEXTURE_ADDRESS_WRAP,addressV=TEXTURE_ADDRESS_WRAP,addressW=TEXTURE_ADDRESS_WRAP," \
    "mipLODBias=0,maxAnisotropy=1,comparisonFunc=COMPARISON_NEVER,borderColor=STATIC_BORDER_COLOR_TRANSPARENT_BLACK,minLOD=0,maxLOD=12)"

cbuffer Settings : register(b0)
{
    uint bounces, samples;
    uint picks;   
    uint budget;  
    uint leftOut; 
    uint second;  
    float reach;  
    uint tune;
};
#define TWO_SCENES (second & 1u)
#define WINDOWS_NIGHT (second >> 1)  

#define MISTY (tune & 1u)        
#define HALF_OF_THEM (tune & 2u) 
#define EARLY (tune & 4u)        
#define SHOWN (tune & 8u)        
#define SHOWS_LIGHT (tune & 0x8000u) 
#define OWN (tune & 16u)         
#define AGED (tune & 32u)        
#define JUMPED (tune & 0x4000u)  

#define SIGNS (tune & 64u)            
#define GLOSSY (tune & 128u)          
#define TRIES(n) (((samples >> 17) & (n)) != 0u) 
#define SHADE (float((tune >> 8) & 31u) / 16.0)   
#define GLINTS (tune & 0x2000u)       
#define NARROW (float((tune >> 16) & 31u) / 16.0) 
#define THROUGH (tune & 0x1000000u)   
#define FINE (tune & 0x2000000u)      
#define TINTED (tune & 0x4000000u)    
#define COVER (tune & 0x200000u)      
#define AIRED (tune & 0x10000000u)    


#define ALIKE ((tune & 0x9000000u) == 0x9000000u)
#define RESTS (tune & 0x800000u)      
#define WET (tune & 0x40000000u)      
#define GLITTER (tune & 0x20000000u)  
#define PAINTED (tune & 0x80000000u)  

#define PATH_TURNS 2.0        
#define SHARED 2u             
#define CLAMP_MAX 100.0       
#define NARROW_SKIN 0.55      
                              
#define DULL_LEAST 0.25       
#define ONE_FROM 0.5          
#define TWO_FROM 0.1          
#define LAMP_LEAST 0.004      
#define LAMP_GAP 0.35         
RWByteAddressBuffer worldBytes : register(u0);
ByteAddressBuffer seenBytes : register(t4); 




struct World
{
    uint Load(uint at) { return worldBytes.Load(min(at, OFF_END - 4u)); }
    uint2 Load2(uint at) { return worldBytes.Load2(min(at, OFF_END - 8u)); }
    uint3 Load3(uint at) { return worldBytes.Load3(min(at, OFF_END - 12u)); }
    uint4 Load4(uint at) { return worldBytes.Load4(min(at, OFF_END - 16u)); }
    void Store(uint at, uint v) { worldBytes.Store(min(at, OFF_END - 4u), v); }
    void Store2(uint at, uint2 v) { worldBytes.Store2(min(at, OFF_END - 8u), v); }
    void Store3(uint at, uint3 v) { worldBytes.Store3(min(at, OFF_END - 12u), v); }
    void Store4(uint at, uint4 v) { worldBytes.Store4(min(at, OFF_END - 16u), v); }
    void InterlockedAdd(uint at, uint v) { worldBytes.InterlockedAdd(min(at, OFF_END - 4u), v); }
    void InterlockedAdd(uint at, uint v, out uint was) { worldBytes.InterlockedAdd(min(at, OFF_END - 4u), v, was); }
    void InterlockedOr(uint at, uint v) { worldBytes.InterlockedOr(min(at, OFF_END - 4u), v); }
    void InterlockedOr(uint at, uint v, out uint was) { worldBytes.InterlockedOr(min(at, OFF_END - 4u), v, was); }
    void InterlockedMin(uint at, uint v) { worldBytes.InterlockedMin(min(at, OFF_END - 4u), v); }
    void InterlockedMax(uint at, uint v, out uint was) { worldBytes.InterlockedMax(min(at, OFF_END - 4u), v, was); }
    void InterlockedCompareExchange(uint at, uint if_, uint v, out uint was) { worldBytes.InterlockedCompareExchange(min(at, OFF_END - 4u), if_, v, was); }
};
static World world;
struct Seen
{
    uint Load(uint at) { return seenBytes.Load(min(at, OFF_END - 4u)); }
    uint2 Load2(uint at) { return seenBytes.Load2(min(at, OFF_END - 8u)); }
    uint3 Load3(uint at) { return seenBytes.Load3(min(at, OFF_END - 12u)); }
    uint4 Load4(uint at) { return seenBytes.Load4(min(at, OFF_END - 16u)); }
};
static Seen seen_;

bool pureAsked() { uint last = seen_.Load(OFF_PURE + 204u); return last != 0u && seen_.Load(0) - last < 2048u; }
bool purest(uint at, float v)
{
    uint was = 0xffffffffu;
    if (v > 0.0) world.InterlockedMax(OFF_PURE + at, asuint(v), was);
    return asuint(v) > was;
}







#define MIST_STAYS 0u 
#define MIST_MOVED 1u 
#define MIST_ANEW 2u  
struct MistCamera { float3 x, y, z, position; float exposure; float3 u, v, w; };
MistCamera mistSeen(float4 x, float3 y, float3 z, float3 position)
{
    MistCamera c;
    c.x = x.xyz; c.exposure = x.w; c.y = y; c.z = z; c.position = position;
    float3 yz = cross(c.y, c.z), zx = cross(c.z, c.x), xy = cross(c.x, c.y);
    float det = 1.0 / dot(c.x, yz);
    c.u = yz * det; c.v = zx * det; c.w = xy * det;
    return c;
}
MistCamera mistFrom(uint a) { return mistSeen(asfloat(world.Load4(a)), asfloat(world.Load3(a + 16u)), asfloat(world.Load3(a + 32u)), asfloat(world.Load3(a + 48u))); }
uint mistCameraAt(uint side) { return OFF_MIST + 64u + (side & 1u) * 64u; }
#define MIST_THEIRS (OFF_MIST + 192u) 
MistCamera mistPictures(uint tick) { return mistFrom(OFF_CAM + (tick & 1u) * 96u); }
float3 mistWay(MistCamera c, float2 uv) { return c.x * (uv.x * 2.0 - 1.0) + c.y * (1.0 - 2.0 * uv.y) + c.z; }

float3 mistPlace(MistCamera c, float3 p)
{
    float deep = dot(p, c.w);
    if (!(deep > 0.05)) return float3(0.0, 0.0, -1.0);
    return float3((float2(dot(p, c.u), -dot(p, c.v)) / deep * 0.5 + 0.5) * float2(MIST_X, MIST_Y), mistSlice(deep));
}

uint mistPack(float3 rgb, float by)
{
    float3 c = min(max(rgb, 0.0), 65000.0);
    float m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    c = max(c + (by - 0.5) * exp2(floor(log2(m)) - 8.0), 0.0);
    m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    uint e = (asuint(m) + 125845504u) & 2139095040u;
    float b = asfloat(e);
    return ((e << 4) + 268435456u) | (asuint(b + c.z) & 511u) << 18 | ((asuint(b + c.y) & 511u) << 9) | (asuint(b + c.x) & 511u);
}
float3 mistUnpack(uint v)
{
    float s = exp2(float(v >> 27) - 24.0);
    return float3(v & 511u, (v >> 9) & 511u, (v >> 18) & 511u) * s;
}


struct MistLight { float3 glows, lamps, blocked; float age; };

#define MIST_UNDER 0.6
#define MIST_LEFT(v) ((v) * ((1.0 + MIST_UNDER) / 255.0) - MIST_UNDER)
MistLight mistOf(uint3 v)
{
    MistLight m;
    m.age = float(v.z >> 24);
    m.glows = mistUnpack(v.x); m.lamps = mistUnpack(v.y);
    m.blocked = m.lamps * (1.0 - MIST_LEFT(float3(v.z & 255u, (v.z >> 8) & 255u, (v.z >> 16) & 255u)));
    return m;
}
uint3 mistKeep(MistLight m, float by)
{
    uint3 left = uint3(saturate((1.0 + MIST_UNDER - m.blocked / max(m.lamps, 1e-12)) / (1.0 + MIST_UNDER)) * 255.0 + by);
    left = min(left, 255u);
    return uint3(mistPack(m.glows, by), mistPack(m.lamps, by), left.x | left.y << 8 | left.z << 16 | uint(clamp(m.age, 0.0, 255.0)) << 24);
}

MistLight mistAt(uint side, float3 at)
{
    MistLight o = (MistLight)0;
    int3 base = int3(floor(at - 0.5));
    float3 f = at - 0.5 - float3(base);
    float total = 0.0;
    [loop] for (uint i = 0u; i < 8u; i++)
    {
        uint3 k = uint3(i & 1u, (i >> 1) & 1u, i >> 2);
        float3 part = lerp(1.0 - f, f, float3(k));
        float w = part.x * part.y * part.z;
        if (!(w > 1e-3)) continue;
        uint3 v = seen_.Load3(mistCell(uint3(clamp(base + int3(k), 0, int3(MIST_X, MIST_Y, MIST_Z) - 1)), side));
        if (!(v.z >> 24)) continue;
        MistLight m = mistOf(v);
        o.glows += m.glows * w; o.lamps += m.lamps * w; o.blocked += m.blocked * w; o.age += m.age * w; total += w;
    }
    if (!(total > 0.0)) return o;
    total = 1.0 / total;
    o.glows *= total; o.lamps *= total; o.blocked *= total; o.age *= total;
    return o;
}







bool airThere(uint tick)
{
    uint2 said = seen_.Load2(OFF_THEIRS);
    return said.y == 1u && tick - said.x <= 8u;
}


void airWay(float3 at, float3 d, float away, bool up, out float3 left, out float3 own)
{
    left = 1.0; own = 0.0;
    float4 ends = asfloat(seen_.Load4(OFF_THEIRS + 16u)), ball = asfloat(seen_.Load4(OFF_THEIRS + 32u));
    float3 sun = asfloat(seen_.Load3(OFF_THEIRS + 80u));
    float far = up ? ball.z : away;
    
    float3 v = float3(at.xy - ball.xy, at.z + ends.z);
    float round_ = dot(v.xy, v.xy), h = at.z + round_ / (length(v) + v.z), b = dot(v, d), c = h * (h + 2.0 * ends.z);
    float2 over = float2(h - ends.x, h - ends.y) * (h + ends.xy + 2.0 * ends.z), root = b * b - over;
    root = float2(root.x > 0.0 ? sqrt(root.x) : 0.0, root.y > 0.0 ? sqrt(root.y) : 0.0);
    float2 leaves = b > 0.0 ? -over / max(b + root, 1e-6) : root - b; 
    if (up && d.z < 0.0) far = max((ball.w - at.z) / d.z, 1e-4);
    if (b * b < over.y) leaves.y = 0.0;
    float end = min(leaves.x, far);
    if (h >= ends.x || !(end > 0.0)) return;
    float first = min(ends.w, min(end, max(leaves.y, 0.0))), faces = clamp(dot(d, sun), -1.0, 1.0);
    float2 long_ = float2(min(max(first / max(1.0, round(0.005 * first)), 1e-6), max(first, 0.01)), min(end - 200.0, max(first - 200.0, 0.01)));
    float2 mid = min(float2(0.0, 200.0) + 0.5 * long_, first);
    [unroll] for (uint i = 0u; i < 2u; i++)
    {
        if (!(long_[i] > 0.0)) break;
        float away2 = c + mid[i] * (2.0 * b + mid[i]), its = away2 / (sqrt(max(away2 + ends.z * ends.z, 0.0)) + ends.z);
        float place = sqrt(saturate(its / ends.x)) * float(THEIR_HEIGHTS - 1u), part = min(floor(place), float(THEIR_HEIGHTS - 2u));
        uint row = OFF_THEIRS + 256u + (i * THEIR_HEIGHTS + uint(part)) * 48u;
        float4 takes = lerp(asfloat(seen_.Load4(row)), asfloat(seen_.Load4(row + 48u)), place - part);
        float3 bySun = lerp(asfloat(seen_.Load3(row + 16u)), asfloat(seen_.Load3(row + 64u)), place - part);
        float3 byAll = lerp(asfloat(seen_.Load3(row + 32u)), asfloat(seen_.Load3(row + 80u)), place - part);
        float g = takes.w, wide = max(1.0 + g * g - 2.0 * g * faces, 1e-4);
        float3 lets = exp(-long_[i] * takes.rgb);
        own += left * (1.0 - lets) * (bySun * (0.0795775 * (1.0 - g * g) / (wide * sqrt(wide))) + byAll) / max(takes.rgb, 1e-6);
        left *= lets;
    }
    if (!all(isfinite(left + own))) { left = 1.0; own = 0.0; }
}

ByteAddressBuffer instances : register(t5);
ByteAddressBuffer triangles : register(t6);
RWByteAddressBuffer dump : register(u3);
ByteAddressBuffer instances1 : register(t7);
RaytracingAccelerationStructure scene : register(t0);  
RaytracingAccelerationStructure scene1 : register(t2); 
RaytracingAccelerationStructure ofLamps : register(t3); 
ByteAddressBuffer kinds : register(t1); 
SamplerState wrapLinear : register(s0);

static float gLevel; 
static uint gTick, gRecordView, gRecordShift;
static uint2 gFull;
static Camera gCam;
void materialHeader(uint4 lists, uint4 looks, uint listed);




#define NOTHING 606782u  
#define NO_BYTES 606786u 
uint viewOf(uint handle) { return min(handle & 0x7ffffffu, NOTHING); }
uint kindOf(uint slot) { return kinds.Load(slot << 2) >> 8; }

#define IS_RECORDS 0u 
#define IS_CORNERS 1u 
#define IS_VERTICES 2u
#define IS_NORMALS 3u
#define IS_CUT 4u     
#define IS_COLOUR 5u  
#define IS_ROW 6u
#define IS_LAMP 7u    
#define IS_LIST 8u    
static uint gAmiss = 0u; 
static uint gWrong = 0u; 
static uint gReads = 16u, gAmissOf = 0u; 
bool looked(bool so, uint slot, uint as)
{
    
    
    bool bad = and(!so, slot >= 16u);
    gAmiss = select(bad, slot, gAmiss); gAmissOf |= select(bad, gReads, 0u);
    gWrong = select(and(bad, slot < NOTHING), slot | as << 24, gWrong);
    return so;
}
void tellWrong()
{
    [branch] if (gWrong != 0u)
    {
        uint times, at = OFF_WRONG + (gWrong >> 24) * 8u, slot = gWrong & 0xffffffu;
        world.InterlockedAdd(at, 1u, times);
        world.Store(at + 4u, slot | kindOf(slot) << 24);
    }
}

uint2 bytesBy(uint slot, uint k, uint as) 
{
    bool so = looked((k >> 8) == 1u, slot, as);
    return uint2(select(so, slot, NO_BYTES), select(so, k & 255u, 0u));
}
uint2 bytesOf(uint handle, uint as) { uint slot = viewOf(handle); return bytesBy(slot, kinds.Load(slot << 2), as); }
bool flatBy(uint slot, uint k, uint as) { return looked(or(k == 4u, k == 5u), slot, as); }
bool isFlat(uint slot, uint as) { return flatBy(slot, kindOf(slot), as); }
uint flatOf(uint handle, uint as) { uint slot = viewOf(handle); return isFlat(slot, as) ? slot : NOTHING; }
bool isRound(uint slot, uint as) { uint k = kindOf(slot); return looked(k == 9u || k == 10u, slot, as); }
bool rowBy(uint slot, uint k, uint as) { return looked(and(k >= 2u, k <= 5u), slot, as); }
bool isRow(uint slot, uint as) { return rowBy(slot, kindOf(slot), as); }



bool stands(uint slot, uint since)
{
    uint k = kindOf(min(slot, NOTHING));
    bool good = select(slot > 606783u, gTick - since <= 2u && !AGED, or(slot > NOTHING, k == 1u));
    looked(or(good, slot > NOTHING), slot, IS_RECORDS);
    return good;
}

bool4 stand4(uint4 slots, uint since)
{
    uint4 at = min(slots, NOTHING) << 2;
    uint4 k = uint4(kinds.Load(at.x), kinds.Load(at.y), kinds.Load(at.z), kinds.Load(at.w)) >> 8;
    bool4 good = select(slots > 606783u, (bool4)(gTick - since <= 2u && !AGED), or(slots > NOTHING, k == 1u));
    [unroll] for (uint i = 0u; i < 4u; i++) looked(or(good[i], slots[i] > NOTHING), slots[i], IS_RECORDS);
    return good;
}

Camera seenFrom(uint a)
{
    uint4 v0 = seen_.Load4(a), v1 = seen_.Load4(a + 16), v2 = seen_.Load4(a + 32), v3 = seen_.Load4(a + 48);
    Camera c;
    c.x = asfloat(v0.xyz); c.exposure = asfloat(v0.w);
    c.y = asfloat(v1.xyz); c.z = asfloat(v2.xyz); c.position = asfloat(v3.xyz);
    return c;
}
Camera camera(uint parity) { return seenFrom(OFF_CAM + (parity & 1u) * 96u); }
Camera eitherOf(bool first, Camera a, Camera b)
{
    Camera c;
    c.x = select(first, a.x, b.x); c.y = select(first, a.y, b.y); c.z = select(first, a.z, b.z);
    c.position = select(first, a.position, b.position); c.exposure = select(first, a.exposure, b.exposure);
    return c;
}
static Camera gOld; 
static float gReach; 


void sunsRecords()
{
    if (seen_.Load(OFF_SILH + 16u) != gTick) return;
    uint2 r = seen_.Load2(776);
    gRecordView = r.x; gRecordShift = r.y;
}


void header()
{
    uint4 first = seen_.Load4(0);
    uint2 full = seen_.Load2(16);
    uint3 r = seen_.Load3(32);
    uint4 lists = seen_.Load4(944), looks = seen_.Load4(960);
    uint listed = seen_.Load(976);
    float level = asfloat(seen_.Load(124));
    Camera even_ = camera(0u), odd = camera(1u);
    gTick = first.x; gReach = asfloat(first.z);
    gFull = full;
    gLevel = select(level > 1e-6, level, 0.05);
    bool turn = (gTick & 1u) != 0u;
    gCam = eitherOf(turn, odd, even_); gOld = eitherOf(turn, even_, odd);
    uint k = kinds.Load(min(r.x, NOTHING) << 2) >> 8;
    materialHeader(lists, looks, listed);
    bool there = select(r.x > 606783u, gTick - r.z <= 2u && !AGED, or(r.x > NOTHING, k == 1u));
    looked(or(there, r.x > NOTHING), r.x, IS_RECORDS);
    gRecordView = select(there, r.x, NO_BYTES); gRecordShift = select(there, r.y, 0u);
    if (EARLY)
    {
#ifdef WATER
        gCam = seenFrom(OFF_WATER + 32u);
#else
        gCam = seenFrom(OFF_GLASS + 32u);
#endif
        
        
        if (seen_.Load(40) != gTick) sunsRecords();
    }
}
float3 viewRay(uint2 full)
{
    float2 uv = (float2(full) + 0.5) / float2(gFull);
    return gCam.x * (uv.x * 2.0 - 1.0) + gCam.y * (1.0 - 2.0 * uv.y) + gCam.z;
}


uint hash32(uint x) { x ^= x >> 16; x *= 0x7feb352du; x ^= x >> 15; x *= 0x846ca68bu; return x ^ (x >> 16); }
static uint gSeed;
static uint gDimension;
float rnd()
{
    
    uint base = hash32(gSeed + gDimension * 0x9e3779b9u);
    gDimension++;
    uint v = base + (gTick & 1023u) * 0x9e3779b9u;
    if (gDimension > 4u) v = hash32(base ^ hash32(gTick * 0x2c1b3c6du + gDimension));
    return float(v >> 8) * (1.0 / 16777216.0);
}
float2 rnd2()
{
    uint a = hash32(gSeed + gDimension * 0x9e3779b9u);
    uint b = hash32(a ^ 0x5bd1e995u);
    gDimension += 2u;
    uint t = gTick & 4095u;
    return float2(a + t * 3242174889u, b + t * 2447445414u) * (1.0 / 4294967296.0);
}


uint hilbert(uint2 p)
{
    uint i = 0;
    p &= 63u;
    [unroll] for (uint s = 32u; s > 0u; s >>= 1)
    {
        uint rx = (p.x & s) ? 1u : 0u, ry = (p.y & s) ? 1u : 0u;
        i += s * s * ((3u * rx) ^ ry);
        if (ry == 0u)
        {
            if (rx == 1u) p = 63u - p;
            p = p.yx;
        }
    }
    return i;
}
float2 evenly(uint2 p, uint t, uint2 shift = 0u)
{
    uint i = hilbert(p) + 288u * (t & 1023u);
    return float2(i * 3242174889u + shift.x, i * 2447445414u + shift.y) * (1.0 / 4294967296.0);
}
float3 cosineSample(float3 n, float2 u)
{
    float phi = 6.28318530718 * u.y, r = sqrt(u.x);
    float s = n.z >= 0.0 ? 1.0 : -1.0;
    float a = -1.0 / (s + n.z), b = n.x * n.y * a;
    float3 t = float3(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    float3 k = float3(b, s + n.y * n.y * a, -n.y);
    return normalize(t * (r * cos(phi)) + k * (r * sin(phi)) + n * sqrt(max(0.0, 1.0 - u.x)));
}

void frame(float3 n, out float3 t, out float3 k)
{
    float s = n.z >= 0.0 ? 1.0 : -1.0, a = -1.0 / (s + n.z), b = n.x * n.y * a;
    t = float3(1.0 + s * n.x * n.x * a, s * b, -s * n.x);
    k = float3(b, s + n.y * n.y * a, -n.y);
}


uint recordWord(uint record, uint at)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[gRecordView];
    return b.Load(record + at + gRecordShift);
}
uint4 recordWord4(uint record, uint at)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[gRecordView];
    return b.Load4(record + at + gRecordShift);
}

struct Thing
{
    uint4 head;  
    uint verts;  
    uint4 its;   
    float4 xform;
    float least; 
};
Thing thingOf(uint record)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[gRecordView];
    uint at = record + gRecordShift;
    Thing t;
    t.head = b.Load4(at); t.verts = b.Load(at + 16u); t.its = b.Load4(at + 52u); t.xform = asfloat(b.Load4(at + 68u)); t.least = asfloat(b.Load(at + 84u));
    return t;
}



#define TEXELS 12u 
uint3 cornersBy(uint4 head, uint prim, uint kind) 
{
    uint plain = viewOf(head.w);
    if ((kind >> 8) == TEXELS)
    {
        Buffer<uint> list = ResourceDescriptorHeap[NonUniformResourceIndex(plain)];
        uint3 w = uint3(list.Load(3u * prim), list.Load(3u * prim + 1u), list.Load(3u * prim + 2u));
        return (head.y & 64u) ? w.zyx : w;
    }
    uint2 view = bytesBy(plain, kind, IS_CORNERS);
    uint slot = view.x, s = view.y;
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    uint2 h = b.Load2(s);
    uint base = ((h.x << 4) & 0x1ffff0u) | 12u;
    uint t = b.Load(s + base + prim * 4u);
    uint2 m = b.Load2(s + 12u + (32752u & (t >> 17)));
    uint ib = (base + (h.y << 2)) + ((((m.x << 2) & 65536u) | (m.y & 65535u)) << 1);
    uint3 at = ib + uint3(254u & (t << 1), 254u & (t >> 6), 254u & (t >> 13));
    uint3 v;
    [unroll] for (uint k = 0; k < 3; k++)
    {
        uint w = b.Load((at[k] & 0x7ffffffcu) + s);
        v[k] = (at[k] & 2u) ? w >> 16 : w & 65535u;
    }
    return (head.y & 64u) ? v.zyx : v;
}
uint3 corners(uint4 head, uint prim) { return cornersBy(head, prim, kinds.Load(viewOf(head.w) << 2)); }

uint2 formOf(uint2 view, uint which)
{
    ByteAddressBuffer buf = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
    return uint2(buf.Load(which + view.y), buf.Load(124u + view.y));
}
void pairsBy(uint2 view, uint2 said, uint3 v, out float2 a, out float2 b, out float2 c)
{
    ByteAddressBuffer buf = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
    uint3 at = ((said.x >> 3) & 60u) * v + ((said.x >> 7) & 0x1fffffcu) + view.y;
    uint2 x = buf.Load2(at.x), y = buf.Load2(at.y), z = buf.Load2(at.z);
    
    bool floats = (said.x & 15u) == 2u;
    float scale = asfloat(said.y);
    int3 q = int3(x.x, y.x, z.x);
    a = select(floats, asfloat(x), max(float2((q.x << 16) >> 16, q.x >> 16) / 32767.0, -1.0) * scale);
    b = select(floats, asfloat(y), max(float2((q.y << 16) >> 16, q.y >> 16) / 32767.0, -1.0) * scale);
    c = select(floats, asfloat(z), max(float2((q.z << 16) >> 16, q.z >> 16) / 32767.0, -1.0) * scale);
}



float madeBy(uint2 view, uint3 v)
{
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
    uint s = view.y, w = b.Load(s), form = w & 31u;
    float3 far_ = asfloat(b.Load3(112u + s));
    uint3 at = ((w >> 3) & 60u) * v + ((w >> 7) & 0x1fffffcu) + s;
    float3 e, f;
    if (form == 3u)
    {
        float3 p = asfloat(b.Load3(at.x));
        e = asfloat(b.Load3(at.y)) - p; f = asfloat(b.Load3(at.z)) - p;
    }
    else if (form == 2u)
    {
        uint2 p = b.Load2(at.x), q = b.Load2(at.y), r = b.Load2(at.z);
        int3 o = int3(p.x >> 8, (p.x & 255u) | ((p.y & 65535u) << 8), p.y >> 16);
        e = float3(int3(q.x >> 8, (q.x & 255u) | ((q.y & 65535u) << 8), q.y >> 16) - o) * far_;
        f = float3(int3(r.x >> 8, (r.x & 255u) | ((r.y & 65535u) << 8), r.y >> 16) - o) * far_;
    }
    else return 0.0;
    float area = length(cross(e, f));
    return isfinite(area) ? area : 0.0;
}
float madeArea(uint slot, uint3 v) { return madeBy(bytesOf(slot, IS_VERTICES), v); }


bool cutOut(Thing t) { return (t.head.x & 256u) && ((t.head.x & 7u) == 0u || (t.head.x & 7u) == 2u) && t.least > 0.0; }

#define SEE_THROUGH (4096u | 2048u | 245760u | 512u)


#define PANES 245760u
bool isPane(uint head) { return TINTED && (head & PANES) && !(head & (SEE_THROUGH & ~PANES)); }
static bool gPane = false;
struct Way { float3 o, d; float tmin, tmax; uint sees; };
static Way gWay;


float2 onPicture(Thing t, uint prim, float2 bary, out uint picture)
{
    uint list = viewOf(t.head.w), verts = viewOf(t.verts), cut = viewOf(t.its.x);
    uint listed = kinds.Load(list << 2), stood = kinds.Load(verts << 2), shown = kinds.Load(cut << 2) >> 8;
    picture = select(looked(or(shown == 4u, shown == 5u), cut, IS_CUT), cut, NOTHING);
    uint2 view = bytesBy(verts, stood, IS_VERTICES), said = formOf(view, 12u);
    float2 a, b, c;
    pairsBy(view, said, cornersBy(t.head, prim, listed), a, b, c);
    return a + (b - a) * bary.x + (c - a) * bary.y;
}

bool filled(Thing t, uint prim, float2 bary, bool leaf, float level, float least)
{
    uint picture;
    float2 uv = onPicture(t, prim, bary, picture);
    uv = select(leaf, uv * t.xform.xy + t.xform.zw, uv);
    Texture2D<float4> its = ResourceDescriptorHeap[NonUniformResourceIndex(picture)];
    return or(its.SampleLevel(wrapLinear, uv, level).w >= least, and(!leaf, !all(isfinite(uv))));
}
bool holeless(Thing t, uint prim, float2 bary) { return viewOf(t.its.x) == 0u || filled(t, prim, bary, false, 1.0, max(t.least, 0.1)); }

bool solidBy(Thing t, uint prim, float2 bary)
{
    if (t.head.x & SEE_THROUGH) { gPane = gPane || isPane(t.head.x); return false; }
    bool leaf = (t.head.x & 7u) == 3u, none = viewOf(t.its.x) == 0u;
    if (!leaf && (none || !cutOut(t))) return true;
    
    if (none) return (hash32(prim * 0x9e3779b1u ^ uint(bary.x * 48.0) * 0x85ebca77u ^ uint(bary.y * 48.0) * 0xc2b2ae3du) & 255u) < 140u;
    return filled(t, prim, bary, leaf, 1.0, leaf ? 0.1 : max(t.least, 0.1));
}
bool solid(uint record, uint prim, float2 bary) { return solidBy(thingOf(record), prim, bary); }
struct Hit
{
    uint kind;      
    float t;
    float3 position, normal;
    uint record, prim, instance;
    float2 bary;
    float stretch;   
    bool shaped;     
};




#if __SHADER_TARGET_MINOR >= 9
#define QUERY(flags) RayQuery<(flags) | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES, RAYQUERY_FLAG_ALLOW_OPACITY_MICROMAPS>
#else
#define QUERY(flags) RayQuery<(flags) | RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES>
#endif
#define WALK(q, limit) WALKS(q, limit, solid(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics()))
#define WALKS(q, limit, stops) \
    { uint n = 0; while (q.Proceed()) { \
        if (++n > limit) { q.Abort(); break; } \
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE) { \
            uint r = ((q.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CandidateGeometryIndex()) * 116u; \
            if (stops) q.CommitNonOpaqueTriangleHit(); } } }

static float3x3 gTurned; 




#define LIGHT_SEES 218u
#define MIRROR_SEES 0xD5u
static uint gSees = LIGHT_SEES;
Hit intersect1(uint which, float3 o, float3 d, float tmin, float tmax)
{
    Hit h = (Hit)0;
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES) q;
    if (which) q.TraceRayInline(scene1, RAY_FLAG_NONE, gSees, r);
    else q.TraceRayInline(scene, RAY_FLAG_NONE, gSees, r);
    WALK(q, 96u)
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return h;
    h.kind = 1;
    h.t = q.CommittedRayT();
    h.position = o + d * h.t;
    h.normal = -d;
    h.bary = q.CommittedTriangleBarycentrics();
    h.prim = q.CommittedPrimitiveIndex();
    h.instance = q.CommittedInstanceID();
    uint g = q.CommittedGeometryIndex();
    h.record = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + g) * 116u;
    uint off = which ? instances1.Load(4u * q.CommittedInstanceIndex()) : instances.Load(4u * q.CommittedInstanceIndex());
    if (off == 0xffffffffu) return h;
    uint count = triangles.Load(off);
    uint2 bounds = triangles.Load2(off + 4u * (g + 1u));
    if (g >= count || bounds.y <= bounds.x || h.prim >= bounds.y - bounds.x) return h;
    
    
    uint facing = triangles.Load(off + 4u * (count + 2u) + 4u * (bounds.x + h.prim));
    if (facing == 0x80008000u) return h;
    float3 made = octDecode(float2(int2(facing << 16, facing) >> 16) * (0.5 / 32767.0) + 0.5);
    float3x3 m = (float3x3)q.CommittedObjectToWorld3x4();
    gTurned = m;
    float3 n = float3(dot(cross(m[1], m[2]), made), dot(cross(m[2], m[0]), made), dot(cross(m[0], m[1]), made));
    float l = length(n);
    if (!(l > 1e-12) || !isfinite(l)) return h;
    n /= l;
    h.normal = dot(n, d) > 0.0 ? -n : n;
    h.stretch = l;
    h.shaped = true;
    return h;
}




float nearReach() { return gReach; }
bool isNear(float3 o) { float r = nearReach(); return TWO_SCENES && (!(r > 0.0) || dot(o, o) <= r * r); }
float farFrom(float3 o, float3 d, float tmin)
{
    float r = nearReach(), along = dot(o, d), left = r * r - dot(o, o);
    return TWO_SCENES && r > 0.0 && left > 0.0 ? max(tmin, sqrt(along * along + left) - along) : tmin;
}
Hit intersect(float3 o, float3 d, float tmin, float tmax)
{
    Hit h = (Hit)0;
    if (isNear(o)) h = intersect1(1u, o, d, tmin, tmax);
    float from = farFrom(o, d, tmin), to = h.kind ? h.t : tmax;
    if (from < to)
    {
        Hit g = intersect1(0u, o, d, from, to);
        if (g.kind) return g;
    }
    return h;
}



float3 cornerNormal(uint w, uint rule)
{
    if (rule == 0u) return float3(w & 1023u, (w >> 10) & 1023u, (w >> 20) & 1023u) * (2.0 / 1023.0) - 1.0;
    if (rule == 1u || int(w) < 0) return octDecode(float2(w & 1023u, (w >> 10) & 1023u) * (2.0 / 1023.0) - 1.0);
    return octDecode(float2(w & 255u, (w >> 8) & 255u) * (2.0 / 255.0) - 1.0);
}


#define ROUND_MOST 0.8
static float gRoundWas = 1.0; 
float3 rounded(Hit h, float3 d)
{
    uint4 place = recordWord4(h.record, 28), head = recordWord4(h.record, 0); 
    uint2 form = recordWord4(h.record, 44).xy;
    uint apart = recordWord(h.record, 20) & 0x7ffffffu, slot = viewOf(recordWord(h.record, 16));
    bool own = form.y == 0u && apart != 0u;
    if (!h.shaped || (own ? place.y : place.w) == 0u || (!own && form.y == 0u && form.x == 1u)) return h.normal;
    uint rule = form.y != 0u ? 0u : (own ? (form.x == 2u ? 2u : 1u) : (form.x == 0u ? 0u : 2u));
    uint from = own ? viewOf(apart) : slot, stood = kinds.Load(from << 2), listed = kinds.Load(viewOf(head.w) << 2);
    uint3 v = cornersBy(head, h.prim, listed), w;
    if (own)
    {
        if (!looked((stood >> 8) == 12u, from, IS_NORMALS)) return h.normal;
        Buffer<uint> b = ResourceDescriptorHeap[NonUniformResourceIndex(apart)];
        w = uint3(b[(place.x + v.x) * place.y], b[(place.x + v.y) * place.y], b[(place.x + v.z) * place.y]);
    }
    else
    {
        uint2 view = bytesBy(from, stood, IS_VERTICES);
        ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
        uint3 at = place.z + v * place.w + view.y;
        w = uint3(b.Load(at.x), b.Load(at.y), b.Load(at.z));
    }
    float3 a = mul(gTurned, cornerNormal(w.x, rule)), b_ = mul(gTurned, cornerNormal(w.y, rule)), c = mul(gTurned, cornerNormal(w.z, rule));
    float3 n = a * (1.0 - h.bary.x - h.bary.y) + b_ * h.bary.x + c * h.bary.y;
    float l = dot(n, n);
    if (!(l > 1e-8) || !isfinite(l)) return h.normal;
    n *= rsqrt(l);
    if (dot(n, h.normal) < 0.0) n = -n;
    
    if (!(dot(n, h.normal) > 0.5 && dot(n, d) < -0.01)) return h.normal;
    gRoundWas = dot(n, h.normal);
    float3 off = abs(float3(dot(a, h.normal), dot(b_, h.normal), dot(c, h.normal))), long_ = float3(length(a), length(b_), length(c));
    return all(off >= ROUND_MOST * long_) ? n : h.normal;
}

Hit beyond(float3 o, float3 d, float tmin, float tmax)
{
    Hit h;
    gPane = false;
    gWay.o = o; gWay.d = d; gWay.tmin = tmin; gWay.sees = gSees;
    [loop] for (uint i = 0; i < 4u; i++)
    {
        h = intersect(o, d, tmin, tmax);
        if (!h.kind || i == 3u) break;
        Thing t = thingOf(h.record);
        if (!cutOut(t) || holeless(t, h.prim, h.bary)) break;
        tmin = h.t + 0.002;
    }
    gWay.tmax = h.kind ? h.t : tmax;
    return h;
}


static float gSkip = 0.0;



#define SHELL 0.4
bool fromBehind(bool front, uint record) { return !front && (recordWord(record, 0) & 7u) == 0u; }
bool inShell(bool front, float t, uint record) { return t < SHELL && fromBehind(front, record); }








#define SUN_SEES 0xA0u
#define LAMP_SEES 0xC0u
float silhouette(uint instance, float3 p);
bool pictures() { uint4 v = seen_.Load4(OFF_SILH); uint when = seen_.Load(OFF_SILH + 16u); return v.x != 0u && v.z != 0u && gTick - when <= 2u && !AGED; }
bool stops(uint record, uint prim, float2 bary, uint instance, float3 p)
{
    Thing t = thingOf(record);
    if (!(t.head.y & 32u)) return solidBy(t, prim, bary);
    float s = silhouette(instance, p);
    return s >= 0.0 && s >= t.least;
}
#define WALK_CLEAR(q) WALKS(q, 48u, stops(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT()))
#define BLOCKER(q) (((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u)
bool clear1(uint which, uint sees, float3 o, float3 d, float tmin, float tmax)
{
    RayDesc w = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH) q;
    
    
    if (which) q.TraceRayInline(scene1, RAY_FLAG_NONE, sees, w);
    else q.TraceRayInline(scene, RAY_FLAG_CULL_BACK_FACING_TRIANGLES, sees, w);
    WALK_CLEAR(q)
    if (q.CommittedStatus() == COMMITTED_NOTHING) return true;
    
    
    
    if (!which || !fromBehind(q.CommittedTriangleFrontFace(), BLOCKER(q))) return false;
    q.TraceRayInline(scene1, RAY_FLAG_CULL_BACK_FACING_TRIANGLES, sees, w);
    WALK_CLEAR(q)
    return q.CommittedStatus() == COMMITTED_NOTHING;
}





#define OWN_REACH 30.0
#define OWN_FROM 0.03
bool clearOfOwn(float3 o, float3 d, float tmin, float tmax, uint which = RAY_FLAG_NONE)
{
    float along = dot(o, d), left = OWN_REACH * OWN_REACH - dot(o, o);
    RayDesc w = { o, tmin, d, min(tmax, sqrt(along * along + max(left, 0.0)) - along) };
    if (!OWN || !(left > 0.0) || !(w.TMin < w.TMax)) return true;
    QUERY(RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH) q;
    q.TraceRayInline(ofLamps, which, LAMP_SEES, w);
    
    WALKS(q, 48u, !(q.CandidateInstanceContributionToHitGroupIndex() & 0xFFC000u)
        && stops(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT()))
    return q.CommittedStatus() == COMMITTED_NOTHING;
}
bool clear(float3 o, float3 d, float tmax, uint sees = LAMP_SEES)
{
    float tmin = min(gSkip, 0.5 * tmax), from = farFrom(o, d, tmin);
    gPane = false;
    gWay.o = o; gWay.d = d; gWay.tmin = tmin; gWay.tmax = tmax; gWay.sees = sees;
    return (!isNear(o) || clear1(1u, sees, o, d, tmin, tmax)) && (from >= tmax || clear1(0u, sees, o, d, from, tmax));
}

bool clearToLamp(float3 o, float3 d, float tmax) { return clearOfOwn(o, d, OWN_FROM, tmax) && clear(o, d, tmax); }



#define FLAT 0.4        
#define FLAT_REACH 0.06 
#define SAME_FACE 0.7   
float pastItself(float3 o, float3 d, float3 n, float from)
{
    if (!isNear(o)) return from;
    uint sees = gSees;
    gSees = LAMP_SEES;
    [loop] for (uint i = 0u; i < 4u && from < FLAT_REACH; i++)
    {
        Hit h = intersect1(1u, o, d, from, FLAT_REACH);
        if (h.kind && !(h.shaped && dot(h.normal, n) > SAME_FACE)) { from = -1.0; break; }
        from = h.kind ? h.t + 0.001 : FLAT_REACH;
    }
    gSees = sees;
    return from < 0.0 ? from : max(from, FLAT_REACH);
}




#define OWN_ABOVE 0.02
bool seesLamp(float3 o, float3 d, float3 n, float tmax, float skip, bool plain)
{
    plain = plain && skip < FLAT_REACH && tmax > 2.0 * FLAT_REACH && dot(d, n) < FLAT;
    if (!clearOfOwn(o, d, max(skip, OWN_FROM), tmax)) return false;
    if (plain && !clearOfOwn(o + n * OWN_ABOVE, d, 0.0, OWN_FROM + 0.01, RAY_FLAG_CULL_BACK_FACING_TRIANGLES)) return false;
    gSkip = plain ? pastItself(o, d, n, skip) : skip;
    bool sees = gSkip >= 0.0 && clear(o, d, tmax);
    gSkip = 0.0;
    return sees;
}

bool sunny(float3 o, float3 d) { return clear(o, d, reach, pictures() ? SUN_SEES : LAMP_SEES); }


#define SUN_DISC 0.0047


float sunDisc(float through)
{
    float2 wide = asfloat(seen_.Load2(928));
    return sqrt(SUN_DISC * SUN_DISC + max(wide.y - wide.x, 0.0) * saturate(1.0 - through));
}
float3 inSun(float3 s)
{
    float3 side = normalize(cross(abs(s.z) < 0.9 ? float3(0.0, 0.0, 1.0) : float3(1.0, 0.0, 0.0), s)), up = cross(s, side);
    float2 u = rnd2();
    float r = sunDisc(asfloat(seen_.Load(380))) * sqrt(u.x), a = 6.2831853 * u.y;
    return normalize(s + side * (r * cos(a)) + up * (r * sin(a)));
}
static bool gMirrored = false; 














static const uint RULES[256] = {
    0x00000000u, 0x00000009u, 0x00000011u, 0x0000010eu, 0x00190000u, 0x01060000u, 0x00210000u, 0x00000000u,
    0x00060000u, 0x00000000u, 0x00000380u, 0x00000106u, 0x004b0000u, 0x00040000u, 0x00000000u, 0x00290000u,
    0x00000000u, 0x00190031u, 0x00190002u, 0x00190006u, 0x00390000u, 0x0000000au, 0x00410000u, 0x00000000u,
    0x00000012u, 0x001a0026u, 0x00000000u, 0x00430106u, 0x00000000u, 0x00870000u, 0x01060000u, 0x00000000u,
    0x00000022u, 0x000f0000u, 0x00000049u, 0x00000000u, 0x00000000u, 0x00000051u, 0x00110000u, 0x00000059u,
    0x00610000u, 0x004b0069u, 0x01060000u, 0x00000000u, 0x01060000u, 0x00060000u, 0x00000000u, 0x00000106u,
    0x002a0000u, 0x00710032u, 0x0000004bu, 0x003a0000u, 0x00000079u, 0x00410000u, 0x00190000u, 0x00000009u,
    0x00000000u, 0x00000079u, 0x01060081u, 0x00000000u, 0x00060007u, 0x00610041u, 0x00890000u, 0x00000000u,
    0x00000000u, 0x00490033u, 0x00000089u, 0x01060026u, 0x00000042u, 0x0031011eu, 0x00000000u, 0x00d10000u,
    0x00000000u, 0x00000000u, 0x00000042u, 0x00000043u, 0x00000000u, 0x00590091u, 0x00000000u, 0x00000041u,
    0x00990000u, 0x00000000u, 0x0000010eu, 0x003100a1u, 0x00010000u, 0x00a90000u, 0x00000116u, 0x00000420u,
    0x00690051u, 0x004b004au, 0x00a90029u, 0x00000007u, 0x00b10000u, 0x00520000u, 0x00000000u, 0x00000106u,
    0x00000000u, 0x00430046u, 0x0062005au, 0x000000b9u, 0x00610000u, 0x00c50039u, 0x00000000u, 0x00190019u,
    0x0007006au, 0x000600b1u, 0x00c9005eu, 0x00a10106u, 0x00000043u, 0x00000000u, 0x0000004au, 0x00d10000u,
    0x00000000u, 0x00000001u, 0x00000106u, 0x00000072u, 0x00000019u, 0x00000000u, 0x00000089u, 0x00000041u,
    0x00000000u, 0x00000000u, 0x00d90056u, 0x00000380u, 0x00000000u, 0x004f0000u, 0x00000000u, 0x00000000u,
    0x00790000u, 0x00000029u, 0x00000106u, 0x00000019u, 0x00720000u, 0x00620106u, 0x00070000u, 0x000000a9u,
    0x00000000u, 0x0056007au, 0x00e10043u, 0x00420029u, 0x00070000u, 0x00000026u, 0x000000e9u, 0x00870000u,
    0x008200f1u, 0x00e10007u, 0x00310000u, 0x00b100f9u, 0x01060000u, 0x00060029u, 0x00610000u, 0x0000005eu,
    0x00000000u, 0x00000029u, 0x00000000u, 0x00000106u, 0x008a0101u, 0x00000000u, 0x00000106u, 0x00000026u,
    0x00920000u, 0x00000091u, 0x00020000u, 0x01090000u, 0x00000000u, 0x0011006au, 0x00420000u, 0x00000000u,
    0x00b10000u, 0x00000000u, 0x00000000u, 0x00010000u, 0x00110007u, 0x01110000u, 0x00990062u, 0x010e0000u,
    0x01190000u, 0x00000000u, 0x00000000u, 0x00520041u, 0x00000001u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
};
static const uint EDGES[64] = {
    0x000000u, 0x3c3bffu, 0x3c3b3au, 0x302e2du, 0x383736u, 0x282726u, 0x403e3du, 0x343231u,
    0x383635u, 0x2c2b2au, 0x343332u, 0x494847u, 0x282625u, 0x3d3c3bu, 0x2826ffu, 0x2c2928u,
    0x4c4b4au, 0x403d3cu, 0x41403fu, 0x292827u, 0x484645u, 0x444342u, 0x2c2affu, 0x302d2cu,
    0x080504u, 0x393837u, 0x4c4948u, 0x403f3eu, 0x2c2a29u, 0x605d5cu, 0x3836ffu, 0x343130u,
    0x3c3a39u, 0x383534u, 0x444140u, 0x454443u, 0x000000u, 0x000000u, 0x000000u, 0x000000u,
    0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u,
    0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u,
    0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u, 0x000000u,
};




static const uint MOVES[128] = {
    0x00030000u, 0x00000003u, 0x00000300u, 0x00000300u, 0x00000000u, 0x00000000u, 0x00000000u, 0x03000000u,
    0x43430000u, 0x03000300u, 0x00000c00u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000003u, 0x00030000u, 0x00030300u, 0x00030300u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x03000000u, 0x00000000u, 0x0300000au, 0x00030300u, 0x000a0000u, 0x00000003u, 0x03030000u, 0x00000a00u,
    0x03000000u, 0x00000003u, 0x0a000000u, 0x03000000u, 0x00000000u, 0x00000000u, 0x03030000u, 0x00030000u,
    0x00000300u, 0x40140000u, 0x03000000u, 0x00000000u, 0x00000303u, 0x00810303u, 0x00000300u, 0x00000000u,
    0x00000000u, 0x000c0000u, 0x00030300u, 0x03030000u, 0x00038100u, 0x0a000300u, 0x00000000u, 0x03000000u,
    0x00000000u, 0x00000000u, 0x00000043u, 0x00000003u, 0x00000000u, 0x00000a00u, 0x00000000u, 0x00000000u,
    0x00030a00u, 0x00030000u, 0x00000000u, 0x00038100u, 0x00000000u, 0x00030300u, 0x00000000u, 0x0000002cu,
    0x03000003u, 0x030a0c00u, 0x00030000u, 0x00000300u, 0x00030000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00430000u, 0x14000000u, 0x03000000u, 0x00000000u, 0x00000300u, 0x00000000u, 0x03000300u, 0x00000300u,
    0x00000c00u, 0x00030000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
};
uint ruleOf(uint number) { return (RULES[number >> 1] >> ((number & 1u) * 16u)) & 65535u; }






#define LAYER_ROW 11u
static const uint LAYERS[209] = {
    0x0f040501u, 0x00002b2au, 0x15140b04u, 0x21201e13u, 0x16452824u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0d040501u, 0x00002322u, 0x12110b04u, 0x1b1a1910u, 0x1340201cu, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x160b0c01u, 0x00002f2eu, 0x1c1a0b04u, 0x27262519u, 0x1d442c28u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0d040501u, 0x00002726u, 0x14120b03u, 0x1e1d1b11u, 0x153f2420u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x11060701u, 0x00002b2au, 0x18170f05u, 0x23222116u, 0x19452824u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x170d0e01u, 0x00002f2eu, 0x1c1b0b04u, 0x2524231au, 0x1d482c28u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0d040501u, 0x00002726u, 0x14120b04u, 0x1e1d1b11u, 0x15452420u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0f040503u, 0x00005b5au, 0x15141407u, 0x21201e13u, 0x16752824u, 0x2d2c0f15u, 0x3938362bu, 0x2e75403cu, 0x45440608u, 0x51504e43u, 0x46755854u,
    0x0d040501u, 0x00002322u, 0x12110b04u, 0x1b1a1910u, 0x133c201cu, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0f060701u, 0x00002726u, 0x16150f05u, 0x1f1e1d14u, 0x17402420u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0d040502u, 0x00003b3au, 0x14120f04u, 0x1e1d1b11u, 0x15542420u, 0x29280b10u, 0x33323027u, 0x2a543834u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0f040501u, 0x00002726u, 0x14130b04u, 0x1f1e1d12u, 0x15412420u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0d040501u, 0x00002322u, 0x12110c04u, 0x1b1a1910u, 0x133c201cu, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0d040503u, 0x00004f4eu, 0x14121407u, 0x1e1d1b11u, 0x15682420u, 0x29280f15u, 0x33323027u, 0x2a683834u, 0x3d3c0608u, 0x4746443bu, 0x3e684c48u,
    0x0f040502u, 0x00004342u, 0x15140f04u, 0x21201e13u, 0x165d2824u, 0x2d2c0b10u, 0x3938362bu, 0x2e5d403cu, 0x00000000u, 0x00000000u, 0x00000000u,
    0x140b0c01u, 0x00002f2eu, 0x1a190b03u, 0x24232118u, 0x1b462c28u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0d040502u, 0x00003736u, 0x12110f04u, 0x1b1a1910u, 0x1350201cu, 0x25240b10u, 0x2e2d2c23u, 0x26503430u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x170b0c02u, 0x00004342u, 0x1c1a0f04u, 0x25242319u, 0x1d5c2c28u, 0x31300b10u, 0x3a39382fu, 0x325c403cu, 0x00000000u, 0x00000000u, 0x00000000u,
    0x0d040501u, 0x00002726u, 0x14120b04u, 0x1e1d1b11u, 0x15402420u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
};



static const uint SHINES_AS[128] = {
    0x00000000u, 0x00000001u, 0x00000000u, 0x00000200u, 0x00000000u, 0x00000000u, 0x03000000u, 0x04000000u,
    0x06050000u, 0x07000000u, 0x00000000u, 0x00000800u, 0x00000000u, 0x00000000u, 0x09000000u, 0x00000000u,
    0x0a000000u, 0x0000000bu, 0x00000000u, 0x00000100u, 0x00010c00u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x0000000du, 0x000e0000u, 0x00060000u, 0x0000000fu, 0x04080010u, 0x00000000u,
    0x0b000000u, 0x00000011u, 0x12000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00130000u, 0x00000000u,
    0x00001400u, 0x00000000u, 0x00001500u, 0x00000000u, 0x00000116u, 0x0000120cu, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00070000u, 0x18001700u, 0x00000000u, 0x000b0000u, 0x00000200u, 0x00000000u, 0x00000000u,
    0x00190000u, 0x00000000u, 0x00000000u, 0x00080011u, 0x00000000u, 0x00001a00u, 0x0a000000u, 0x00000000u,
    0x00000600u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x001b0000u, 0x00001000u, 0x09000000u,
    0x0010001cu, 0x00001a00u, 0x00000000u, 0x00000c00u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x001d0000u, 0x1c000000u, 0x01000000u, 0x00000000u, 0x00000b00u, 0x00000000u, 0x00000000u, 0x00001400u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
    0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u, 0x00000000u,
};




static const uint FINISHES[32] = {
    0x00000000u, 0x001b0501u, 0x001a0501u, 0x00090003u, 0x00080401u, 0x00210401u, 0x000f0401u, 0x00100401u,
    0x00190401u, 0x000b0003u, 0x00ff0002u, 0x000c0401u, 0x00070401u, 0x000e0301u, 0x001e0501u, 0x002d0501u,
    0x00ff0101u, 0x001d0501u, 0x00230501u, 0x001f0501u, 0x000a0401u, 0x00170401u, 0x00ff0401u, 0x00070404u,
    0x00ff0001u, 0x001b0401u, 0x00220501u, 0x00090401u, 0x00180401u, 0x00200401u, 0x00000000u, 0x00000000u,
};

static const uint LAYERS_SHINE[38] = {
    0xffff0209u, 0xffff1102u, 0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffff0208u, 0xffff0f02u,
    0xffff020du, 0xffff1202u, 0xffff0209u, 0xffff180bu, 0xffff0209u, 0xffff0f02u, 0x05100212u, 0x41291102u,
    0xffffffffu, 0xffffffffu, 0xffff020du, 0xffff1002u, 0xff0c020du, 0xff250f02u, 0xffffffffu, 0xffffffffu,
    0xffff0209u, 0xffff0e02u, 0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffff0208u, 0xffff1609u,
    0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffffffffu, 0xffff0209u, 0xffff0f02u,
};

static uint4 gLists; 
static uint4 gLooks; 
static bool gKnown;
static uint gVb, gVs;
static uint3 gV;
static float3 gW3;
static float gArea, gFoot;
static bool gShaped;

static bool gVarnish = false; 
static float2 gFinish;        


static bool gAsks = false, gFinished = false;
static float gSheen;
#define NO_SHEEN 0xffffffffu

void unshone(uint number)
{
    uint kind = ruleOf(number & 511u) & 7u, at = OFF_GLOSS + 16u + ((number >> 5) & 15u) * 4u, bit = 1u << (number & 31u), old_;
    if (kind != 0u && kind != 6u && !(world.Load(at) & bit)) world.InterlockedOr(at, bit, old_);
}

static uint gListed; 
uint2 noted(uint at) { uint2 view = world.Load2(at); return stands(view.x, gListed) ? view : 0u; }
void materialHeader(uint4 lists, uint4 looks, uint listed) 
{
    gListed = listed;
    bool4 good = stand4(uint4(lists.xz, looks.xz), listed);
    gLists = select(good.xxyy, lists, 0u); gLooks = select(good.zzww, looks, 0u);
    gKnown = gListed != 0u && all(gLists.xz != 0u) && all(gLooks.xz != 0u);
}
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
uint3 paletteIndex(uint shift, uint form) 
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




float levelOf(float density, float foot, float mips)
{
    if (density > 0.0) return clamp(log2(max(density * foot, 1.0)), 0.0, max(mips - 1.0, 0.0));
    return clamp(log2(max(256.0 * foot, 1.0)), 0.0, max(mips - 5.0, 0.0));
}

bool named(uint slot)
{
    if (slot >= NOTHING && slot != 0x7ffffffu) { gAmiss = min(slot, 0xffffffu) | 0xff000000u; gAmissOf |= gReads; }
    return slot != 0u && slot < NOTHING;
}
uint kindHere(uint handle) { return kindOf(min(handle & 0x7ffffffu, NOTHING)); }
float4 tap(uint handle, uint kind, Uv u, float4 none) 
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

uint lookOf(uint instance) { return rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 20u); }

uint tintRow(uint instance, uint constants)
{
    float row = asfloat(rawWord(gLooks.zw, (rawWord(gLooks.xy, lookOf(instance) * 48u) & 65535u) << 3)), own = matReal(constants);
    return uint(clamp(select(row >= 0.0, row, own), 0.0, 65535.0));
}


Uv carried(Uv u, uint instance, uint at, float2 part)
{
    uint2 table = seen_.Load2(OFF_MOVES);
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


Uv celled(Uv u, uint number, uint instance, uint constants)
{
    uint apart = constants + (number == 34u ? 72u : (number == 322u ? 76u : (number == 167u ? 68u : 24u)));
    uint from = constants + (number == 167u ? 72u : ((number == 34u || number == 322u) ? 80u : 32u));
    float4 cell = asfloat(rawWord4(gLists.xy, from));
    float2 start = cell.xy, size = cell.zw, n = round(size);
    float far = matReal(apart);
    size = select(matWord(from + 16u) != 0u, select(n == 0.0, 0.0, n / select(size == 0.0, 1.0, size)), size);
    uint4 table = seen_.Load4(OFF_MOVES + 8u); 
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



float3 sheenOf(uint picture, Uv u, uint constant)
{
    uint amiss = gAmiss; 
    float4 m = tap(picture, u, float4(0.0, -1.0, 0.0, 0.0));
    gAmiss = amiss;
    return float3(m.xy, constant < NO_SHEEN ? matReal(constant) : 0.0);
}
void finished(float3 sheen)
{
    float more = asfloat(seen_.Load(OFF_GLOSS));
    gFinish = float2(saturate(sheen.x), saturate(sheen.y + (abs(more) <= 1.0 ? more : 0.0)));
    gSheen = clamp(sheen.z, -1.0, 24.0);
    gFinished = sheen.y >= 0.0 && all(isfinite(sheen));
}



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
    
    uint2 shine = gAsks ? uint2(LAYERS_SHINE[which * 2u], LAYERS_SHINE[which * 2u + 1u]) : 0xffffffffu;
    bool told = shine.x != 0xffffffffu;
    float3 sheen = 0.0;
    if (told) { sheen = sheenOf(matWord(list + PLACE(shine.x, 0u)), either(SET(h, 1u) == 1.0, uv0, uv1), constants + PLACE(shine.y, 0u)); told = sheen.y >= 0.0; }
    float red = vertexColour(48u).r, most = SET(whole, 0u), from = SET(whole, 1u), part = red;
    if (many > 1u) red = saturate(min(most, 3.0) * red + from);
    [loop] for (uint i = 0u; i < many; i++)
    {
        
        if (many == 2u) part = saturate(i ? 2.0408163 * (red - 0.51) : 2.0 * red);
        else if (many == 3u) part = saturate(i == 0u ? 3.0 * red : (i == 1u ? 3.0 * (red - 0.34) : 3.0612247 * (red - 0.6733333)));
        if (many > 1u && !(part > 0.0)) break;
        uint x = LAYERS[at + 2u + i * 3u], y = LAYERS[at + 3u + i * 3u], z = LAYERS[at + 4u + i * 3u], w = constants + PLACE(z, 0u);
        float4 mask = tap(matWord(list + PLACE(x, 1u)), either(SET(y, 2u) == 1.0, uv0, uv1), 0.0);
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

float3 walls(uint list, uint c, Uv uv0, float u, uint moved16)
{
    uint late = c + moved16 * 16u - 128u; 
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









void unruled(uint number)
{
    
    uint old_;
    if (!((seen_.Load(OFF_UNKNOWN + (number >> 5) * 4u) >> (number & 31u)) & 1u)) world.InterlockedOr(OFF_UNKNOWN + (number >> 5) * 4u, 1u << (number & 31u), old_);
}
static float3 gShines;        
uint pictureOf(uint record, uint list, uint place) { return list != 0u ? matWord(list + place * 4u) : recordWord(record, 52); }

bool shinyPaint(uint number) { return number == 58u || number == 156u; }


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



static const uint GLOWING[16] = { 0x0u, 0x2004u, 0x1u, 0x24100000u, 0x40000000u, 0x440080u, 0x10000000u, 0x4000u, 0x10002000u, 0x1000001u, 0x4u, 0x40u, 0x0u, 0x0u, 0x0u, 0x0u };
bool glowing(uint number) { return number < 512u && ((GLOWING[number >> 5] >> (number & 31u)) & 1u); }
bool roomy(uint number) { return number == 64u || number == 178u || number == 220u || number == 288u; }



bool heavy(uint head)
{
    uint number = head >> 22;
    if (!gKnown && number == 158u) return true;
    if (!gKnown || number >= 512u) return false;
    uint kind = ruleOf(number) & 7u;
    return carPart(number) || glowing(number) || kind == 2u || kind == 3u || kind == 6u || (kind == 0u && (head & 7u) == 2u);
}

float3 threeCoats(uint2 coats, uint coat, float along)
{
    return (bytes4(rawWord(coats, coat + 4u)).rgb * saturate(1.0 - 2.0 * along)
          + bytes4(rawWord(coats, coat + 80u)).rgb * saturate(1.0 - 2.0 * abs(along - 0.5))
          + bytes4(rawWord(coats, coat + 156u)).rgb * saturate(2.0 * along - 1.0)) / 255.0;
}
bool painted(uint number, uint family, uint record, uint instance, out float3 colour)
{
    colour = 0.05; gShines = 0.0;
    if (number == 16u || number == 147u) return true;                  
    bool rim = number == 156u || number == 40u || number == 186u, far = number == 10u;
    bool ours = rim || far || number == 1u || number == 58u || number == 300u || number == 264u || number == 145u || number == 191u || number == 204u;
    
    if (!ours && !(family == 2u && ((ruleOf(number)) & 7u) == 0u)) return false;
    colour = rim ? 0.30 : 0.28;
    if (!ours) unruled(number);
    
    uint over = (number == 156u || number == 40u) ? 196u : (number == 204u ? 224u : ((!ours || number == 191u) ? 255u : 208u));
    uint2 coats = noted(OFF_WORN + 32u), said = noted(OFF_PATH + 568u);
    uint paints = rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 48u) & 0x7ffffffu;
    
    if (paints == 0u) paints = seen_.Load(OFF_WORN + 24u) & 0x7ffffffu;
    uint2 its = bytesOf(paints, IS_LIST);
    if (coats.x == 0u || paints == 0u || its.x == NO_BYTES) return true;
    ByteAddressBuffer vb = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
    ByteAddressBuffer p = ResourceDescriptorHeap[NonUniformResourceIndex(paints)];
    uint shift = its.y, part = vb.Load(vertexAt(4u).x) >> 24;
    uint paint = p.Load(part * 4u + shift), first = p.Load(1024u + shift);
    
    if (first == 0u) return true;
    if (paint >= 256u) paint = 0u;
    
    uint list = recordWord(record, 64), constants = recordWord(record, 96);
    bool listed_ = list != 0u;
    Uv lies = coordinates(16u);
    if (listed_ && matReal(constants + 20u) == 1.0) lies = coordinates(12u);
    gReads = 1u;
    float4 own = tap(pictureOf(record, list, 0u), lies, 0.5);
    float along = saturate(own.y);
    uint coat = (first + paint) * 228u, rgb = rawWord(coats, coat + 16u) & 0xffffffu;
    if (rgb != 0u)
    {
        colour = bytes4(rgb).rgb / 255.0;
        if (said.x != 0u && (rawWord(said, (first + paint) * 100u + 48u) & 0x10000000u))
            colour = threeCoats(coats, coat, along);
    }
    else
    {
        uint row = rawWord(coats, coat + 20u), table = listed_ ? matWord(list + (far ? 28u : 32u)) & 0x7ffffffu : 0u;
        gReads = 2u;
        if (table == 0u || table >= NOTHING || !isFlat(table, IS_ROW) || (row & 0xffffu) == 0xffffu) return true; 
        
        
        Texture2DArray<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(table)];
        colour = t.SampleLevel(wrapLinear, float3(clamp(along, 0.004, 0.996), (float(row & 255u) + 0.5) / 256.0, float((row >> 8) & 255u)), 0.0).rgb;
    }
    
    uint much = rawWord(coats, coat + 72u) >> 24, which_ = said.x != 0u ? rawWord(said, (first + paint) * 100u + 48u) : 0u;
    if (SIGNS && much != 0u && shinyPaint(number))
    {
        if (which_ & 0x100u) gShines += bytes4(rgb).rgb / 255.0;
        if (which_ & 0x40000000u) gShines += own.rgb;
        if (which_ & 0x20000000u) gShines += threeCoats(coats, coat, along);
        gShines *= float(much) / 255.0;
    }
    if (over != 255u && listed_) colour = lerp(colour, own.rgb, saturate(matReal(constants + over)));
    
    
    if (number != 191u)
    {
        float4 finish = bytes4(rawWord(coats, coat + 24u)) / 255.0;
        gReads = 4u;
        float3 wear = tap(listed_ ? matWord(list + (far ? 60u : 68u)) : 0u, lies, float4(0.5, 0.5, 1.0, 1.0)).xyz;
        gFinish = float2(lerp(finish.x, finish.y, wear.x), lerp(finish.z, finish.w, wear.y));
        gVarnish = true;
        if (gAsks) { gFinished = all(isfinite(gFinish)); gSheen = 0.0; }
        colour *= wear.z;
    }
    if (ours && !rim && !far)
    {
        uint marks = rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 60u) & 0x7ffffffu;
        if (marks == 0u) marks = seen_.Load(OFF_WORN + 28u) & 0x7ffffffu;
        uint2 rows = noted(OFF_WORN + 40u);
        uint2 where_ = bytesOf(marks, IS_LIST);
        if (rows.x != 0u && marks != 0u && where_.x != NO_BYTES)
        {
            ByteAddressBuffer m = ResourceDescriptorHeap[NonUniformResourceIndex(marks)];
            uint2 which = uint2(m.Load(part * 16u + 8u + where_.y), m.Load(part * 16u + where_.y)) & 65535u;
            gReads = 8u;
            if (which.x) marked(rows, which.x, colour);
            if (which.y) marked(rows, which.y, colour);
        }
    }
    return true;
}










float3 farOne(uint who)
{
    uint slot = seen_.Load(OFF_WORN + 60u), own = (who >> 4) & 0x1fffe00u;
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
    uint2 worn = noted(OFF_WORN), cloths = noted(OFF_WORN + (how == 33u ? 16u : 8u));
    if (worn.x == 0u || cloths.x == 0u) return 0.2;
    uint mine = (((who >> 13) & 8191u) + ((recordWord(record, 92) >> 8) & 255u)) * 48u;
    if (how >= 32u)
    {
        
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



bool said(uint number, uint instance, uint at, out float4 its)
{
    its = 0.0;
    uint rows = rawWord(gLists.zw, ((instance >> 10) & 8191u) * 68u + 56u);
    at += (instance & 1023u) * 64u;
    if (rows == 0xffffffffu) { unruled(number); return false; }
    if (rows >> 31)
    {
        uint2 view = bytesOf(rows, IS_LIST);
        if (view.x == 0u || view.x == NO_BYTES) return false;
        ByteAddressBuffer own = ResourceDescriptorHeap[NonUniformResourceIndex(view.x)];
        rows = own.Load(at + view.y);
    }
    else rows = matWord(rows + at);
    its = bytes4(rows) / 255.0;
    return true;
}

static uint4 gFirst, gNext;
uint fromList(uint list, uint k)
{
    uint4 v = select((k & 4u) != 0u, gNext, gFirst);
    uint2 w = select((k & 2u) != 0u, v.zw, v.xy);
    uint its = select((k & 1u) != 0u, w.y, w.x);
    [branch] if (k > 7u) its = matWord(list + k * 4u);
    return its;
}

void shines(uint number, uint instance, uint list, uint constants, Uv uv0)
{
    uint row = FINISHES[(SHINES_AS[number >> 2] >> ((number & 3u) * 8u)) & 31u], how = row & 255u, constant = constants + (row >> 16) * 4u;
    if (how == 0u) return;
    if (how == 3u)
    {
        float4 its = 0.0;
        if (matReal(constant) == 0.0) its.zw = float2(matReal(constant + 4u), matReal(constant + 8u));
        else if (!said(number, instance, 60u, its)) return;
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

bool byList(uint number)
{
    uint rule = ruleOf(number & 511u), kind = rule & 7u;
    return kind != 0u && kind != 6u && (rule & 135u) != 135u;
}

bool titleColour(uint4 head, uint record, uint instance, float u, out float3 colour)
{
    colour = 0;
    uint number = head.x >> 22;
    if (!gKnown && number == 158u) return true;
    if (!gKnown || number >= 512u) return false;
#ifndef LIGHT_ONES
    if (painted(number, head.x & 7u, record, instance, colour)) return true;
#endif
    uint rule = ruleOf(number), kind = rule & 7u;
    if (kind == 0u)
    {
        if (rule != 0u)
        {
            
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
        
        if (rule & 64u) colour = lerp(colour, tap(gNext.w, coordinates(16u), float4(0.3, 0.3, 0.3, 1)).rgb, vertexColour(48u).g);
        return true;
    }
    uint row = uint(clamp(select(row_ >= 0.0, row_, row1), 0.0, 65535.0));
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
        
        uint at = constants + (edge >> 16) * 4u;
        float3 paint = float3(matReal(at), matReal(at + 4u), matReal(at + 8u));
        float width = select((edge & 255u) == 255u, 0.0, matReal(constants + (edge & 255u) * 4u));
        float amount = matReal(constants + ((edge >> 8) & 255u) * 4u);
        if (width != 0.0 || amount != 0.0)
        {
            float wear = 0.0;
            if (width != 0.0) 
            {
                float4 its = tap(select(kind == 5u, gNext.x, gFirst.y), uv0, select(kind == 5u, 0.0, 1.0).xxxx);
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
    { 288u, 40u, 52u, 24u, 32u, 44u, 64u, 76u, 80u, 255u }, 
    { 1023u, 255u, 255u, 255u, 255u, 255u, 255u, 255u, 255u, 255u } };
int glowRow(uint number)
{
    if (!glowing(number)) return -1;
    [loop] for (uint i = 0; i < 15u; i++) if (GLOWS[i].number == number) return int(i);
    return -1;
}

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



float3 shown(Glow g, uint list, uint c, uint instance)
{
    Uv uv = coordinates(16u);
    if (g.number == 167u) uv = celled(uv, g.number, instance, c);
    Uv now = carried(uv, instance, c + 8u, 1.0);
    if (g.number == 45u)
    {
        
        uv.at += matReal(c + 64u) * (tap(matWord(list + 28u), now, 0.5).xy * 2.0 - 1.0);
        return tap(matWord(list + g.mask), uv, 1.0).rgb;
    }
    float3 one = tap(matWord(list + g.mask), now, 1.0).rgb;
    if (g.number != 312u) return one;
    
    Uv over = coordinates(56u);
    over.at += float2(matReal(c + 64u), matReal(c + 68u)) * asfloat(seen_.Load(OFF_MOVES + 16u)) * 0.1591549;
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
    float amount = night < 0.0 ? day : lerp(day, night, asfloat(seen_.Load(OFF_PATH + 492u)));
    if (!(amount > 0.0) || !isfinite(amount)) return 0.0;
    float3 light = stateOf(instance) * amount;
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
    
    
    if ((recordWord(record, 0) & 256u) && g.number != 288u && (g.number == 116u ? 1.0 : vertexColour(4u).w) * base.w <= 0.0001) return 0.0;
    float share = matReal(c + g.share);
    if (share != 0.0)
    {
        float3 its = base.rgb; 
        if ((ruleOf(g.number) & 7u) == 1u) its *= paletteTint(matWord(list + 8u), tintRow(instance, c), paletteIndex(16u));
        light *= max((its - 1.0) * share + 1.0, 0.0);
    }
    return all(isfinite(light)) ? clamp(light, 0.0, 65000.0) : 0.0;
}

#ifndef LIGHT_ONES








uint roomAt(uint number, uint at)
{
    if (number == 64u) return at + (at < 84u ? 0u : (at < 156u ? 8u : (at >= 236u && at <= 264u ? 20u : 16u)));
    if (number == 288u) return at - (at < 356u ? 48u : 52u);
    return at;
}

int cellOf(float p, float parts) { return int(floor(p * parts)); }
uint noiseOf(uint key, uint salt) { uint v = salt + key * 747796405u; return (v ^ (v >> 16)) * 277803737u; }
#define RARE(noise, share) ((noise) < uint((share) * 4294967296.0))

float3 roomLit(float3 at)
{
    uint day = WINDOWS_NIGHT & 0x1ffffu, percent = WINDOWS_NIGHT >> 17;
    
    uint house = uint(cellOf(at.x, 1.0 / 120.0)) + uint(cellOf(at.y, 1.0 / 184.0)) * 0x85ebca6bu, sort = noiseOf(house, 6157u);
    bool cool = RARE(sort, 0.29), neutral = RARE(sort, 0.47), glass = RARE(sort, 0.13) != RARE(sort, 0.22), office = glass || neutral != RARE(sort, 0.635);
    int storey = cellOf(at.z - 0.3, 1.0 / 3.3);
    uint column = uint(cellOf(at.x, 0.1)) + uint(cellOf(at.y, 0.1)) * 0x27d4eb2du, room = column + uint(storey) * 0x165667b1u;
    
    uint stack = (office && RARE(noiseOf(column, 0xea83931bu), 0.68) ? house : column) + uint(storey & ~7) * 0x165667b1u;
    uint rank = noiseOf(stack + day * 0x9e3779b9u, 0xac564b05u) + uint(storey) * 0x60000000u;
    rank = (rank & 0xe0000000u) | (noiseOf(room + day * 0x9e3779b9u, 0x75b326a1u) & 0x1fffffffu);
    uint lamp = noiseOf(room, 0xd1b54a35u), power = lamp << 12;
    float strong = office ? (RARE(power, 0.38) ? 0.5 : 0.96) : (RARE(power, 0.38) ? 0.2 : (RARE(power, 0.79) ? 0.51 : 1.0));
    float3 colour = cool ? float3(0.43, 0.85, 1.0) : (neutral ? float3(0.98, 0.96, 0.93) : float3(1.0, 0.60, 0.255));
    if (cool ? RARE(lamp, 0.105) : RARE(lamp, 0.245)) colour = neutral ? float3(1.0, 0.79, 0.53) : float3(0.90, 0.97, 1.0);
    if (RARE(lamp, 0.046)) colour = RARE(lamp, 0.012) ? float3(0.91, 0.065, 1.0) : float3(0.105, 0.98, 0.77);
    if (office) colour = glass ? float3(0.70, 1.18, 1.06) : float3(1.0, 0.61, 0.24);
    
    uint shaft = uint(cellOf(at.x + 3.0, 1.0 / 6.0)) + uint(cellOf(at.y, 1.0 / 6.0)) * 0x27d4eb2du;
    if (RARE(noiseOf(shaft, 0x5c129a73u), 0.012) || shaft == 2651563954u || shaft == 97513701u || shaft == 1434044223u) return float3(0.76, 0.93, 0.93);
    return (rank >> 8) < percent * 167773u ? colour * strong : 0.0;
}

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

float3 lookIn(uint number, int row, uint record, uint instance, float3 place, float3 n, float3 d, float3 own)
{
    uint list = recordWord(record, 64), c = recordWord(record, 96);
    float facing = -dot(d, n);
    if (list == 0u || !(facing > 0.0)) return 0.0;
    #define ROOM(at) matReal(c + roomAt(number, at))
    bool block = number == 178u, one = number == 288u;
    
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
    
    float3 up = float3(0.0, 0.0, 1.0), p, way;
    if (block)
    {
        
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
    
    float3 lit = block ? 1.0 : roomLit(place);
    if (!any(lit > 0.0)) return 0.0;

    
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

    
    float3 kept = lerp(1.0, own, ROOM(300u)), strong = kept;
    if (one) strong *= row < 0 ? 0.0 : titleGlow(uint(row), record, instance, facing);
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

#endif














#define SUN_BOX 16.0      
#define SUN_FAR 250.0     
#define SUN_OLD 240u      
#define SUN_LEAVES 90u    
#define SUN_GROWS 24.0    
#define SUN_ROOM 48u      
#define SUN_LEAST 1000.0  
#define MIRROR_ROUGH 0.22 
#define MIRROR_LEAST 0.3  
#define MIRROR_CLEAR 512u 

float3 panes();
float3 slanted(float3 f0, float vh);
float cloudAt(float3 p);
float paneThrough(float c);

bool sunHigh() { uint4 v = seen_.Load4(60); return v.x != 0u && lum(asfloat(v.yzw)) > SUN_LEAST; }

void along(float3 n, out float3 t, out float3 k) { t = normalize(abs(n.z) < 0.9 ? float3(-n.y, n.x, 0.0) : float3(0.0, -n.z, n.y)); k = cross(n, t); }

float3 facingOf(uint which, uint instance, uint geometry, uint prim, float3x3 m, out float stretch)
{
    stretch = 0.0;
    uint off = which ? instances1.Load(4u * instance) : instances.Load(4u * instance);
    if (off == 0xffffffffu) return 0.0;
    uint count = triangles.Load(off);
    if (geometry >= count) return 0.0;
    uint2 bounds = triangles.Load2(off + 4u * (geometry + 1u));
    if (bounds.y <= bounds.x || prim >= bounds.y - bounds.x) return 0.0;
    uint facing = triangles.Load(off + 4u * (count + 2u) + 4u * (bounds.x + prim));
    if (facing == 0x80008000u) return 0.0;
    float3 made = octDecode(float2(int2(facing << 16, facing) >> 16) * (0.5 / 32767.0) + 0.5);
    float3 n = float3(dot(cross(m[1], m[2]), made), dot(cross(m[2], m[0]), made), dot(cross(m[0], m[1]), made));
    float l = length(n);
    if (!(l > 1e-12) || !isfinite(l)) return 0.0;
    stretch = l;
    return n / l;
}

uint mirrorKey(float3 at, float3 n, uint what, out int3 box, out float off)
{
    
    box = int3(floor((at + n * 1.7) / SUN_BOX));
    off = dot(at - (float3(box) + 0.5) * SUN_BOX, n);
    uint2 e = uint2(octEncode(n) * 250.0 + 0.31);
    uint h = hash32(uint(box.x) ^ hash32(uint(box.y) ^ hash32(uint(box.z) ^ hash32(what | e.x << 10 | e.y << 18))));
    return hash32(h ^ uint(int(floor(off * 4.0 + 0.37)))) | 1u;
}

bool mirrorBig(float area) { return area >= MIRROR_LEAST; }

bool mirrorLike(Hit h)
{
    return TINTED && h.shaped && gShaped && mirrorBig(gArea) && (recordWord(h.record, 0) & 7u) == 0u && isNear(h.position) && sunHigh()
        && dot(h.normal, asfloat(seen_.Load3(48))) > 0.03;
}

void mirrorSeen(float3 p, float3 n, uint what, bool smooth, float3 f0, float rough, uint turn)
{
    int3 box; float off;
    float3 at = p + gCam.position, t, k;
    uint key = mirrorKey(at, n, what, box, off), first = hash32(key) & (SUNS - 4u), slot = SUNS, i, old;
    [loop] for (i = 0u; i < 4u; i++) if (world.Load(sunAt(first + i)) == key) { slot = first + i; break; }
    if (slot == SUNS)
    {
        if (!smooth) return;
        [loop] for (i = 0u; i < 4u; i++)
        {
            world.InterlockedCompareExchange(sunAt(first + i), 0u, key, old);
            if (old == 0u || old == key) { slot = first + i; break; }
        }
        if (slot == SUNS) return; 
        world.Store(sunAt(slot) + 8u, what);
        world.Store3(sunAt(slot) + 16u, asuint(box));
    }
    
    uint to = sunAt(slot);
    if (world.Load(to + 4u) == gTick && (turn & 15u)) return;
    world.InterlockedAdd(to + 12u, smooth ? 1u : 65536u, old);
    if (!smooth) return;
    along(n, t, k);
    float3 its = at - (float3(box) + 0.5) * SUN_BOX;
    uint2 x = min(uint2(saturate(float2(dot(its, t), dot(its, k)) / (2.0 * SUN_BOX) + 0.5) * 1024.0), 1023u);
    world.InterlockedMax(to + 32u, 1024u - x.x, old); world.InterlockedMax(to + 36u, 1024u - x.y, old);
    world.InterlockedMax(to + 40u, x.x + 1u, old); world.InterlockedMax(to + 44u, x.y + 1u, old);
    uint3 c = uint3(sqrt(saturate(f0)) * 255.0 + 0.5);
    world.Store(to + 28u, packNormal(n));
    world.Store2(to + 48u, uint2(asuint(off), c.x | c.y << 8 | c.z << 16 | uint(saturate(rough) * 255.0 + 0.5) << 24));
    world.Store(to + 4u, gTick);
}

bool mirrorIs(uint key, uint which, uint record, uint head, uint instance, uint geometry, uint prim, float3x3 m, float3 at)
{
    if ((head & 7u) != 0u) return false;
    float stretch, off; int3 box;
    float3 n = facingOf(which, instance, geometry, prim, m, stretch);
    if (!(stretch > 0.0) || mirrorKey(at, n, (head >> 22) | (isPane(head) ? MIRROR_CLEAR : 0u), box, off) != key) return false;
    return mirrorBig(stretch * madeArea(recordWord(record, 16), corners(recordWord4(record, 0), prim)));
}
bool mirrorThere(uint key, float3 q, float3 n)
{
    RayDesc w = { q + n * 0.06, 0.0, -n, 0.12 };
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES) r_;
    r_.TraceRayInline(scene1, RAY_FLAG_NONE, LIGHT_SEES, w);
    bool there = false;
    uint many = 0u;
    while (r_.Proceed())
    {
        if (++many > 32u) { r_.Abort(); break; }
        if (r_.CandidateType() != CANDIDATE_NON_OPAQUE_TRIANGLE) continue;
        uint record = ((r_.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + r_.CandidateGeometryIndex()) * 116u, prim = r_.CandidatePrimitiveIndex();
        uint head = recordWord(record, 0);
        if (isPane(head)) there = there || mirrorIs(key, 1u, record, head, r_.CandidateInstanceIndex(), r_.CandidateGeometryIndex(), prim,
            (float3x3)r_.CandidateObjectToWorld3x4(), w.Origin + w.Direction * r_.CandidateTriangleRayT() + gCam.position);
        else if (solid(record, prim, r_.CandidateTriangleBarycentrics())) r_.CommitNonOpaqueTriangleHit();
    }
    if (there || r_.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return there;
    uint record = ((r_.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + r_.CommittedGeometryIndex()) * 116u;
    return mirrorIs(key, 1u, record, recordWord(record, 0), r_.CommittedInstanceIndex(), r_.CommittedGeometryIndex(), r_.CommittedPrimitiveIndex(),
        (float3x3)r_.CommittedObjectToWorld3x4(), w.Origin + w.Direction * r_.CommittedRayT() + gCam.position);
}


struct Thrown { float3 light, d, q, n; uint at; };


bool thrownBy(uint slot, float3 p, float3 n, float3 s, float2 u, out Thrown o)
{
    o = (Thrown)0;
    o.at = sunAt(slot);
    uint4 a = world.Load4(o.at + 64u);
    float3 m = asfloat(a.xyz), middle = (float3(asint(world.Load3(o.at + 16u))) + 0.5) * SUN_BOX - gCam.position, t, k;
    float high = dot(p - middle, m) - asfloat(a.w);
    if (!(high > 0.02)) return false;
    uint4 c = world.Load4(o.at + 80u);
    float rough = asfloat(c.w), alpha = max(rough * rough, 0.0015), wide = alpha * sqrt(u.x / max(1.0 - u.x, 0.002)), phi = 6.28318530718 * u.y;
    along(m, t, k);
    float3 h = normalize(m + (t * cos(phi) + k * sin(phi)) * wide);
    float sh = dot(s, h);
    o.d = s - 2.0 * sh * h; o.n = m;
    float down = -dot(o.d, m), faces = dot(n, o.d);
    if (!(sh > 0.02) || !(down > 0.02) || !(faces > 0.0) || !(high < SUN_FAR * down)) return false;
    o.q = p + o.d * (high / down);
    float3 its = o.q - middle;
    float2 x = (float2(dot(its, t), dot(its, k)) / (2.0 * SUN_BOX) + 0.5) * 1024.0;
    uint4 e = world.Load4(o.at + 32u);
    
    if (any(x < 1024.0 - float2(e.xy) - 4.0) || any(x > float2(e.zw) + 4.0)) return false;
    float2 of = asfloat(world.Load2(o.at + 96u)); 
    bool clear_ = (world.Load(o.at + 8u) & MIRROR_CLEAR) != 0u;
    float3 f = clear_ ? 1.0 - paneThrough(sh) : slanted(asfloat(c.xyz), sh);
    o.light = f * asfloat(seen_.Load3(64)) * (faces * min(sh / (down * max(dot(h, m), 0.1)), 2.0) * of.x * of.y);
    return all(isfinite(o.light)) && any(o.light > 0.0);
}

float3 thrownLeft(Thrown o, float3 from, float3 facing, float3 s, bool plain)
{
    if (!mirrorThere(world.Load(o.at), o.q, o.n)) return 0.0;
    float3 to = o.q - from;
    float span = max(length(to), 1e-4);
    to /= span;
    float tmax = span - 0.05 / max(-dot(to, o.n), 0.02);
    if (!(dot(to, facing) > 0.0) || !(dot(to, o.n) < 0.0)) return 0.0;
    if (tmax > 0.01)
    {
        
        gSkip = plain && tmax > 2.0 * FLAT_REACH && dot(to, facing) < FLAT ? pastItself(from, to, facing, 0.004) : 0.004;
        bool gets = gSkip >= 0.0 && clear(from, to, tmax);
        gSkip = 0.0;
        if (!gets) return 0.0;
    }
    else gPane = false;
    float3 left = panes();
    return sunny(o.q + o.n * 0.02, s) ? left * panes() * cloudAt(o.q + gCam.position - asfloat(seen_.Load3(80))) : 0.0;
}

float3 thrownOn(float3 p, float3 from, float3 n, float3 g, uint many, uint looks)
{
    many = min(many, SUNS); looks = min(looks, many);
    if (!TINTED || !looks || !sunHigh()) return 0.0;
    float3 s = inSun(asfloat(seen_.Load3(48)));
    float2 u = rnd2();
    float total = 0.0, its = 0.0;
    Thrown best = (Thrown)0, o;
    uint first = min(uint(rnd() * float(many)), many - 1u);
    [loop] for (uint i = 0u; i < looks; i++)
    {
        if (!thrownBy(world.Load(OFF_SUNS + 16u + ((first + i) % many) * 4u) & (SUNS - 1u), p, n, s, u, o)) continue;
        float w = lum(o.light);
        total += w;
        if (rnd() * total < w) { best = o; its = w; }
    }
    if (!(its > 0.0)) return 0.0;
    return best.light * thrownLeft(best, from, g, s, true) * (total / its * float(many) / float(looks));
}













#define PANE_ONE 0.03   
#define PANE_MOST 4u    
#define PANE_F0 0.04
#define PANE_CAR 0.7    
#define PANE_DENSE 0.95 
#define PANE_FAINT 0.25 


float paneFace(float c) { float x = 1.0 - saturate(c), x2 = x * x; return PANE_F0 + (1.0 - PANE_F0) * (x2 * x2 * x); }
float paneThrough(float c) { float f = paneFace(c); return (1.0 - f) / (1.0 + f); }

float3 paneColour(uint record, uint4 head, uint prim, float2 bary)
{
    uint family = head.x & 7u, slot = viewOf(recordWord(record, 52));
    if (family == 1u) return 1.0;
    if (family == 2u) return PANE_CAR;
    uint2 vb = bytesOf(recordWord(record, 16), IS_VERTICES);
    if (slot == 0u || vb.x == NO_BYTES || !isFlat(slot, IS_CUT)) return 1.0;
    gVb = vb.x; gVs = vb.y; gV = corners(head, prim); gW3 = float3(1.0 - bary.x - bary.y, bary);
    Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
    float2 size, uv = coordinates(12u).at; float mips;
    t.GetDimensions(0, size.x, size.y, mips);
    if (size.x < 1.0) return 1.0;
    if (family == 3u) { float4 xform = asfloat(recordWord4(record, 68)); uv = uv * xform.xy + xform.zw; }
    float4 here = t.SampleLevel(wrapLinear, uv, min(2.0, mips - 1.0)), all_ = t.SampleLevel(wrapLinear, 0.5, mips - 1.0);
    float dense = all_.w > PANE_DENSE ? PANE_FAINT : here.w;
    ByteAddressBuffer b = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
    if ((b.Load(4u + gVs) >> 7) & 0x1fffffcu)
    {
        dense *= vertexColour(4u).w;
        uint palette = recordWord(record, 60) & 0x7ffffffu;
        if (palette) here.rgb *= paletteTint(palette, uint(clamp(f16tof32(recordWord(record, 112) & 65535u), 0.0, 65535.0)), paletteIndex(16u));
    }
    dense = saturate(dense);
    float3 left = lerp(1.0, saturate(here.rgb) * (1.0 - 0.5 * dense), dense);
    return all(isfinite(left)) ? left : 1.0;
}
static bool gLearns = false; 

float3 panes()
{
    if (!gPane) return 1.0;
    gPane = false;
    
    float at[PANE_MOST];
    float3 left[PANE_MOST], all_ = 1.0;
    uint k;
    [unroll] for (k = 0u; k < PANE_MOST; k++) { at[k] = -1.0; left[k] = 1.0; }
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES | RAY_FLAG_CULL_OPAQUE) q;
    [loop] for (uint which = 0u; which < 2u; which++)
    {
        RayDesc w = { gWay.o, which ? gWay.tmin : farFrom(gWay.o, gWay.d, gWay.tmin), gWay.d, gWay.tmax };
        if (which ? !isNear(gWay.o) : !(w.TMin < w.TMax)) continue;
        if (which) q.TraceRayInline(scene1, RAY_FLAG_NONE, gWay.sees, w);
        else q.TraceRayInline(scene, RAY_FLAG_NONE, gWay.sees, w);
        uint n = 0u;
        while (q.Proceed())
        {
            if (++n > 96u) { q.Abort(); break; }
            if (q.CandidateType() != CANDIDATE_NON_OPAQUE_TRIANGLE) continue;
            uint record = ((q.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CandidateGeometryIndex()) * 116u, prim = q.CandidatePrimitiveIndex();
            uint4 head = recordWord4(record, 0);
            if (!isPane(head.x)) continue;
            float t = q.CandidateTriangleRayT(), stretch;
            float3 facing = facingOf(which, q.CandidateInstanceIndex(), q.CandidateGeometryIndex(), prim, (float3x3)q.CandidateObjectToWorld3x4(), stretch);
            float c = stretch > 0.0 ? abs(dot(facing, gWay.d)) : 0.7;
            float3 its = paneColour(record, head, prim, q.CandidateTriangleBarycentrics()) * paneThrough(c), p = gWay.o + gWay.d * t;
            if (gLearns && which && stretch > 0.0 && (head.x & 7u) == 0u && isNear(p) && sunHigh() && dot(facing, asfloat(seen_.Load3(48))) > 0.03
                && dot(facing, gWay.d) < 0.0 && mirrorBig(stretch * madeArea(recordWord(record, 16), corners(head, prim))))
                mirrorSeen(p, facing, (head.x >> 22) | MIRROR_CLEAR, true, PANE_F0, 0.03, hash32(asuint(t) ^ gTick));
            bool done = false;
            [unroll] for (k = 0u; k < PANE_MOST; k++)
            {
                bool same = at[k] >= 0.0 && abs(at[k] - t) * max(c, 0.2) < PANE_ONE, room = at[k] < 0.0;
                if (done || !(same || room)) continue;
                left[k] = min(left[k], its); done = true;
                if (room) at[k] = t;
            }
        }
    }
    [unroll] for (k = 0u; k < PANE_MOST; k++) all_ *= left[k];
    return all_;
}



bool family0(uint head) { uint f = head & 7u; return f == 0u || f == 3u || f == 4u; }
static float3 gOwn; 
static bool gCut; 


void wanted(Hit h, bool mirrored, bool sharp)
{
#ifdef LIGHT_ONES
    if (!mirrored) return; 
#endif
    uint2 head = recordWord4(h.record, 0).xy;
    if ((head.y & 272u) || !((mirrored && (sharp || (head.y & 512u))) || glowing(head.x >> 22))) return;
    uint at = OFF_WANTED + ((head.x & 1u ? 0u : THINGS) + ((h.instance >> 10) & (THINGS - 1u))) * 4u;
    if (world.Load(at) != gTick) world.Store(at, gTick);
}
#ifdef HEAVY

void bare(uint4 head, Hit h, float3 colour)
{
    uint number = head.x >> 22, row = (head.x & 7u) == 1u ? number & 3u : (glowing(number) ? 4u : 5u), at = OFF_BARE + row * 64u, times;
    if (hash32(gSeed ^ (gTick * 0x9e3779b9u) ^ (h.prim * 0xc2b2ae35u)) & 31u) return;
    world.InterlockedAdd(at, 1u, times);
    if (times != 0u) return;
    uint said = ((h.instance >> 10) & 8191u) * 68u, picture = recordWord(h.record, 52), palette = recordWord(h.record, 60), who = rawWord(gLists.zw, said + 52u);
    uint2 worn = noted(OFF_WORN);
    uint mine = (((who >> 13) & 8191u) + ((recordWord(h.record, 92) >> 8) & 255u)) * 48u;
    uint3 its = uint3(round(saturate(colour) * 255.0));
    world.Store3(at + 4u, uint3(head.x, picture, palette));
    world.Store4(at + 16u, uint4(recordWord(h.record, 56), recordWord(h.record, 92), recordWord(h.record, 96), recordWord(h.record, 108)));
    world.Store4(at + 32u, uint4(recordWord(h.record, 112), h.instance, who, worn.x ? rawWord(worn, mine + 4u) : 0xfffffffeu));
    if (row > 3u)
    {
        
        world.Store4(at + 16u, uint4(recordWord(h.record, 4), recordWord(h.record, 24), recordWord(h.record, 88), recordWord(h.record, 100)));
        world.Store4(at + 32u, recordWord4(h.record, 68));
        world.Store3(at + 48u, uint3(recordWord(h.record, 104), recordWord(h.record, 56), kindOf(viewOf(picture)) | kindOf(viewOf(palette)) << 8));
        world.Store(at + 60u, its.x | its.y << 8 | its.z << 16);
        return;
    }
    if (ruleOf(number & 511u) == 0u)
    {
        
        ByteAddressBuffer corner = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
        Uv its = coordinates(12u);
        uint4 there = uint4(round(saturate(tap(picture, its, 0.0)) * 255.0));
        world.Store4(at + 16u, uint4(f32tof16(its.at.x) | f32tof16(its.at.y) << 16, worn.x ? rawWord(worn, mine + 52u) : 0xfffffffeu, corner.Load(vertexAt(4u).x), corner.Load(vertexAt(48u).x)));
        world.Store(at + 32u, there.x | there.y << 8 | there.z << 16 | there.w << 24);
        world.Store4(at + 48u, uint4(rawWord(gLists.zw, said + 56u), worn.x ? rawWord(worn, mine) : 0u, kindOf(viewOf(picture)) | kindOf(viewOf(palette)) << 8 | 65536u, 0u));
        return;
    }
    
    uint2 cloths = noted(OFF_WORN + 8u);
    uint cloth = recordWord(h.record, 56);
    bool wears = cloths.x != 0u && (head.x & 7u) == 1u && cloth % 3840u == 0u;
    world.Store4(at + 48u, uint4(wears ? rawWord(cloths, cloth) : 0u, wears ? rawWord(cloths, cloth + 3600u) : 0u, kindOf(viewOf(picture)) | kindOf(viewOf(palette)) << 8, its.x | its.y << 8 | its.z << 16));
}
#endif
float3 albedo(Hit h, float footprint, out uint what)
{
    what = 0; gVarnish = false; gFinished = false; gOwn = 0.3;
    Thing its_ = thingOf(h.record);
    uint4 head = its_.head;
    gCut = cutOut(its_) || (head.x & 7u) == 3u;
    bool generic = ((head.x >> 16) & 1u) || family0(head.x);
    uint family = head.x & 7u;
    
    uint stood = kinds.Load(viewOf(its_.verts) << 2), listed = kinds.Load(viewOf(head.w) << 2);
    uint2 vb = bytesBy(viewOf(its_.verts), stood, IS_VERTICES);
    gVb = vb.x; gVs = vb.y;
    gV = cornersBy(head, h.prim, listed);
    gW3 = float3(1.0 - h.bary.x - h.bary.y, h.bary);
    
    uint list = listed >> 8;
    if (list != 1u && list != TEXELS && its_.its.x != 0u) world.Store2(OFF_WRONG + 72u, uint2(head.x, h.prim));
    gArea = h.stretch * madeBy(vb, gV); gFoot = footprint; gShaped = h.shaped && gArea > 0.0;
    if (gKnown)
    {
        float3 own = 0.0;
        float u = float(hash32(gSeed ^ (gTick * 0x9e3779b9u) ^ (h.prim * 0x85ebca6bu)) >> 8) * (1.0 / 16777216.0);
        gAmiss = 0u; gAmissOf = 0u; gReads = 16u;
        bool ruled = false;
        [branch] if (its_.its.w != 0u || !byList(head.x >> 22) || carPart(head.x >> 22)) ruled = titleColour(head, h.record, h.instance, u, own);
#ifdef HEAVY
        [branch] if (its_.its.w == 0u) bare(head, h, ruled ? own : 0.0);
#endif
        if (gAmiss != 0u)
        {
            
            
            uint at = OFF_AMISS + (head.x >> 22) % AMISS_N * 16u, times;
            world.InterlockedAdd(at, 1u, times);
            world.Store2(at + 4u, uint2(head.x, gAmiss | (gAmiss >> 24 ? 0u : kindOf(min(gAmiss, NOTHING)) << 24)));
            world.InterlockedOr(at + 12u, gAmissOf | (its_.its.w ? 0u : 32u), times);
            uint plain = kindOf(viewOf(its_.its.x));
            if (family0(head.x) && !carPart(head.x >> 22) && (plain == 4u || plain == 5u)) { ruled = false; gFinished = false; gVarnish = false; }
        }
        if (ruled)
        {
            what = 2;
            if (gAsks && !gFinished) unshone(head.x >> 22);
            if (all(isfinite(own))) return gOwn = clamp(own, 0.01, 0.9);
            what = 3;
            return 0.32;
        }
    }
    if (family == 2u) { what = 1; return 0.28; } 
    if (its_.its.x == 0u)                        
    {
        if (family == 3u) { what = 1; return float3(0.09, 0.12, 0.04); }
        return 0.32;
    }
    float2 a, b, c;
    pairsBy(vb, formOf(vb, 12u), gV, a, b, c);
    float2 uv = a + (b - a) * h.bary.x + (c - a) * h.bary.y;
    if ((head.x & 7u) == 3u)
    {
        uv = uv * its_.xform.xy + its_.xform.zw;
    }
    if (!all(isfinite(uv))) return 0.32;
    Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(flatOf(its_.its.x, IS_COLOUR))];
    float2 size; float mips;
    t.GetDimensions(0, size.x, size.y, mips);
    if (size.x < 1.0) return 0.32;
    float2 e = (b - a) * size, f = (c - a) * size;
    float density = gShaped ? sqrt(abs(e.x * f.y - e.y * f.x) / max(gArea, 1e-6)) : 0.0;
    float3 colour = t.SampleLevel(wrapLinear, uv, levelOf(density, footprint, mips)).rgb;
    if (family == 1u) colour = lerp(clamp(lum(colour), 0.08, 0.45), colour, 0.25); 
    what = 1;
    uint palette = its_.its.z & 0x7ffffffu;
    if (generic && palette != 0u && isRow(viewOf(palette), IS_ROW))
    {
        Texture1D<float4> p = ResourceDescriptorHeap[NonUniformResourceIndex(palette)];
        uint w; p.GetDimensions(w);
        uint k = w & 7u, rows = w >> (8u - k);
        ByteAddressBuffer buf = ResourceDescriptorHeap[NonUniformResourceIndex(gVb)];
        uint format = buf.Load(4u + gVs);
        uint3 at = ((format >> 3) & 60u) * gV + ((format >> 7) & 0x1fffffcu) + gVs;
        float picked = max(f16tof32(recordWord(h.record, 112) & 65535u), 0.0);
        if (rows > 0u)
        {
            uint row = min(uint(picked), rows - 1u) * (256u >> k);
            float3 tint = p.Load(int2(row + ((buf.Load(at.x) >> 16) & 255u), 0)).rgb
                        + p.Load(int2(row + ((buf.Load(at.y) >> 16) & 255u), 0)).rgb
                        + p.Load(int2(row + ((buf.Load(at.z) >> 16) & 255u), 0)).rgb;
            colour *= tint / 3.0;
            what = 2;
        }
    }
    if (!all(isfinite(colour))) { what = 3; return 0.32; }
    return clamp(colour, 0.02, 0.9);
}


static bool gRoom = false; 
float3 glow(Hit h, float3 d)
{
#ifdef LIGHT_ONES
    return 0.0; 
#else
    uint number = recordWord(h.record, 0) >> 22;
    if (!gKnown && number == 158u) return asfloat(uint3(recordWord(h.record, 28), recordWord(h.record, 32), recordWord(h.record, 36)));
    int row = gKnown ? glowRow(number) : -1;
    gRoom = gKnown && roomy(number);
    [branch] if (gRoom) return lookIn(number, row, h.record, h.instance, h.position, h.normal, d, gOwn);
    if (SIGNS && gKnown && shinyPaint(number)) return all(isfinite(gShines)) ? clamp(gShines, 0.0, 4.0) : 0.0;
    
    if (gShaped) gFoot = min(gFoot, 0.5 * sqrt(gArea));
    return row < 0 ? 0.0 : titleGlow(uint(row), h.record, h.instance, saturate(-dot(d, h.normal)));
#endif
}




static uint gCount, gFarN; 
static float3 gLampMove;
uint readyAt(uint i) { return OFF_READY + i * 64u; }
float4 lampA(uint i) { return asfloat(seen_.Load4(readyAt(i))) + float4(gLampMove, 0.0); } 
float4 lampB(uint i) { return asfloat(seen_.Load4(readyAt(i) + 16u)); } 
uint2 lampC(uint i) { return seen_.Load2(readyAt(i) + 32u); } 
float2 lampR(uint i) { return asfloat(seen_.Load2(readyAt(i) + 40u)); } 
uint lampClip(uint i) { return seen_.Load(readyAt(i) + 48u); } 
uint notFor(bool person) { return person && !ALIKE ? 512u : 1024u; } 
uint lampMore(uint i) { return seen_.Load(readyAt(i) + 52u); } 
uint lampHaze(uint i) { return seen_.Load(readyAt(i) + 56u); } 


#define LENT_FAR 2.5
uint lampHeld(uint i) { return seen_.Load(readyAt(i) + 60u); }

struct Lamp
{
    uint i, type, cone, clip, more, haze, held;
    float3 at, axis;
    float reach, bright, size, gleam; 
    float3 rgb, side;
    float r2;
    uint4 e, g, beam, looks;
    uint2 beam1;
};
Lamp lampOf(uint i)
{
    uint4 a = seen_.Load4(readyAt(i)), b = seen_.Load4(readyAt(i) + 16u), c = seen_.Load4(readyAt(i) + 32u), d = seen_.Load4(readyAt(i) + 48u);
    Lamp o = (Lamp)0;
    o.i = i; o.at = asfloat(a.xyz) + gLampMove; o.reach = asfloat(a.w); o.axis = asfloat(b.xyz); o.bright = asfloat(b.w);
    o.cone = c.x; o.type = c.y; o.size = asfloat(c.z); o.gleam = asfloat(c.w); o.clip = d.x; o.more = d.y; o.haze = d.z; o.held = d.w;
    return o;
}
Lamp lampWhole(uint i)
{
    uint at = OFF_LAMP + i * LAMP_SIZE;
    uint3 rgb = seen_.Load3(at + 16u), side = seen_.Load3(at + 80u);
    uint r2 = seen_.Load(at + 44u);
    uint4 e = seen_.Load4(at + 48u), g = seen_.Load4(at + 64u), beam = seen_.Load4(OFF_BEAM + i * 32u), looks = seen_.Load4(OFF_CLIP + i * 256u + 192u);
    uint2 beam1 = seen_.Load2(OFF_BEAM + i * 32u + 16u);
    Lamp o = lampOf(i);
    o.rgb = asfloat(rgb); o.side = asfloat(side); o.r2 = asfloat(r2); o.e = e; o.g = g; o.beam = beam; o.looks = looks; o.beam1 = beam1;
    return o;
}
float gapOf(Lamp o, float3 l)
{
    float gap = max(LAMP_GAP, float(o.held & 65535u) * 0.001);
    return o.held >> 21 ? max(gap, min(float(o.held >> 21) * 0.001 / max(-dot(l, o.axis), 0.2), LENT_FAR)) : gap;
}
float gapOf(uint i, float3 l) { return gapOf(lampOf(i), l); }

uint lampHere(uint4 low, uint4 high, uint j)
{
    uint k = j + 1u;
    uint4 v = select((k & 16u) != 0u, high, low);
    uint2 w = select((k & 8u) != 0u, v.zw, v.xy);
    return (select((k & 4u) != 0u, w.y, w.x) >> ((k & 3u) * 8u)) & 255u;
}
uint lampFar(uint j) { return seen_.Load(OFF_READY + 16400u + j * 4u); }
void loadLamps()
{
    uint2 v = seen_.Load2(OFF_READY + 16384u);
    gCount = v.x; gFarN = v.y;
    gLampMove = asfloat(seen_.Load3(80)) - gCam.position;
}



#define LENT_REACH 2.0
#define LENT_WAYS 12u
float lentBy(uint i, float3 o, float3 axis, uint type, uint cone)
{
    
    float low = type == 1u ? max(-f16tof32(cone >> 16) / max(f16tof32(cone & 65535u), 1e-4), 0.8) : 0.8;
    float3 t, k;
    frame(axis, t, k);
    float up = lerp(1.0, min(low, 1.0), (float(i) + 0.5) / float(LENT_WAYS)), side = sqrt(max(1.0 - up * up, 0.0)), phi = 2.39996323 * float(i), found = 0.0;
    RayDesc w = { o, 0.0, axis * up + (t * cos(phi) + k * sin(phi)) * side, LENT_REACH };
    [loop] for (uint met = 0u; met < 8u; met++)
    {
        QUERY(RAY_FLAG_NONE) q;
        if (isNear(o)) q.TraceRayInline(scene1, RAY_FLAG_NONE, LAMP_SEES, w);
        else q.TraceRayInline(scene, RAY_FLAG_NONE, LAMP_SEES, w);
        WALKS(q, 48u, solid(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics()))
        if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) break;
        if (!q.CommittedTriangleFrontFace() && glowing(recordWord(BLOCKER(q), 0) >> 22)) found = q.CommittedRayT() * up;
        w.TMin = q.CommittedRayT() + 0.002;
    }
    return found;
}
groupshared uint gsFarSoFar;
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void ready(uint lane : SV_GroupIndex)
{
    if (lane == 0u) gsFarSoFar = 0u;
    
    [unroll] for (uint none = 0u; none < 4u; none++) world.Store(OFF_SLOT + (lane + 64u * none) * 4u, 0xffffffffu);
    AllMemoryBarrierWithGroupSync();
    
    uint known = min(seen_.Load(76), 256u), copy = seen_.Load(OFF_GRID_OF);
    bool had = seen_.Load(OFF_READY + 16392u) == copy;
    [loop] for (uint k = 0; k < 4; k++)
    {
        uint i = lane + 64u * k, a = OFF_LAMP + i * LAMP_SIZE, to = readyAt(i);
        if (i >= known) break;
        uint4 p = world.Load4(a), c = world.Load4(a + 16), d = world.Load4(a + 32), e = world.Load4(a + 64); 
        float3 rgb = asfloat(c.xyz);
        uint type = c.w, half_ = e.x, flags = e.w;
        world.Store(OFF_SLOT + (e.z & 255u) * 4u, i);
        uint4 own = seen_.Load4(OFF_CLIP + i * 256u);
        float gleam = (flags & 3u) ? -1.0 : max(asfloat(own.y), 0.0);
        world.Store4(to, p);
        world.Store4(to + 16u, uint4(d.xyz, asuint(asfloat(world.Load(a + 92)) * felt(rgb) / max(lum(rgb), 1e-12))));
        world.Store4(to + 32u, uint4(type == 2u ? half_ : world.Load(a + 56), type, asuint(f16tof32(half_)), asuint(gleam)));
        uint held = (seen_.Load(OFF_CLIP + i * 256u + 208u) & 0x1fffffu) | (had ? lampHeld(i) & 0xffe00000u : 0u);
        world.Store4(to + 48u, uint4(own.x, own.z, own.w, held));
        if (!(own.x >> 16)) continue;
        uint at;
        InterlockedAdd(gsFarSoFar, 1u, at);
        world.Store(OFF_READY + 16400u + at * 4u, i);
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u) world.Store4(OFF_READY + 16384u, uint4(known, gsFarSoFar, copy, had ? 1u : 0u));
}


groupshared uint gsLent[5], gsPane[5];
[RootSignature(RS)]
[numthreads(60, 1, 1)]
void lent(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    uint which = lane / LENT_WAYS, i = group.x * 5u + which, a = OFF_LAMP + i * LAMP_SIZE;
    if (lane < 5u) { gsLent[lane] = 0u; gsPane[lane] = 0u; }
    GroupMemoryBarrierWithGroupSync();
    uint2 has = seen_.Load2(OFF_READY + 16392u);
    
    [branch] if (!has.y && i < min(seen_.Load(76), 256u) && (lampHeld(i) & 0x20000u) && (world.Load(a + 28u) & 1u))
    {
        header();
        float3 from = asfloat(world.Load3(a)) + asfloat(seen_.Load3(80)) - gCam.position;
        float found = lentBy(lane % LENT_WAYS, from, asfloat(world.Load3(a + 32u)), world.Load(a + 28u), world.Load(a + 56u));
        if (found > 0.0) { InterlockedAdd(gsLent[which], 1u); InterlockedMax(gsPane[which], uint((found + 0.02) * 1000.0)); }
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < 5u && gsLent[lane] * 3u >= LENT_WAYS) world.InterlockedOr(readyAt(group.x * 5u + lane) + 60u, min(gsPane[lane], 2047u) << 21);
    tellWrong();
}

static float gNear = 0.0;



float3 lifted(float3 v, float3 n)
{
    float h = dot(v, n);
    return gNear > 0.0 && h > 0.0 ? v + n * (sqrt(h * h + gNear) - h) : v;
}

static float gClose = 0.01;

float window(float d2, float inv)
{
    float x = d2 * inv, w = saturate(1.0 - x * x);
    return w * w;
}

float clipped(Lamp o, float3 p)
{
    uint c = o.clip, many = min(c & 255u, 11u);
    if ((c & 511u) == 0u) return 1.0;
    float3 v = p - o.at;
    float open = 1.0;
    
    [loop] for (uint k = 0; k < many; k += 4u)
    {
        uint at = OFF_CLIP + o.i * 256u + 16u + k * 16u;
        float4 a = asfloat(seen_.Load4(at)), b = asfloat(seen_.Load4(at + 16u)), e = asfloat(seen_.Load4(at + 32u)), f = asfloat(seen_.Load4(at + 48u));
        float4 x = saturate(float4(dot(v, a.xyz), dot(v, b.xyz), dot(v, e.xyz), dot(v, f.xyz)) + float4(a.w, b.w, e.w, f.w));
        x = select(k + uint4(0u, 1u, 2u, 3u) < many, x, 1.0);
        x *= x;
        open *= x.x * x.y * (x.z * x.w);
    }
    return (c & 256u) ? 1.0 - open : open;
}

float doors(float3 side, uint half_, uint w28, uint w40, float3 v, float3 axis)
{
    float3 up = cross(axis, side);
    float x = -dot(v, side), y = -dot(v, up), sx = x >= 0.0 ? 1.0 : -1.0, sy = y >= 0.0 ? 1.0 : -1.0;
    float3 e = -v - up * y - side * (sx * f16tof32(half_)), k = -v - side * x - up * (sy * f16tof32(half_ >> 16));
    float p = saturate(-sx * dot(side, e) * rsqrt(max(dot(e, e), 1e-12)) * f16tof32(w28) + f16tof32(w28 >> 16));
    float q = saturate(-sy * dot(up, k) * rsqrt(max(dot(k, k), 1e-12)) * f16tof32(w40) + f16tof32(w40 >> 16));
    return p * p * (3.0 - 2.0 * p) * q * q * (3.0 - 2.0 * q);
}
float doors(uint i, float3 v, float3 axis)
{
    uint a = OFF_LAMP + i * LAMP_SIZE;
    return doors(asfloat(seen_.Load3(a + 80u)), seen_.Load(a + 64u), seen_.Load(a + 56u), seen_.Load(OFF_BEAM + i * 32u + 16u), v, axis);
}
float doors(Lamp o, float3 v) { return doors(o.side, o.g.x, o.e.z, o.beam1.x, v, o.axis); } 
float share(Lamp o) { return f16tof32(o.clip >> 16); }
float share(uint i) { return f16tof32(lampClip(i) >> 16); }

float guess(Lamp o, float3 p, float3 n)
{
    float3 v = o.at - p;
    if (o.type == 2u) { float len = 0.5 * f16tof32(o.cone >> 16); v += o.axis * clamp(-dot(v, o.axis), -len, len); }
    float d2 = dot(v, v), w = window(d2, o.reach);
    if (w <= 0.0) return 0.0;
    v = lifted(v, n); d2 = dot(v, v);
    float3 l = v * rsqrt(max(d2, 1e-8));
    float side = saturate(dot(n, l) + (o.type == 2u ? 0.3 : 0.0));
    float value = o.bright * w * side / (d2 + gClose);
    if (o.type == 1u)
    {
        float c = saturate(-dot(l, o.axis) * f16tof32(o.cone & 65535u) + f16tof32(o.cone >> 16));
        value *= c * c;
    }
    else if (o.type == 3u) { value *= saturate(-dot(l, o.axis)); if (value > 0.0) value *= doors(o.i, v, o.axis); }
    return value > 0.0 ? value * clipped(o, p) : 0.0;
}
float guess(uint i, float3 p, float3 n) { return guess(lampOf(i), p, n); }

float3 guesses(Lamp o, float3 p, float3 n, float3 m, float3 c)
{
    float3 v = o.at - p;
    if (o.type == 2u) { float len = 0.5 * f16tof32(o.cone >> 16); v += o.axis * clamp(-dot(v, o.axis), -len, len); }
    float d2 = dot(v, v), w = window(d2, o.reach);
    if (w <= 0.0) return 0.0;
    float3 l = v * rsqrt(max(d2, 1e-8)), side = saturate(float3(dot(n, l), dot(m, l), dot(c, l)) + (o.type == 2u ? 0.3 : 0.0));
    if (!any(side > 0.0)) return 0.0;
    float value = o.bright * w / (d2 + gClose);
    if (o.type == 1u)
    {
        float k = saturate(-dot(l, o.axis) * f16tof32(o.cone & 65535u) + f16tof32(o.cone >> 16));
        value *= k * k;
    }
    else if (o.type == 3u) { value *= saturate(-dot(l, o.axis)); if (value > 0.0) value *= doors(o.i, v, o.axis); }
    return value > 0.0 ? side * (value * clipped(o, p)) : 0.0;
}


float3 beam(Lamp o, float3 v, float3 l, float d2)
{
    uint type = o.type;
    uint4 b = o.beam;
    if (b.x == 0u || type == 3u) return 1.0;
    float3 axis = o.axis, side = o.side, across = cross(axis, side), t;
    uint slot = min(b.x, NOTHING);
    if (!(type == 1u ? isFlat(slot, IS_LAMP) : isRound(slot, IS_LAMP))) return 1.0;
    if (type == 1u)
    {
        uint2 w = o.beam1;
        float along = dot(axis, v), scale = 0.5 * f16tof32(w.x & 65535u) / max(f16tof32(w.x >> 16), 1e-6);
        if (!(along < -1e-5)) return 0.0;
        float2 uv = scale * float2(f16tof32(w.y & 65535u) * dot(across, v), -f16tof32(w.y >> 16) * dot(side, v)) / along + 0.5;
        Texture2D<float4> flat_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
        t = flat_.SampleLevel(wrapLinear, saturate(uv), 0.0).rgb;
    }
    else
    {
        TextureCube<float4> round_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
        t = round_.SampleLevel(wrapLinear, float3(dot(across, l), -dot(side, l), dot(axis, l)), 0.0).rgb;
    }
    if (!all(isfinite(t))) return 1.0;
    if (b.w & 0xffffffu) t = saturate(float3(b.w & 255u, (b.w >> 8) & 255u, (b.w >> 16) & 255u) / 255.0 + 1.0 - t.y) * t.x;
    return lerp(t, 1.0, saturate(f16tof32(b.y & 65535u) * d2 + asfloat(b.z)));
}


float3 lampLight(Lamp o, float3 p, float3 n, float least, out float3 l, out float distance, out float cosine)
{
    float3 centre = o.at, axis = o.axis, rgb = o.rgb;
    float r2 = o.r2;
    uint4 e = o.e, g = o.g;
    uint type = o.type;
    float3 v = centre - p;
    if (type == 2u)
    {
        float len = f16tof32(g.x >> 16);
        float s = clamp(dot(p - centre, axis), -0.5 * len, 0.5 * len);
        v += axis * s;
    }
    float d2 = dot(v, v);
    distance = sqrt(d2);
    l = v / max(distance, 1e-4);
    float fade = saturate(d2 * asfloat(e.y) + asfloat(e.x)) * window(d2, o.reach);
    
    float3 to = l;
    [branch] if (gNear > 0.0) { v = lifted(v, n); d2 = dot(v, v); to = v * rsqrt(max(d2, 1e-8)); }
    cosine = saturate(dot(n, to));
    float faces = max(cosine, least), near = gClose, value = fade * faces * r2 / (d2 + near);
    if (type == 1u)
    {
        float3 to_ = v + axis * (float(o.more >> 24) / 255.0);
        value = fade * faces * r2 / (dot(to_, to_) + r2 + near);
        float c = saturate(-dot(to, axis) * f16tof32(e.z & 65535u) + f16tof32(e.z >> 16));
        float c2 = c * c;
        value *= c * (c2 * c2 * (3.0 - 2.0 * c2) + c - c2);
        float along = -dot(v, axis);
        float t = saturate(max(0.0, along - f16tof32(e.w >> 16)) * f16tof32(e.w & 65535u));
        float width = lerp(f16tof32(g.y >> 16), f16tof32(g.y & 65535u), t * t * (3.0 - 2.0 * t));
        float x = saturate(width * length(v + axis * along));
        value *= 1.0 - x * x * (3.0 - 2.0 * x);
    }
    else if (type == 3u)
    {
        
        float facing = saturate(-dot(to, axis));
        value = fade * faces * min(r2 * facing / (d2 + 0.25 * r2 + near), 6.2831853) * INV_PI;
        value *= doors(o, v);
    }
    if (!(value > 0.0)) return 0.0;
    value *= clipped(o, p);
    
    if (o.clip & 2048u) { float b = max(-l.z, 0.0); rgb *= b * b * b * exp(-float3(0.35, 0.07, 0.04) * distance); }
    return rgb * value * max(beam(o, v, to, d2), 0.0);
}
float3 lampLight(uint i, float3 p, float3 n, float least, out float3 l, out float distance, out float cosine) { return lampLight(lampWhole(i), p, n, least, l, distance, cosine); }

float3 lampNear(Lamp o, float3 p)
{
    float len = o.type == 2u ? 0.5 * f16tof32(o.cone >> 16) : 0.0;
    return o.at + o.axis * clamp(dot(p - o.at, o.axis), -len, len);
}
float3 lampNear(uint i, float3 p) { return lampNear(lampOf(i), p); }
float3 lampLight(Lamp o, float3 p, float3 n, out float3 l, out float distance) { float cosine; return lampLight(o, p, n, 0.0, l, distance, cosine); }
float3 lampLight(uint i, float3 p, float3 n, out float3 l, out float distance) { float cosine; return lampLight(lampWhole(i), p, n, 0.0, l, distance, cosine); }


float cloudAt(float3 p)
{
    uint3 k = seen_.Load3(368);
    float4 x = asfloat(seen_.Load4(320)), y = asfloat(seen_.Load4(336)), w = asfloat(seen_.Load4(352)), q = float4(p, 1.0);
    if (k.z == 0u) return 1.0;
    float2 uv = float2(dot(x, q), dot(y, q));
    float cz = dot(w, q), edge = 1.0;
    float3 s = 0;
    float2 side = abs(uv * 2.0 - 1.0);
    if (all(side <= 1.0))
    {
        float2 at = uv * float(CLOUD_N) - 0.5, f = frac(at);
        int2 base = int2(floor(at));
        [unroll] for (uint i = 0; i < 4; i++)
        {
            uint2 c = uint2(clamp(base + int2(i & 1u, i >> 1), 0, int(CLOUD_N) - 1));
            uint2 v = seen_.Load2(OFF_CLOUD + (c.y * CLOUD_N + c.x) * 8u);
            s += float3(f16tof32(v.x), f16tof32(v.x >> 16), f16tof32(v.y)) * (((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y));
        }
        edge = saturate(10.0 * (max(side.x, side.y) - 0.9));
    }
    float depth = min(s.z, max(0.0, s.y * cz - s.x));
    float through = lerp(saturate(exp2(-1.442695 * depth) + asfloat(k.y)), asfloat(k.x), edge);
    return isfinite(through) ? saturate(through) : 1.0;
}
static uint gLit;

bool reaches(uint i, float3 c)
{
    const float r = 0.8661 * GRID_M;
    float3 v = c - lampA(i).xyz, axis = lampB(i).xyz;
    uint type = lampC(i).y;
    if (type == 2u) { float len = 0.5 * f16tof32(lampC(i).x >> 16); v -= axis * clamp(dot(v, axis), -len, len); }
    float d2 = dot(v, v), d = max(sqrt(d2) - r, 0.0), along = dot(v, axis);
    if (d * d * lampA(i).w >= 1.0) return false;
    if (type == 1u)
    {
        float a = f16tof32(lampC(i).x & 65535u), cut = a > 0.0 ? -f16tof32(lampC(i).x >> 16) / a : 0.0;
        if (cut > 0.0 && cut < 1.0 && sqrt(max(d2 - along * along, 0.0)) * cut - along * sqrt(1.0 - cut * cut) > r) return false;
    }
    else if (type == 3u && along < -r) return false;
    return true;
}



#define GRID_HELD 31u
#define GRID_SURE 24u
float promise(uint i, float3 c)
{
    float3 v = c - lampA(i).xyz, axis = lampB(i).xyz;
    if (lampC(i).y == 2u) { float len = 0.5 * f16tof32(lampC(i).x >> 16); v -= axis * clamp(dot(v, axis), -len, len); }
    float d = max(length(v) - 0.8661 * GRID_M, 0.0);
    return lampB(i).w * share(i) * window(d * d, lampA(i).w) / (d * d + 0.25);
}
void hold(inout uint held[8], uint at, uint i)
{
    uint k = at + 1u, bit = (k & 3u) * 8u;
    held[k >> 2] = (held[k >> 2] & ~(255u << bit)) | (i << bit);
}


uint4 gridFor() { return uint4(seen_.Load(OFF_GRID_OF), asuint(gCam.position)); }

void gridMade() { world.Store4(OFF_GRID_OF + 16u, gridFor()); }
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void grid(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    if (id.x >= uint(GRID_N.x) || id.y >= uint(GRID_N.y * GRID_N.z) || all(seen_.Load4(OFF_GRID_OF + 16u) == gridFor())) return;
    loadLamps();
    uint3 c = uint3(id.x, id.y % uint(GRID_N.y), id.y / uint(GRID_N.y));
    float3 middle = (float3(int3(c) - GRID_N / 2) + 0.5) * GRID_M;
    uint index = id.y * uint(GRID_N.x) + id.x, seed = hash32(index ^ hash32(gTick)), n = 0u;
    uint held[8] = { 0u, 0u, 0u, 0u, 0u, 0u, 0u, 0u };
    [loop] for (uint i = 0; i < gCount; i++)
    {
        if (!(lampClip(i) >> 16) || !reaches(i, middle)) continue;
        if (n < GRID_HELD) hold(held, n, i);
        n++;
    }
    if (n > GRID_HELD)
    {
        float most[GRID_SURE];
        uint who[GRID_SURE], have = 0u, least_ = 0u, rest = 0u, j;
        [unroll] for (j = 0u; j < GRID_SURE; j++) { most[j] = 0.0; who[j] = 0u; }
        [loop] for (uint i = 0; i < gCount; i++)
        {
            if (!(lampClip(i) >> 16) || !reaches(i, middle)) continue;
            float gives = promise(i, middle);
            uint other = i;
            bool full = have == GRID_SURE;
            if (!full || gives > most[least_])
            {
                uint to = full ? least_ : have;
                other = who[to];
                who[to] = i; most[to] = gives;
                if (!full) have++;
                least_ = 0u;
                [loop] for (j = 1u; j < GRID_SURE; j++) if (most[j] < most[least_]) least_ = j;
            }
            if (!full) continue;
            uint at = rest;
            if (rest >= GRID_HELD - GRID_SURE) { seed = hash32(seed); at = seed % (rest + 1u); }
            rest++;
            if (at < GRID_HELD - GRID_SURE) hold(held, GRID_SURE + at, other);
        }
        [loop] for (j = 0u; j < GRID_SURE; j++) hold(held, j, who[j]);
    }
    held[0] |= min(n, 255u);
    world.Store4(OFF_GRID + index * 32u, uint4(held[0], held[1], held[2], held[3]));
    world.Store4(OFF_GRID + index * 32u + 16u, uint4(held[4], held[5], held[6], held[7]));
}



static float gWorth = 0.0;
#define WORTH_LEAST 0.004




#define GLINT_MOST 8.0
static float gShine = 0.0;
static float3 gShineTo, gShineF0, gGlints;
static bool gSunApart = false; 

float3 slanted(float3 f0, float vh) { return f0 + (max(saturate(50.0 * max(f0.x, max(f0.y, f0.z))), f0) - f0) * pow(1.0 - vh, 5.0); }
float3 glint(float3 n, float3 l, float wide)
{
    float3 h = normalize(l + gShineTo);
    float a = min(gShine + wide, 1.0), a2 = a * a, nh = saturate(dot(n, h)), nl = saturate(dot(n, l)), nv = max(dot(n, gShineTo), 1e-3), e = nh * nh * (a2 - 1.0) + 1.0;
    float both = nl * sqrt(a2 + (1.0 - a2) * nv * nv) + nv * sqrt(a2 + (1.0 - a2) * nl * nl);
    float3 v = slanted(gShineF0, saturate(dot(l, h))) * min(a2 * INV_PI / max(e * e, 1e-12) * 0.5 / max(both, 1e-4), GLINT_MOST);
    return all(isfinite(v)) ? v : 0.0;
}

static float3 gEye;           
static float gEyeWide = 0.0;  
#define LENS_NEAR 0.35
#define LAMP_ITSELF 0.15 

float standsFor(uint i, float3 from)
{
    float3 l; float away, cosine;
    float its = lum(lampLight(i, from, 0.0, 1.0, l, away, cosine)), all_ = lum(asfloat(seen_.Load3(OFF_LAMP + i * LAMP_SIZE + 16u))) * asfloat(seen_.Load(OFF_LAMP + i * LAMP_SIZE + 44u)) / max(away * away, 1e-4);
    if (lampC(i).y == 3u) all_ *= INV_PI;
    its = saturate(its / max(all_, 1e-20)) * saturate(abs(lampR(i).y));
    return isfinite(its) ? its : 0.0;
}
float highlights(float spread_) { return smoothstep(0.02, 0.06, spread_); } 



float ownLight(Lamp o, float3 place)
{
    float away = gEyeWide > 0.02 ? distance(lampNear(o, place), place) : LENS_NEAR;
    return away < LENS_NEAR ? standsFor(o.i, gEye) * highlights(gEyeWide) * (1.0 - smoothstep(LAMP_ITSELF, LENS_NEAR, away)) : 0.0;
}



bool ownGlass(Lamp o, float dist, float3 l) { return dist <= gapOf(o, l); }
static bool gOtherSide = false; 

float3 ownLights(float3 place, float3 n, float near, float3 all_)
{
    uint cell = gEyeWide > 0.02 ? gridAt(place) : 0u;
    if (!cell) return 0.0;
    uint4 low = world.Load4(cell), high = world.Load4(cell + 16u);
    uint count = min(low.x & 255u, GRID_SURE);
    float3 v = 0.0;
    [loop] for (uint j = 0u; j < count; j++)
    {
        Lamp o = lampOf(lampHere(low, high, j));
        float3 to = lampNear(o, place) - place, l;
        if (!(dot(to, to) < LENS_NEAR * LENS_NEAR) || !(dot(to, n) > 0.0)) continue;
        gNear = near;
        float away;
        float3 its = lampLight(o.i, place, n, l, away) * share(o);
        gNear = 0.0;
        if (all(isfinite(its))) v += its * ownLight(o, place);
    }
    return min(v, all_);
}



template<uint MOST> float3 direct(float3 p, float3 n, uint turns, float near)
{
    float close = gClose;
    gClose = 1e-4; gNear = near + (gMirrored ? 1e-4 : 0.01);
    
    uint count = min(gFarN, 256u), cell = gridAt(p);
    uint4 low = world.Load4(cell), high = world.Load4(cell + 16u), sun = seen_.Load4(48); 
    float many = 1.0;
    if (cell)
    {
        uint n = low.x & 255u;
        count = min(n, GRID_HELD);
        if (n > GRID_HELD) many = float(n - GRID_SURE) / float(GRID_HELD - GRID_SURE);
    }
    float3 e = 0;
    float3 o = p + n * 0.012;
    float3 s = asfloat(sun.xyz);
    float c = dot(n, s);
    if (sun.w && c > 0.0 && sunny(o, gMirrored ? inSun(s) : s))
    {
        float3 v = asfloat(seen_.Load3(64)) * (c * cloudAt(p + gCam.position - asfloat(seen_.Load3(80)))) * panes();
        e += v;
        if (gShine > 0.0 && !gSunApart) gGlints += v * glint(n, s, 0.0);
        gLit |= 1u;
    }
    
    float total = 0.0, u[MOST], chosen[MOST], stands[MOST];
    uint pick[MOST], t;
    [unroll] for (t = 0u; t < MOST; t++) { pick[t] = 0xffffffffu; chosen[t] = 0.0; stands[t] = 1.0; u[t] = t < turns ? min((float(t) + rnd()) / float(turns), 0.99999994) : 1.0; }
    
    for (uint j = 0u; j < count; j += 2u)
    {
        uint2 those = uint2(lampHere(low, high, j), lampHere(low, high, j + 1u));
        [branch] if (!cell) those = uint2(lampFar(j), lampFar(j + 1u));
        Lamp two[2] = { lampOf(min(those.x, 255u)), lampOf(min(those.y, 255u)) };
        [unroll] for (uint half_ = 0u; half_ < 2u; half_++)
        {
            if (j + half_ >= count) continue;
            float for_ = j + half_ >= GRID_SURE ? many : 1.0, w = guess(two[half_], p, n) * share(two[half_]) * for_; 
            if (w <= 0.0) continue;
            total += w;
            float q = w / total;
            [unroll] for (t = 0u; t < MOST; t++)
            {
                if (u[t] < q) { pick[t] = two[half_].i; chosen[t] = w; stands[t] = for_; u[t] = u[t] / q; }
                else u[t] = (u[t] - q) / max(1.0 - q, 1e-6);
                u[t] = min(u[t], 0.99999994);
            }
        }
    }
    [loop] for (t = 0u; t < min(turns, MOST); t++)
    {
        if (pick[t] == 0xffffffffu) continue;
        float3 l; float dist;
        Lamp lamp = lampWhole(pick[t]);
        float3 v = lampLight(lamp, p, n, l, dist) * (share(lamp) * total * stands[t] / (chosen[t] * float(turns)));
        gLit |= 4u;
        if (!any(v > 0.0) || !all(isfinite(v))) continue;
        v *= 1.0 - ownLight(lamp, p);
        if (gOtherSide && ownGlass(lamp, dist, l)) continue;
        float often = gWorth > 0.0 ? min(lum(v) * gWorth / WORTH_LEAST, 1.0) : 1.0;
        if (often < 1.0 && rnd() >= often) continue;
        if (clearToLamp(o, l, max(dist - gapOf(lamp, l), 0.01)))
        {
            v *= panes();
            e += v / often; gLit |= 2u;
            if (gShine > 0.0) gGlints += v / often * glint(n, l, lamp.size / (3.0 * max(dist, 0.05)));
        }
    }
    gNear = 0.0; gClose = close;
    return e;
}
#ifdef LENSES


#define LENS_THROUGH 2.0 
float3 lens(Hit h, float3 a)
{
    uint cell = gridAt(h.position);
    if (!cell) return 0.0;
    uint4 low = world.Load4(cell), high = world.Load4(cell + 16u);
    uint count = min(low.x & 255u, GRID_SURE);
    float3 light = 0.0;
    float close = gClose;
    [loop] for (uint j = 0u; j < count; j++)
    {
        uint i = lampHere(low, high, j);
        float3 to = lampNear(i, h.position) - h.position, l;
        float d2 = dot(to, to), away;
        if (!(d2 < LENS_NEAR * LENS_NEAR) || !(dot(to, h.normal) < -0.3 * sqrt(d2))) continue;
        gClose = 1e-3;
        float3 v = lampLight(i, h.position, -h.normal, l, away);
        gClose = close;
        
        if (!any(v > 0.0) || !all(isfinite(v)) || (away > 0.12 && !clear(h.position - h.normal * 0.03, l, away - 0.1))) continue;
        light += v;
    }
    return light * a * (LENS_THROUGH * INV_PI);
}
#endif



float highlightHas(float3 place, float3 n, float3 from, float spread_)
{
    if (!(spread_ > 0.01)) return 0.0;
    uint cell = gridAt(place);
    if (!cell) return 0.0;
    uint4 low = world.Load4(cell), high = world.Load4(cell + 16u);
    uint count = min(low.x & 255u, GRID_SURE);
    float most = 0.0;
    [loop] for (uint j = 0u; j < count; j++)
    {
        uint i = lampHere(low, high, j);
        float3 to = lampNear(i, place) - place;
        if (dot(to, to) < LENS_NEAR * LENS_NEAR && dot(to, n) < 0.0) most = max(most, standsFor(i, from));
    }
    return most * highlights(spread_);
}
float3 skyLight(float3 d)
{
    float2 at = octEncode(normalize(float3(d.xy, max(d.z, 0.012)))) * float(SKY_N) + rnd2() - 1.0;
    uint2 q = (uint2)clamp(int2(floor(at + 0.5)), 0, int(SKY_N) - 1);
    float3 v = unpackHalf4(seen_.Load2(OFF_SKY + (q.y * SKY_N + q.x) * 8u)).rgb;
    return d.z >= 0.0 ? v : v * 0.35;
}

float skyNear(float3 o)
{
    uint2 said = seen_.Load2(OFF_THEIRS);
    float2 near_ = asfloat(seen_.Load2(OFF_THEIRS + 64u));
    if (!AIRED || said.y != 1u || gTick - said.x > 8u || !(near_.y > 0.0)) return 1.0;
    return lerp(near_.x, 1.0, saturate(length(o) / near_.y));
}




void airOn(float3 o, float3 d, float away, bool up, float open, out float3 left, out float3 own)
{
    left = 1.0; own = 0.0;
    if (!AIRED || !airThere(gTick)) return;
    float4 counts_ = asfloat(seen_.Load4(OFF_THEIRS + 48u));
    float much = saturate((up ? asfloat(seen_.Load(OFF_THEIRS + 40u)) : away) * counts_.x + counts_.y) * saturate(length(o) * counts_.z + counts_.w);
    if (!up) much *= max(open, smoothstep(40.0, 120.0, away));
    if (!(much > 0.0)) return;
    airWay(o + gCam.position, d, away, up, left, own);
    left = lerp(1.0, left, much); own *= much;
}

float3 aired(float3 o, float3 d, float away, float3 light, float open)
{
    if (away == 5000.0) return light;
    float3 left, own;
    airOn(o, d, away, away > 5000.0, open, left, own);
    if (away > 5000.0) light *= skyNear(o);
    return light * left + own;
}


float3 cover(uint2 id, float3 at, float z)
{
    uint4 its = seen_.Load4(OFF_COVER);
    uint high = viewOf(its.y), mask = viewOf(its.z), marks = viewOf(its.w);
    if (!COVER || gTick - its.x > 2u || !(flatBy(high, kindOf(high), IS_ROW) && flatBy(mask, kindOf(mask), IS_ROW) && flatBy(marks, kindOf(marks), IS_ROW))) return 1.0;
    Texture2D<float4> heights = ResourceDescriptorHeap[high], covered = ResourceDescriptorHeap[mask];
    Texture2D<uint2> marked = ResourceDescriptorHeap[marks];
    float4 rule = asfloat(seen_.Load4(OFF_COVER + 16u)), far_ = asfloat(seen_.Load4(OFF_COVER + 32u)), to = asfloat(seen_.Load4(OFF_COVER + 64u));
    float3 near_ = asfloat(seen_.Load3(OFF_COVER + 48u));
    float2 uv = saturate(at.xy * to.xy + to.zw), ground = asfloat(seen_.Load2(OFF_COVER + 80u));
    float there = covered.SampleLevel(wrapLinear, uv, 0.0).x, above = at.z - lerp(ground.x, ground.y, heights.SampleLevel(wrapLinear, uv, 0.0).x) - far_.w;
    float open_ = saturate(above / rule.z - there), strong = saturate(there * rule.w);
    float near = saturate(1.0 - float((marked.Load(int3(id, 0)).y >> 3) & 1u) - saturate(z * rule.x + rule.y));
    float3 left = 1.0 - (1.0 - lerp(far_.xyz, near_, near)) * ((1.0 - open_) * strong);
    return all(isfinite(left)) ? clamp(left, 0.0, 4.0) : 1.0;
}



void mistKept()
{
    uint4 had = seen_.Load4(OFF_MIST);
    uint side = had.y & 1u, how = MIST_STAYS;
    MistCamera is = mistPictures(gTick), was = mistFrom(mistCameraAt(side));
    float turned = max(length(is.x - was.x) / length(is.x), max(length(is.y - was.y) / length(is.y), length(is.z - was.z) / length(is.z)));
    if (had.x + 1u != gTick || AGED || !(was.exposure > 0.0) || !(turned < 0.5) || !(distance(is.position, was.position) < 5.0)) how = MIST_ANEW;
    else [loop] for (uint i = 0u; i < 18u && how == MIST_STAYS; i++)
    {
        float2 uv = float2(i % 3u, (i / 3u) % 3u) * 0.5;
        float deep = i < 9u ? 6.0 : 60.0;
        float3 off = mistPlace(was, mistWay(is, uv) * deep + (is.position - was.position)) - float3(uv * float2(MIST_X, MIST_Y), mistSlice(deep));
        if (!all(abs(off) < 0.5)) how = MIST_MOVED;
    }
    if (how != MIST_STAYS)
    {
        side ^= 1u;
        uint from = OFF_CAM + (gTick & 1u) * 96u, to = mistCameraAt(side);
        [unroll] for (uint k = 0u; k < 4u; k++) world.Store4(to + k * 16u, world.Load4(from + k * 16u));
    }
    world.Store4(OFF_MIST, uint4(gTick, side, had.z, how));
}
[RootSignature(RS)]
[numthreads(1, 1, 1)]
void settings()
{
    header();
    if (FINE) mistKept();
    world.Store(380, asuint(cloudAt(0.0)));
    world.Store(OFF_PATH + 392u, 15u | (ALIKE ? 16u : 0u) | (WET ? 32u : 0u));
    world.Store4(OFF_PATH + 464u, seen_.Load4(OFF_PATH + 440u));
    world.Store(OFF_PATH + 480u, seen_.Load(OFF_PATH + 456u));
    world.Store4(OFF_PATH + 440u, 0);
    world.Store(OFF_PATH + 456u, 0);
    uint2 sum = seen_.Load2(704);
    float level = sum.y > 16u ? exp2(float(sum.x) / (256.0 * float(sum.y)) - 24.0) : 0.05;
    world.Store(112, leftOut);
    world.Store(124, asuint(level));
    world.Store2(720, sum);
    world.Store2(704, 0);
    [unroll] for (uint i = 0; i < 4; i++) world.Store4(OFF_CNT + 16u * i, 0);
    world.Store(OFF_CNT + 24u, seen_.Load(OFF_SPOTS) | seen_.Load(OFF_SPOTS + 4u) << 16); 
    world.Store4(OFF_SPOTS, uint4(0u, 0u, seen_.Load2(OFF_SPOTS)));
    world.Store2(OFF_SUNS, uint2(0u, world.Load(OFF_SUNS)));
    world.Store(OFF_CNT + 40u, world.Load(OFF_SUNS + 4u)); 
    world.Store(OFF_SHOWN + 92u, 0u); 
    
    
    uint2 lamps = seen_.Load2(984);
    float change = lamps.y > 0u ? float(lamps.x) / float(lamps.y) : 0.0, before = asfloat(seen_.Load(992));
    
    
    
    float usual = asfloat(seen_.Load(OFF_CACHE + 64u));
    if (!(usual >= 0.0) || usual > 1.0) usual = 0.0;
    world.Store(OFF_CACHE + 64u, asuint(lerp(usual, change, 1.0 / 24.0)));
    change = max(change - 1.5 * usual, 0.0);
    uint4 sun = seen_.Load4(48), old = seen_.Load4(OFF_CACHE + 32u);
    float3 rgb = sun.w ? asfloat(seen_.Load3(64)) : 0.0, was = old.w ? asfloat(seen_.Load3(OFF_CACHE + 48u)) : 0.0;
    float most = lum(max(rgb, was)), jump = most > 0.0 ? lum(abs(rgb - was)) / most : 0.0;
    if (sun.w && old.w) jump = max(jump, 8.0 * distance(asfloat(sun.xyz), asfloat(old.xyz)));
    if (jump > 0.05) change = max(change, saturate(jump));
    if (JUMPED) change = 1.0;
    world.Store4(OFF_CACHE + 32u, sun);
    world.Store3(OFF_CACHE + 48u, asuint(rgb));
    if (!(before >= 0.0) || before > 4.0) before = 0.0;
    change = max(change, before * 0.85);
    world.Store(992, asuint(change));
    world.Store2(984, 0);
    world.Store4(OFF_CACHE, uint4(0u, 0u, seen_.Load2(OFF_CACHE)));
    world.Store2(OFF_RAYS, uint2(0u, seen_.Load(OFF_RAYS)));
    Camera c = camera(gTick), k = camera(gTick ^ 1u);
    float moved = max(length(c.x - k.x) / length(c.x), max(length(c.y - k.y) / length(c.y), length(c.z - k.z) / length(c.z)));
    
    
    bool other = !(moved < 0.5) || !(distance(c.position, k.position) < 5.0);
    world.Store4(OFF_RAYS + 16u, uint4(0u, 0u, 0u, other ? 0u : seen_.Load(OFF_RAYS + 24u)));
}




float silhouette(uint instance, float3 p)
{
    uint4 v = seen_.Load4(OFF_SILH);
    if (!pictures() || !all(stand4(v.xzxz, gTick))) return -1.0;
    ByteAddressBuffer sorts = ResourceDescriptorHeap[v.x], rows = ResourceDescriptorHeap[v.z];
    uint sort = ((instance >> 10) & 8191u) * 68u + v.y;
    uint row = ((sorts.Load(sort + 60u) >> 16) + (instance & 1023u)) * 32u + v.w, picture = sorts.Load(sort + 48u);
    float4 x = asfloat(rows.Load4(row)), y = asfloat(rows.Load4(row + 16u));
    picture = flatOf(picture, IS_CUT);
    float2 uv = float2(dot(x, float4(p, 1.0)), dot(y, float4(p, 1.0)));
    if (!all(isfinite(uv))) return -1.0;
    Texture2D<float4> t = ResourceDescriptorHeap[NonUniformResourceIndex(picture)];
    return t.SampleLevel(wrapLinear, uv, 0.0).y;
}

bool solidShadow(uint record, uint prim, float2 bary, uint instance, float3 p)
{
    Thing t = thingOf(record);
    if (t.head.y & 32u) { float s = silhouette(instance, p); return s >= 0.0 && s >= t.least; }
    if (t.head.x & SEE_THROUGH) return false;
    bool leaf = (t.head.x & 7u) == 3u, none = viewOf(t.its.x) == 0u;
    if (!leaf && (none || !cutOut(t))) return true;
    
    if (none) return false;
    return filled(t, prim, bary, leaf, leaf ? 0.0 : 1.0, max(t.least, leaf ? 0.05 : 0.1));
}



static bool gSunRays; 
bool stopsSun(uint record, uint prim, float2 bary, bool front, uint instance, float3 p)
{
    Thing t = thingOf(record);
    if (t.head.y & 32u) { float s = silhouette(instance, p); return s >= 0.0 && s >= t.least; }
    bool leaf = (t.head.x & 7u) == 3u;
    uint slot = viewOf(t.its.x);
    if (slot == 0u) return false;
    if ((t.head.x & 245760u) || !(t.least > 0.0)) return leaf && isFlat(slot, IS_CUT);
    
    if (!leaf && ((t.head.x & SEE_THROUGH) || !(front || (t.head.x & 256u)))) return false;
    return filled(t, prim, bary, true, 0.0, t.least); 
}

static uint gBlocker; 
static bool gBlockerFront; 
float block(uint which, uint mask, float3 o, float3 d, float tmin, float tmax)
{
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_NONE) q;
    if (which) q.TraceRayInline(scene1, RAY_FLAG_NONE, mask, r);
    else q.TraceRayInline(scene, RAY_FLAG_CULL_BACK_FACING_TRIANGLES, mask, r);
    uint n = 0;
    while (q.Proceed())
    {
        if (++n > 64u) { q.Abort(); break; }
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE)
        {
            uint record = ((q.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CandidateGeometryIndex()) * 116u;
            float3 at = o + d * q.CandidateTriangleRayT();
            if (gSunRays ? stopsSun(record, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateTriangleFrontFace(), q.CandidateInstanceID(), at)
                         : solidShadow(record, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateInstanceID(), at)) q.CommitNonOpaqueTriangleHit();
        }
    }
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return -1.0;
    gBlocker = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u;
    gBlockerFront = q.CommittedTriangleFrontFace();
    return q.CommittedRayT();
}
bool isPerson() { return (recordWord(gBlocker, 0) & 7u) == 1u; }



#define THIN_DEEP 0.1
float behindThin(float3 p, float3 n, float from, bool plant)
{
    if (!isNear(p) || !(from < THIN_DEEP)) return from;
    uint own = !plant && block(1u, LAMP_SEES, p + n * 0.04, -n, 0.0, 0.04 + from) >= 0.0 ? gBlocker : ~0u;
    float at = from;
    [loop] for (uint i = 0u; i < 6u; i++)
    {
        float t = block(1u, LAMP_SEES, p, -n, at, THIN_DEEP + 0.02);
        if (t < 0.0) return THIN_DEEP;
        if (gBlocker != own && (recordWord(gBlocker, 0) & 7u) != 3u) return clamp(t - 0.01, from, THIN_DEEP);
        at = t + 0.002;
    }
    return min(at, THIN_DEEP);
}

float3 startBehind(float3 p, float3 n, float from, float deep, float3 lamp) { return p - n * clamp(0.5 * dot(p - lamp, n), from, deep); }





struct Outer { float before, off; bool person, found; };
#define OUT_EYE 0.2
#define OUT_UP 0.08
#define OUT_THROUGH 0.95 

float leftBehind(float3 o, float3 d, float most)
{
    float t = block(1u, LIGHT_SEES & 0x7Fu, o, d, 0.0, most);
    return t >= 0.0 && fromBehind(gBlockerFront, gBlocker) ? t + 0.002 : 0.0;
}
Outer outside(float3 p, float3 n, float3 back, float z)
{
    Outer o = (Outer)0;
    if (!TWO_SCENES || z > 40.0) return o;
    float r = 0.1 + 0.001 * z, eye = OUT_EYE + 0.001 * z, t = block(1u, LIGHT_SEES, p + back * eye, -back, 0.0, eye + r);
    if (t >= 0.0)
    {
        float before = eye - t;
        o.person = isPerson() && before < r;
        o.found = o.person || abs(before) < 0.03 + 0.0015 * z;
        if (o.found)
        {
            o.before = max(before, 0.0);
            return o;
        }
    }
    
    
    
    
    
    [loop] for (uint i = 0; i < 3u; i++)
    {
        float3 at = p + back * o.before + n * o.off;
        float on = o.before < OUT_THROUGH ? leftBehind(at, back, min(OUT_THROUGH - o.before, 0.8 * z)) : 0.0;
        o.before += on;
        if (on > 0.0) continue;
        on = o.off < OUT_UP ? leftBehind(at, n, OUT_UP - o.off) : 0.0;
        o.off += on;
        if (!(on > 0.0)) break;
    }
    o.found = o.before + o.off > 0.0;
    return o;
}



#define SHEET 0.15


float leaves_(float3 o, float3 d, float tmin, float tmax)
{
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_CULL_FRONT_FACING_TRIANGLES | RAY_FLAG_CULL_NON_OPAQUE) q;
    
    if (isNear(o)) q.TraceRayInline(scene1, RAY_FLAG_NONE, LIGHT_SEES & 0x7Fu, r);
    else q.TraceRayInline(scene, RAY_FLAG_NONE, LIGHT_SEES & 0x7Fu, r);
    q.Proceed();
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return -1.0;
    uint record = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u;
    uint2 head = recordWord4(record, 0).xy;
    return (head.x & 7u) != 3u && !(head.x & SEE_THROUGH) && !(head.y & 32u) ? q.CommittedRayT() : -1.0;
}

bool buried(float3 o, float3 d, float tmin, float tmax, bool met)
{
    float t = leaves_(o, d, tmin, tmax);
    if (t < 0.0) return false;
    
    
    if (t > SHEET || (met && tmax - t < 0.03)) return true;
    return leaves_(o, d, t + 0.003, tmax) >= 0.0;
}

bool alone(float3 p, float3 n)
{
    float t = leaves_(p, -n, 0.002, 0.5);
    return t < 0.0 || (t < 0.08 && leaves_(p, -n, t + 0.003, 0.5) < 0.0);
}
float3 startOf(Outer o, float3 p, float3 n, float3 back, float z)
{
    
    return o.found && !o.person ? p + n * (o.off + 0.003 + 0.0006 * z) + back * (o.before + 0.002 + 0.0004 * z)
                                : p + n * (0.008 + 0.0014 * z) + back * (o.before + 0.006 + 0.0012 * z);
}

float building(float3 o, float3 d, float tmin, float tmax)
{
    RayDesc r = { o, tmin, d, tmax };
    QUERY(RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH | RAY_FLAG_CULL_BACK_FACING_TRIANGLES) q;
    q.TraceRayInline(scene, RAY_FLAG_NONE, 0xA0u, r);
    uint n = 0;
    while (q.Proceed())
    {
        if (++n > 64u) { q.Abort(); break; }
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE)
        {
            uint record = ((q.CandidateInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CandidateGeometryIndex()) * 116u;
            if (stopsSun(record, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateTriangleFrontFace(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT())) q.CommitNonOpaqueTriangleHit();
        }
    }
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return -1.0;
    gBlocker = ((q.CommittedInstanceContributionToHitGroupIndex() & 0xffffffu) + q.CommittedGeometryIndex()) * 116u;
    return q.CommittedRayT();
}

#define OUT_TWO 0x10000000u
uint packOuter(Outer o)
{
    return 0x80000000u | (o.person ? 0x40000000u : 0u) | (o.found ? 0x20000000u : 0u) | min(uint(ceil(o.before * 4096.0)), 4095u) << 16 | min(uint(ceil(o.off * 2048.0)), 255u) << 8;
}
bool unpackOuter(uint v, out Outer o)
{
    o.before = float((v >> 16) & 4095u) / 4096.0; o.found = (v & 0x20000000u) != 0u; o.person = (v & 0x40000000u) != 0u;
    o.off = float((v >> 8) & 255u) / 2048.0;
    return (v & 0x80000000u) != 0u;
}


[RootSignature(RS)]
[numthreads(8, 8, 1)]
void sunKept(uint3 id : SV_DispatchThreadID)
{
    uint2 size = seen_.Load2(800);
    if (any(id.xy >= size) || size.x * size.y > PIXELS) return;
    if (all(id.xy == 0u)) MARK(2u)
    RWTexture2D<float4> shade = ResourceDescriptorHeap[seen_.Load(872)];
    world.Store(OFF_SUN + (id.y * size.x + id.x) * 4u, uint(round(saturate(shade[id.xy].x) * 255.0)));
}


[RootSignature(RS)]
[numthreads(1, 1, 1)]
void notes()
{
    [loop] for (uint i = 0; i < 64u; i++) dump.Store4(i * 16u, world.Load4(i * 16u));
    [loop] for (uint j = 0; j < 72u; j++) dump.Store4(1024u + j * 16u, seen_.Load4(OFF_PATH + j * 16u));
    dump.Store4(2176u, seen_.Load4(OFF_CACHE));
    
    dump.Store4(2192u, uint4(seen_.Load(OFF_AIR), seen_.Load2(airAt(1u, 8u)), seen_.Load(OFF_AIR + 4u)));
    
    float2 theirs = asfloat(seen_.Load2(OFF_FOG + 16u));
    dump.Store4(2208u, uint4(seen_.Load2(airAt(1u, 14u)), seen_.Load(OFF_AIR + 12u), asuint(all(theirs > 0.0) ? (exp2(0.95 / theirs.x) - 1.0) / theirs.y : 0.0)));
    
    dump.Store4(2224u, uint4(seen_.Load(OFF_MOVES), seen_.Load(OFF_MOVES + 8u), seen_.Load(OFF_MOVES + 20u), seen_.Load(OFF_SILH + 16u)));
    dump.Store4(2240u, uint4(seen_.Load(OFF_WORN), seen_.Load(OFF_WORN + 8u), seen_.Load(OFF_WORN + 16u), seen_.Load(OFF_WORN + 32u)));
    dump.Store4(2256u, uint4(seen_.Load(OFF_WORN + 40u), seen_.Load(OFF_WORN + 48u), seen_.Load(OFF_SILH), seen_.Load(OFF_SILH + 8u)));
    
    [loop] for (uint w = 0; w < 5u; w++) dump.Store4(2368u + w * 16u, seen_.Load4(OFF_WRONG + w * 16u));
    
    uint sheets = 0u;
    [loop] for (uint h = 0; h < SHEETS && sheets < 24u; h++)
    {
        uint2 v = seen_.Load2(OFF_SHEETS + h * 8u);
        if (v.x) dump.Store(2448u + sheets++ * 4u, (v.y & 1023u) << 16 | ((v.y >> 16) & 255u) << 8 | (v.x & 255u) | 0x80000000u);
    }
    [loop] for (; sheets < 24u; sheets++) dump.Store(2448u + sheets * 4u, 0u);
    dump.Store(2544u, seen_.Load(OFF_SHOWN + 92u)); 
    [loop] for (uint m = 0; m < AMISS_N; m++) { dump.Store4(2560u + m * 16u, seen_.Load4(OFF_AMISS + m * 16u)); world.Store4(OFF_AMISS + m * 16u, 0u); }
    [loop] for (uint b = 0; b < BARE_N * 4u; b++) { dump.Store4(3648u + b * 16u, seen_.Load4(OFF_BARE + b * 16u)); world.Store4(OFF_BARE + b * 16u, 0u); }
    [loop] for (uint p = 0; p < 13u; p++) { dump.Store4(3328u + p * 16u, seen_.Load4(OFF_PURE + p * 16u)); world.Store4(OFF_PURE + p * 16u, 0u); }
    world.Store(OFF_PURE + 204u, max(seen_.Load(0), 1u));
    [loop] for (uint l = 0; l < 4u; l++) { dump.Store4(2304u + l * 16u, seen_.Load4(OFF_SHINES + l * 16u)); world.Store4(OFF_SHINES + l * 16u, 0u); }
    [loop] for (uint g = 0; g < 4u; g++) { dump.Store4(3584u + g * 16u, seen_.Load4(OFF_GLOSS + 16u + g * 16u)); world.Store4(OFF_GLOSS + 16u + g * 16u, 0u); }
    [loop] for (uint t = 0; t < 2u * SAID_N + 14u; t++) { dump.Store4(5120u + PARTS * PART_SIZE + 2u * GLOWN_N * 16u + t * 16u, seen_.Load4(OFF_SAID + t * 16u)); world.Store4(OFF_SAID + t * 16u, 0u); }
    [loop] for (uint n = 0; n < 2u * GLOWN_N; n++) { dump.Store4(5120u + PARTS * PART_SIZE + n * 16u, seen_.Load4(OFF_GLOWN + n * 16u)); world.Store4(OFF_GLOWN + n * 16u, 0u); }
    uint haze = 5120u + PARTS * PART_SIZE + (2u * GLOWN_N + 2u * SAID_N + 14u) * 16u;
    [loop] for (uint z = 0; z < 12u; z++) dump.Store4(haze + z * 16u, seen_.Load4(OFF_THEIRS + z * 16u));
    header();
    [loop] for (uint y = 0; y < 4u; y++)
    {
        float3 o = float3(0.0, y < 2u ? 10.0 : 60.0, 0.0), way = (y & 1u) ? float3(0.0, 0.0, 1.0) : normalize(float3(0.0, 1.0, 0.05)), left, own;
        airOn(o, way, 10000.0, true, 1.0, left, own);
        dump.Store4(haze + (12u + y) * 16u, asuint(float4(lum(left), lum(own), lum(skyLight(way)), skyNear(o))));
    }
    
    [loop] for (uint k = 0; k < 64u; k++) dump.Store4(4096u + k * 16u, seen_.Load4(OFF_MET + k * 16u));
    [loop] for (uint q = 0; q < PARTS * PART_SIZE / 4u; q += 4u) { dump.Store4(5120u + q * 4u, seen_.Load4(OFF_PARTS + q * 4u)); world.Store4(OFF_PARTS + q * 4u, 0u); }
    [loop] for (uint c = 0; c < 16u; c++) world.Store(OFF_MET + c * 64u, 0u);
}








#define CELL_M 0.125      
#define CELL_NEAR 10.0
#define CELL_SURE 3.0    
#define CELL_OLD 7.0    
#define FACING_SOFT 0.25  
#define NO_CELL 0xffffffffu



static uint gInner = 0u;
float cellSize(float away, out uint level)
{
    level = uint(clamp(ceil(log2(max(away, 1e-3) / CELL_NEAR)), 0.0, 15.0));
    return CELL_M * float(1u << level);
}


uint facing(float3 n)
{
    float3 a = abs(n);
    uint axis = a.x > a.y && a.x > a.z ? 0u : a.y > a.z ? 1u : 2u;
    float3 m = axis == 0u ? n.xyz : axis == 1u ? n.yzx : n.zxy;
    uint u = m.y > 0.4 ? 2u : m.y < -0.4 ? 0u : 1u, v = m.z > 0.4 ? 2u : m.z < -0.4 ? 0u : 1u;
    return (axis * 2u + (m.x < 0.0 ? 1u : 0u)) * 9u + u * 3u + v;
}

uint2 cellKey(float3 p, float3 n, float size, uint level)
{
    int3 c = int3(floor((p + n * (0.13 * size)) / size));
    uint side = level | facing(n) << 4 | (gInner == 1u ? 1024u : 0u) | (gOtherSide ? 2048u : 0u);
    uint h = hash32(uint(c.x) ^ hash32(uint(c.y) ^ hash32(uint(c.z) ^ hash32(side + 0x51ed270bu))));
    uint check = hash32(h ^ (uint(c.x) * 0x9e3779b1u + uint(c.y) * 0x85ebca77u + uint(c.z) * 0xc2b2ae3du + side)) | 1u;
    return uint2(check, h & (CELLS - 8u));
}

uint cellIn(uint2 key, uint4 a, uint4 b)
{
    bool4 c = a == key.x, d = b == key.x;
    uint low = select(c.x, 0u, select(c.y, 1u, select(c.z, 2u, 3u))), high = select(d.x, 4u, select(d.y, 5u, select(d.z, 6u, 7u)));
    return select(any(c), key.y + low, select(any(d), key.y + high, NO_CELL));
}
uint cellFind(uint2 key)
{
    uint4 a = seen_.Load4(OFF_KEY + key.y * 4u), b = seen_.Load4(OFF_KEY + key.y * 4u + 16u);
    return cellIn(key, a, b);
}


uint cellSeen(float3 p, float3 n, float size, uint level) { return cellFind(cellKey(p, n, size, level)); }
uint cellMade(float3 p, float3 n, float size, uint level)
{
    uint2 key = cellKey(p, n, size, level);
    uint check = key.x, first = key.y, i;
    uint keys[8];
    uint4 a = seen_.Load4(OFF_KEY + first * 4u), b = seen_.Load4(OFF_KEY + first * 4u + 16u);
    keys[0] = a.x; keys[1] = a.y; keys[2] = a.z; keys[3] = a.w; keys[4] = b.x; keys[5] = b.y; keys[6] = b.z; keys[7] = b.w;
    [unroll] for (i = 0; i < 8u; i++) if (keys[i] == check) return first + i;
    a = seen_.Load4(OFF_ASKED + first * 4u); b = seen_.Load4(OFF_ASKED + first * 4u + 16u);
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
    
    
    
    uint4 lit = 0u, lit1 = 0u;
    uint from = cellFind(cellKey(p, n, size * 2.0, level + 1u));
    if (from == NO_CELL && level > 0u) from = cellFind(cellKey(p, n, size * 0.5, level - 1u));
    if (from != NO_CELL)
    {
        lit = seen_.Load4(OFF_LIT + from * 32u); lit1 = seen_.Load4(OFF_LIT + from * 32u + 16u);
        if (f16tof32(lit.w) >= CELL_SURE) lit.w = (lit.w & 0xffff0000u) | f32tof16(CELL_SURE); else { lit = 0u; lit1 = 0u; }
    }
    world.Store4(OFF_LIT + best * 32u, lit);
    world.Store4(OFF_LIT + best * 32u + 16u, lit1);
    return best;
}



struct Lit { bool known; float3 all, rest; }; 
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

struct Lit4 { Lit of[4]; };
Lit4 cellsLight(float3 p0, float3 p1, float3 p2, float3 p3, float3 n, float size, uint level)
{
    uint2 key[4] = { cellKey(p0, n, size, level), cellKey(p1, n, size, level), cellKey(p2, n, size, level), cellKey(p3, n, size, level) };
    uint4 a[4], b[4];
    uint cell[4], i;
    uint3 rest[4];
    [unroll] for (i = 0u; i < 4u; i++) { a[i] = seen_.Load4(OFF_KEY + key[i].y * 4u); b[i] = seen_.Load4(OFF_KEY + key[i].y * 4u + 16u); }
    [unroll] for (i = 0u; i < 4u; i++) cell[i] = cellIn(key[i], a[i], b[i]);
    [unroll] for (i = 0u; i < 4u; i++) { uint at = OFF_LIT + min(cell[i], CELLS - 1u) * 32u; a[i] = world.Load4(at); rest[i] = world.Load3(at + 16u); }
    Lit4 o;
    [unroll] for (i = 0u; i < 4u; i++) o.of[i] = litOf(cell[i], a[i], rest[i]);
    return o;
}






static bool gCoarse = false; 
#define PLACE_TURN 2u 
#define PLACE_KEPT 8u 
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
    
    
    frame(n, t, k);
    float2 u = float2(rnd(), rnd()) - 0.5;
    
    uint2 key = cellKey(at, n, size, level), key1 = cellKey(at + (t * u.x + k * u.y) * size, n + FACING_SOFT * float3(u.y, -u.x, u.x + u.y), size, level);
    uint4 a = seen_.Load4(OFF_KEY + key.y * 4u), b = seen_.Load4(OFF_KEY + key.y * 4u + 16u), a1 = seen_.Load4(OFF_KEY + key1.y * 4u), b1 = seen_.Load4(OFF_KEY + key1.y * 4u + 16u);
    uint own = cellIn(key, a, b), beside = cellIn(key1, a1, b1);
    bool made_ = own == NO_CELL;
    [branch] if (made_) own = cellMade(at, n, size, level);
    uint to = OFF_LIT + min(beside, CELLS - 1u) * 32u, mine = min(own, CELLS - 1u), old = seen_.Load(OFF_ASKED + mine * 4u), whose = seen_.Load(OFF_PLACE + mine * 16u + 8u);
    a = world.Load4(to);
    uint3 rest = world.Load3(to + 16u);
    Lit l = litOf(beside, a, rest);
    if (own != NO_CELL)
    {
        bool first = false;
        if (old != gTick) { world.InterlockedMax(OFF_ASKED + own * 4u, gTick, old); first = old != gTick; }
        
        
        bool theirs = placeOfPicture(whose) && !made_ && gTick - old < 16u << PLACE_TURN;
        uint age = placeAge(whose);
        if (made_ || (PICTURES ? !theirs || age > 0u || !(dice & 3u) : first && (!theirs || age >= PLACE_KEPT)))
            world.Store4(OFF_PLACE + own * 16u, uint4((asuint(at.x) & ~1u) | (gOtherSide ? 1u : 0u), (asuint(at.y) & ~1u) | (gInner & 1u), placeOwn(at.z, PICTURES), packNormal(n)));
    }
    [branch] if (!l.known) l = cellLight(own);
    return l;
}
















#define SKIN_LENGTH float3(0.00104, 0.00039, 0.000186)
#define SKIN_LEAST 0.001 
#define SKIN_MOST 0.016  
float3 fleshLets(float thick)
{
    float3 e = exp(-max(thick, SKIN_LEAST) / (3.0 * SKIN_LENGTH));
    return 0.25 * e * (e * e + 3.0);
}


#define HAIR_MIRRORS 0.0465 
#define HAIR_TILT 0.035  


#define HAIR_DENSE 400.0
float hairFresnel(float c)
{
    float a = 1.0 - saturate(c), b = a * a;
    return HAIR_MIRRORS + (1.0 - HAIR_MIRRORS) * b * b * a;
}
float bell(float wide, float x) { return 0.398942280 / wide * exp(-0.5 * x * x / (wide * wide)); }

float3 hairDye(float3 colour) { return clamp(colour, 0.004, 0.95); }


float3 hairLets(float3 dye, float d, float azimuth)
{
    float bends = 1.19 / d + 0.36 * d, a = 1.0 / bends;
    float h = saturate((1.0 + a * (0.6 - 0.8 * azimuth)) * sqrt(saturate(0.5 + 0.5 * azimuth))), left = 1.0 - hairFresnel(d * sqrt(1.0 - h * h));
    return left * left * pow(dye, sqrt(max(1.0 - h * h * a * a, 0.0)) / (2.0 * d));
}

struct Strand { float si, sr, d, azimuth; };
Strand strand(float3 l, float3 v, float3 t)
{
    Strand o;
    o.si = clamp(dot(t, l), -0.9995, 0.9995); o.sr = clamp(dot(t, v), -0.9995, 0.9995);
    float ci = sqrt(1.0 - o.si * o.si), cr = sqrt(1.0 - o.sr * o.sr);
    o.d = max(sqrt(saturate(0.5 * (1.0 + ci * cr + o.si * o.sr))), 0.05);
    o.azimuth = clamp((dot(l, v) - o.si * o.sr) / (ci * cr), -1.0, 1.0);
    return o;
}






float hairWide(float rough) { return clamp(rough * rough, 0.01, 1.0); }
float3 hairFront(Strand h, float sure, float rough, float3 dye, float wide, out float mirror)
{
    float w = hairWide(rough), w2 = 0.25 * wide * wide, sum = h.si + h.sr, tilt = HAIR_TILT * sure, inner = hairFresnel(0.5 * h.d), once = 1.0 - inner;
    mirror = bell(sqrt(w * w + w2), sum + 2.0 * tilt) * 0.25 * sqrt(saturate(0.5 + 0.5 * h.azimuth));
    return bell(sqrt(4.0 * w * w + w2), sum - 4.0 * tilt) * exp(17.0 * h.azimuth - 16.78) * once * once * inner * pow(dye, 0.8 / h.d);
}
float3 hairThrough(Strand h, float sure, float rough, float3 dye, float wide)
{
    float w = hairWide(rough);
    return bell(sqrt(0.25 * w * w + 0.25 * wide * wide), h.si + h.sr - HAIR_TILT * sure) * exp(-3.65 * h.azimuth - 3.98) * hairLets(dye, h.d, h.azimuth);
}

float3 hairLeaves(float3 dye, float deep) { return pow(0.83 * pow(dye, 0.6), min(deep * HAIR_DENSE, 60.0)); }

float3 hairAhead(float3 v, float3 t, float sure, float rough, float4 u)
{
    float sr = clamp(dot(t, v), -0.98, 0.98);
    float2 r = sqrt(-2.0 * log(max(u.xz, 1e-6)));
    float si = clamp(-sr + HAIR_TILT * sure + 0.5 * hairWide(rough) * r.x * cos(6.28318530718 * u.y), -0.98, 0.98), turn = clamp(0.57 * r.y * cos(6.28318530718 * u.w), -PI, PI);
    float3 across = normalize(v - t * sr), beside = cross(t, across);
    return normalize(t * si + sqrt(1.0 - si * si) * (beside * sin(turn) - across * cos(turn)));
}


struct Pixel
{
    float3 p, n, g, back; 
    float3 from;          
    float z, rough, alpha, nv;
    float3 t;             
    float much;           
    float slant;          
    float2 even;          
    bool person;
    bool hair;            
    float3 runs, dye;     
    float sure;           
};
float depthAt(int2 q)
{
    return any(q < 0) || any(q >= int2(gFull)) ? 0.0 : asfloat(seen_.Load(OFF_FG + (uint(q.y) * gFull.x + uint(q.x)) * 16u));
}
float depthOf(int2 q) { return asfloat(seen_.Load(OFF_FG + (uint(q.y) * gFull.x + uint(q.x)) * 16u)); } 

float3 plane(int2 id, float3 p, float z, float3 n)
{
    float l = depthAt(id - int2(1, 0)), r = depthAt(id + int2(1, 0)), u = depthAt(id - int2(0, 1)), d = depthAt(id + int2(0, 1));
    bool right = r > 0.0 && (l <= 0.0 || abs(r - z) < abs(l - z)), down = d > 0.0 && (u <= 0.0 || abs(d - z) < abs(u - z));
    float3 x = right ? viewRay(uint2(id + int2(1, 0))) * r - p : p - viewRay(uint2(id - int2(1, 0))) * l;
    float3 y = down ? viewRay(uint2(id + int2(0, 1))) * d - p : p - viewRay(uint2(id - int2(0, 1))) * u;
    float3 g = cross(x, y);
    float size = length(g);
    if (!(size > 1e-14) || !isfinite(size)) return n;
    g /= size;
    if (dot(g, p) > 0.0) g = -g;
    return dot(g, n) > 0.35 ? g : n;
}


float roughnessAt(uint2 id, float bound)
{
    uint slot = seen_.Load(868);
    if (seen_.Load(896) != 0u && slot != 0u && (slot > NOTHING ? slot < 999999u : isFlat(slot, IS_COLOUR)) && all(seen_.Load2(800) == gFull))
    {
        Texture2D<float4> t = ResourceDescriptorHeap[slot];
        return saturate(1.0 - t.Load(int3(id, 0)).x);
    }
    return bound;
}

uint packPlane(float3 g, float rough)
{
    uint2 q = uint2(round(saturate(octEncode(g)) * 2047.0));
    return q.x | q.y << 11 | uint(round(saturate(rough) * 1023.0)) << 22;
}
float3 planeAt(uint index, out float rough)
{
    uint v = seen_.Load(OFF_PLANE + index * 4u);
    rough = float(v >> 22) / 1023.0;
    return octDecode(float2(v & 2047u, (v >> 11) & 2047u) / 2047.0);
}

uint pack9(float3 rgb)
{
    float3 c = min(max(rgb, 0.0), 65000.0);
    float m = max(1.52587891e-05, max(c.x, max(c.y, c.z)));
    uint e = (asuint(m) + 125845504u) & 2139095040u;
    float b = asfloat(e);
    return ((e << 4) + 268435456u) | (asuint(b + c.z) << 18) | ((asuint(b + c.y) & 511u) << 9) | (asuint(b + c.x) & 511u);
}
float3 bounded(float3 v, float top)
{
    float l = lum(v);
    if (!isfinite(l) || !all(v >= 0.0)) return 0.0;
    return l > top ? v * (top / l) : v;
}
float3 unpack9(uint v)
{
    float s = exp2(float(v >> 27) - 24.0);
    return float3(v & 511u, (v >> 9) & 511u, (v >> 18) & 511u) * s;
}
groupshared uint gsSum[4]; 



float2 eachWay(Pixel s, float alpha) { return clamp(alpha * float2(1.0 + s.much, 1.0 - s.much), 0.0025, 1.0); }
float stretch(Pixel s, float alpha, float3 d)
{
    float c = dot(s.n, d);
    [branch] if (s.much == 0.0) return sqrt(alpha * alpha * (1.0 - c * c) + c * c);
    return length(float3(eachWay(s, alpha) * float2(dot(s.t, d), dot(cross(s.t, s.n), d)), c));
}



float smithLeft(float nl, float toLight, float nv, float toEye) { return nl * (nv + toEye) / max(nl * toEye + nv * toLight, 1e-6); }
float shadowing(Pixel s, float3 d) { return smithLeft(max(dot(d, s.n), 1e-4), stretch(s, s.alpha, d), s.nv, s.slant); }
float facets(Pixel s, float alpha, float3 h)
{
    float c = dot(s.n, h);
    [branch] if (s.much == 0.0)
    {
        float a2 = alpha * alpha, e = c * c * (a2 - 1.0) + 1.0;
        return INV_PI * a2 / max(e * e, 1e-12);
    }
    float2 a = eachWay(s, alpha);
    float3 k = float3(float2(dot(s.t, h), dot(cross(s.t, s.n), h)) / a, c);
    float d = dot(k, k);
    return INV_PI / max(a.x * a.y * d * d, 1e-12);
}



float whole(float rough, float nv)
{
    static const float4x4 M = { 0.9822, 0.5320, -1.4401, 0.8958, -0.6917, 0.3815, 5.2881, -4.4081, 2.1251, -10.6845, 7.1271, -0.2010, -1.5012, 8.2942, -9.7171, 3.3019 };
    float r2 = rough * rough, v2 = nv * nv;
    return clamp(mul(float4(1.0, rough, r2, r2 * rough), mul(M, float4(1.0, nv, v2, v2 * nv))), 0.25, 1.0);
}




float2 spreads(float alpha, float nv)
{
    float v = 1.0 - nv, v2 = v * v, v5 = v2 * v2 * v;
    float3 of = mul(float3(1.0, alpha, alpha * alpha), float3x3(0.9533, -0.9498, -0.0083, -0.2478, 1.6789, 0.1070, -0.0248, -0.4197, -0.0380));
    return float2(v5, 1.0 / max(dot(of, float3(1.0, v5, v2)), 0.2));
}
float spread(Pixel s, float nl, float vh)
{
    if (s.even.y == 0.0) return 1.0;
    float l = 1.0 - nl, l2 = l * l, l5 = l2 * l2 * l, r = 2.0 * s.alpha * vh * vh, k = 0.5 * s.alpha - 1.0;
    return (1.0 - 0.33775 * s.alpha) * s.even.y * (((r - 1.0) * s.even.x * l5 + l5 + s.even.x) * r + (1.0 + k * l5) * (1.0 + k * s.even.x));
}

float3 facet(float3 v, float2 alpha, float2 u)
{
    float3 h = normalize(float3(alpha * v.xy, v.z));
    float l2 = dot(h.xy, h.xy);
    float3 a = l2 > 1e-9 ? float3(-h.y, h.x, 0.0) * rsqrt(l2) : float3(1, 0, 0), b = cross(h, a);
    float r = sqrt(u.x), phi = 6.28318530718 * u.y, x = r * cos(phi), y = r * sin(phi);
    float s = 0.5 * (1.0 + h.z);
    y = lerp(sqrt(max(1.0 - x * x, 0.0)), y, s);
    float3 m = a * x + b * y + h * sqrt(max(1.0 - x * x - y * y, 0.0));
    return normalize(float3(alpha * m.xy, max(m.z, 0.0)));
}


#define MIRROR_PIXEL 0.00045




float mirrorSpread(float rough)
{
    return rough * rough * lerp(rough, 1.0, smoothstep(0.12, 0.3, rough));
}

float3 mirrorWay(Pixel s, float2 u)
{
    float3 t = s.t, b = cross(s.t, s.n);
    if (s.much == 0.0) frame(s.n, t, b);
    float3 h = facet(float3(dot(s.back, t), dot(s.back, b), s.nv), clamp(mirrorSpread(s.rough) * float2(1.0 + s.much, 1.0 - s.much), 1e-5, 1.0), u);
    return reflect(-s.back, t * h.x + b * h.y + s.n * h.z);
}

float3 skyFine(float3 d)
{
    float2 at = octEncode(normalize(float3(d.xy, max(d.z, 0.004)))) * float(FINE_N) - 0.5, f = frac(at);
    int2 base = int2(floor(at));
    float3 v = 0;
    [unroll] for (uint i = 0; i < 4; i++)
    {
        uint2 q = uint2(clamp(base + int2(i & 1u, i >> 1), 0, int(FINE_N) - 1));
        v += unpackHalf4(seen_.Load2(OFF_FINE + (q.y * FINE_N + q.x) * 8u)).rgb * (((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y));
    }
    return d.z >= 0.0 ? v : v * 0.35;
}

bool airLeft(float3 d, float away, out float3 left)
{
    left = 1.0;
    if (!MISTY || !(away > AIR_NEAR) || away > 4900.0) return false;
    float2 at = float2(clamp((d.z + 0.15) * 10.0, 0.0, float(AIR_UP - 1u)), clamp(2.0 * log2(away / AIR_NEAR), 0.0, float(AIR_FAR - 1u)));
    uint2 low = min(uint2(at), uint2(AIR_UP, AIR_FAR) - 2u);
    float2 f = at - float2(low);
    float3 takes = 0.0;
    bool known = gTick - seen_.Load(OFF_AIR) <= 8u;
    [unroll] for (uint i = 0u; i < 4u; i++)
    {
        uint2 v = seen_.Load2(airAt(low.x + (i & 1u), low.y + (i >> 1)));
        known = and(known, (v.y >> 16) != 0u);
        takes += float3(f16tof32(v.x), f16tof32(v.x >> 16), f16tof32(v.y)) * (((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y));
    }
    if (!known) return false;
    left = exp(-takes * (away * 0.001));
    return all(isfinite(left));
}






#define HAZE_NEAR float2(150.0, 600.0)
float3 airLight(float3 d, float away, float3 left, float3 light, float open, float seen = 0.0)
{
    float3 sky = skyFine(float3(d.xy, 0.03 * length(d.xy) + 1e-4));
    float lit = saturate(lum(light) / max(0.02 * lum(sky), 1e-20));
    uint2 near = seen_.Load2(OFF_AIR + 4u);
    float outdoors = max(open, smoothstep(40.0, 120.0, away)), glow = asfloat(near.x);
    if (glow > 0.0 && gTick - near.y <= AIR_KEPT)
        sky *= lerp(1.0, glow / max(lum(sky), 1e-20), max(outdoors, seen) * (1.0 - smoothstep(HAZE_NEAR.x, HAZE_NEAR.y, away)));
    return sky * (1.0 - left) * max(lit * lit, outdoors);
}




float3 hazed(float3 d, float away, float3 light, float open = 0.0)
{
    float3 left;
    return airLeft(d, away, left) ? light * left + airLight(d, away, left, light, open) : light;
}









static bool gMatte = false; 
bool shownThen(float3 place, float3 n, bool close, out float3 light)
{
    light = 0.0;
    uint3 of = seen_.Load3(OFF_SHOWN + 80u);
    Camera c = seenFrom(OFF_SHOWN);
    if (!SHOWN || any(of.xy != gFull) || gTick - of.z > 2u) return false;
    float3 p = place + (gCam.position - c.position);
    float3 yz = cross(c.y, c.z), zx = cross(c.z, c.x), xy = cross(c.x, c.y);
    float det = 1.0 / dot(c.x, yz), z = dot(p, xy) * det, long_ = length(p);
    if (!(z > 0.05) || !(dot(n, p) < -0.02 * long_)) return false;
    float2 uv = float2(dot(p, yz), -dot(p, zx)) * (det / z) * 0.5 + 0.5, rim = min(uv, 1.0 - uv);
    
    if (!(min(rim.x, rim.y) > 0.05 * rnd())) return false;
    float2 at = uv * float2(gFull) - 0.5, f = frac(at);
    int2 base = int2(floor(at));
    float sum = 0.0, matte = 0.0, before = 0.03 + 0.004 * z, behind = close ? 0.03 + 0.01 * z : 4.0 + 0.15 * z;
    [unroll] for (uint i = 0u; i < 4u; i++)
    {
        int2 q = clamp(base + int2(i & 1u, i >> 1), 0, int2(gFull) - 1);
        uint2 had = seen_.Load2(OFF_SHOWN + 96u + (uint(q.y) * gFull.x + uint(q.x)) * 8u);
        float2 to = (float2(q) + 0.5) / float2(gFull) * float2(2.0, -2.0) + float2(-1.0, 1.0);
        float far = asfloat(had.y);
        bool there = and(and(far > 0.0, far <= z + behind), dot(n, (c.x * to.x + c.y * to.y + c.z) * far - p) <= before);
        float w = select(there, ((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y), 0.0);
        light += unpack9(had.x) * w; sum += w;
        matte += select(had.y & 1u, w, 0.0);
    }
    gMatte = matte >= sum;
    if (!(sum > 0.2)) return false;
    light /= sum;
    
    
    uint4 sharp = seen_.Load4(OFF_SHOWN + 64u);
    [branch] if (!close && sum > 0.999 && sharp.y == of.z && sharp.x)
    {
        uint2 whole = uint2(sharp.x & 65535u, sharp.x >> 16);
        at = (uv + asfloat(sharp.zw) * float2(0.5, -0.5)) * float2(whole) - 0.5; f = frac(at); base = int2(floor(at));
        light = 0.0;
        [unroll] for (uint j = 0u; j < 4u; j++)
        {
            uint2 q = uint2(clamp(base + int2(j & 1u, j >> 1), 0, int2(whole) - 1));
            light += unpack9(seen_.Load(OFF_SHARP + (q.y * whole.x + q.x) * 4u)) * (((j & 1u) ? f.x : 1.0 - f.x) * ((j >> 1) ? f.y : 1.0 - f.y));
        }
    }
    light /= max(c.exposure, 1e-20);
    float3 left;
    bool misty = airLeft(p / long_, long_, left);
    
    if (misty && lum(left) < 0.2 + 0.2 * rnd()) return false;
    if (misty) light = max(light - airLight(p / long_, long_, left, light, 0.0, 1.0), 0.0) / max(left, 0.2);
    return all(isfinite(light));
}

void glowTold(Hit h, float3 light)
{
    float3 seen;
    if (!shownThen(h.position, h.normal, true, seen)) return;
    uint number = recordWord(h.record, 0) >> 22, at = OFF_GLOWN + (number % GLOWN_N + (h.t > GLOWN_FAR ? GLOWN_N : 0u)) * 16u, had;
    uint2 both = uint2(clamp(float2(lum(light), lum(seen)) * gCam.exposure * 16.0, 0.0, 1e5));
    if (!glowing(number) && both.y < 256u) return;
    world.InterlockedCompareExchange(at, 0u, number + 1u, had);
    if (had && had != number + 1u) return;
    world.InterlockedAdd(at + 4u, 1u); world.InterlockedAdd(at + 8u, both.x); world.InterlockedAdd(at + 12u, both.y);
}
static uint gRays, gMissed;
static bool gDark = false; 



static float3 gX, gY, gZ;
void axes(Camera c)
{
    float3 yz = cross(c.y, c.z), zx = cross(c.z, c.x), xy = cross(c.x, c.y);
    float det = 1.0 / dot(c.x, yz);
    gX = yz * det; gY = zx * det; gZ = xy * det;
}
bool among(Pixel s, float3 o, float3 d, float u, out uint at)
{
    float far = clamp(0.06 * s.z, 0.3, 1.5);
    at = 0u;
    
    uint which[8];
    float far_[8], had[8], along[8];
    bool in_ = true;
    uint i;
    [unroll] for (i = 0; i < 8u; i++)
    {
        float k = (float(i) + u) / 8.0, t = far * k * sqrt(k) + 0.004;
        float3 p = o + d * t;
        float c = dot(p, gZ);
        float2 uv = float2(dot(p, gX), -dot(p, gY)) / max(c, 0.05) * 0.5 + 0.5;
        in_ = and(and(in_, c > 0.05), and(all(uv >= 0.0), all(uv < 1.0)));
        uint2 q = min(uint2(saturate(uv) * float2(gFull)), gFull - 1u);
        which[i] = q.y * gFull.x + q.x; along[i] = t;
        far_[i] = select(in_, c, 0.0); 
        had[i] = asfloat(seen_.Load(OFF_FG + which[i] * 16u));
    }
    bool found = false;
    [unroll] for (i = 8u; i-- > 0u;)
    {
        float gap = far_[i] - had[i];
        bool here = and(gap > 0.006 + 0.0025 * s.z, gap < 0.12 + 0.25 * along[i] + 0.004 * s.z);
        at = select(here, which[i], at);
        found = select(here, had[i] > 0.0, found);
    }
    return found;
}




#define SEEN_REACH 0.08
bool intoSeen(float3 p, float3 d, float3 n, float most)
{
    float pixel = 2.0 * length(gCam.y) / float(gFull.y) * dot(p, gZ), far = min(SEEN_REACH + 1.5 * pixel, most), least = 0.003 + 0.6 * pixel;
    uint2 where[4], g[4];
    float deep[4];
    bool in_ = true, found = false;
    uint i;
    [unroll] for (i = 0u; i < 4u; i++)
    {
        float3 to = p + d * (far * 0.25 * float(i + 1u));
        float c = dot(to, gZ);
        float2 uv = float2(dot(to, gX), -dot(to, gY)) / max(c, 0.05) * 0.5 + 0.5;
        in_ = and(and(in_, c > 0.05), and(all(uv >= 0.0), all(uv < 1.0)));
        where[i] = min(uint2(saturate(uv) * float2(gFull)), gFull - 1u);
        deep[i] = select(in_, c, 0.0); 
        g[i] = seen_.Load2(OFF_FG + (where[i].y * gFull.x + where[i].x) * 16u);
    }
    [unroll] for (i = 0u; i < 4u; i++)
    {
        float z = asfloat(g[i].x);
        float3 to = p + d * (far * 0.25 * float(i + 1u)), it = viewRay(where[i]) * z, face = unpackNormal(g[i].y);
        
        found = or(found, and(and(and(z > 0.0, deep[i] > z), dot(face, n) < SAME_FACE), and(dot(it - to, face) > least, dot(it - p, face) < least)));
    }
    return found;
}

bool isPlant(uint stuff) { return (stuff & (STUFF_VELVET | STUFF_PLANT)) == STUFF_PLANT; }
float3 plantLight(uint at, float3 e)
{
    uint stuff = seen_.Load(stuffAt(at));
    bool green = ((stuff >> 23) & 7u) == (gTick & 7u) && isPlant(stuff);
    uint4 sun = seen_.Load4(48);
    if (sun.w)
    {
        float had = float(seen_.Load(OFF_SUN + at * 4u) & 255u) / 255.0;
        e += asfloat(seen_.Load3(64)) * (0.5 * INV_PI * had * had);
    }
    return all(isfinite(e)) ? e * (green ? float3(0.09, 0.12, 0.04) : float3(0.14, 0.14, 0.14)) : 0.0;
}
float3 plantLight(uint at) { return plantLight(at, max(unpackHalf4(seen_.Load2(OFF_LIGHT + at * 8u)).rgb, 0.0) / max(gCam.exposure, 1e-20)); }



float opened(int2 id, float3 n, out float wide, out float3 way)
{
    static const int2 beside[5] = { int2(0, 0), int2(1, 0), int2(-1, 0), int2(0, 1), int2(0, -1) };
    float sum = 0.0, total = 0.0;
    way = 0.0;
    [unroll] for (uint i = 0; i < 5u; i++)
    {
        int2 q = clamp(id + beside[i], 0, int2(gFull) - 1);
        uint v = seen_.Load(OFF_FG + (uint(q.y) * gFull.x + uint(q.x)) * 16u + 12u);
        float3 c = float3(v & 255u, (v >> 8) & 255u, (v >> 16) & 255u) / 127.5 - 1.0;
        float w = i == 0u ? 1.0 : dot(c, n) > 0.0 ? 0.8 : 0.0;
        sum += length(c) * w; total += w; way += c * w;
    }
    wide = saturate(sum / total);
    way = dot(way, way) > 1e-6 ? normalize(way) : n;
    float2 rule = asfloat(uint2(seen_.Load(1008), seen_.Load(1020)));
    if (!(rule.x > 0.5 && rule.x < 8.0 && rule.y > 0.0 && rule.y <= 1.0)) rule = float2(3.0, 0.97);
    float c = rule.y * (1.0 - pow(wide, rule.x));
    return 1.0 - c * c;
}



float veil(Pixel s, float3 way, float wide)
{
    float2 rule = asfloat(seen_.Load2(1012)); 
    float fade = tanh(min(0.02 * s.z, 10.0)), power = max(rule.y, rule.x * fade * fade);
    if (!(power >= 0.0 && power < 16.0)) power = 1.0;
    float left = pow(max(saturate(1.1764705 * wide * dot(way, s.n)), 1e-3), power);
    float a = max(s.rough, 0.1), gap = abs(a - wide) * PI;
    float3 r = 2.0 * s.nv * s.n - s.back;
    float t = dot(normalize(lerp(way, s.n, wide)), r) / max(wide, 1e-4);
    float angle = (-0.698131 * t * t - 0.872664) * t + 1.5707964;
    return left * saturate(1.0 - (angle - gap) / max(PI * (a + wide) - gap, 1e-4));
}






struct Gloss
{
    bool on, lit;  
    float3 f0, to; 
    float rough;
};
static Gloss gGloss = (Gloss)0;
static float gFine = 1.0; 
#define GLOSS_GOES 0.2    

float3 glossOf(float3 a, float metal)
{
    float2 dark = asfloat(seen_.Load2(OFF_GLOSS + 4u));
    float shows = dark.y > dark.x ? saturate((max(a.x, max(a.y, a.z)) - dark.x) / (dark.y - dark.x)) : 1.0;
    return lerp(saturate(0.04 * gSheen + 0.04) * shows, a, metal);
}
float glossAlpha(float spread) { return max(mirrorSpread(gGloss.rough), max(2.0 * spread, 0.004)); }
bool glossGoes(float spread) { return spread < 0.1 && bounces > 1u && mirrorSpread(gGloss.rough) <= GLOSS_GOES; }

uint packGloss()
{
    uint3 c = uint3(sqrt(saturate(gGloss.f0)) * 255.0 + 0.5);
    return c.x | c.y << 8 | c.z << 16 | uint(saturate(gGloss.rough) * 127.0 + 0.5) << 24 | (gGloss.lit ? 1u << 31 : 0u);
}
void unpackGloss(uint v, float3 to)
{
    float3 c = float3(v & 255u, (v >> 8) & 255u, (v >> 16) & 255u) / 255.0;
    gGloss.on = true; gGloss.lit = (v >> 31) != 0u; gGloss.f0 = c * c; gGloss.to = to; gGloss.rough = float((v >> 24) & 127u) / 127.0;
}


float3 glossWhole(float3 f0, float rough, float nv, out float3 more)
{
    float all_ = whole(rough, nv), white = pow(1.0 - nv, (6.0 * rough - 8.6) * rough + 5.7) * exp2(min(0.72 - 6.64 * rough, 0.0));
    more = 1.0 + f0 * (1.0 / all_ - 1.0);
    return saturate(lerp(f0, max(saturate(50.0 * max(f0.x, max(f0.y, f0.z))), f0), saturate(white / all_)) * all_ * more);
}
Pixel glossAt(float3 n, float alpha)
{
    Pixel s = (Pixel)0;
    s.n = n; s.g = n; s.back = gGloss.to; s.alpha = alpha; s.rough = sqrt(alpha); s.nv = max(dot(n, gGloss.to), 0.02);
    s.slant = stretch(s, alpha, s.back);
    return s;
}

void glossGlints(float alpha) { gShine = max(alpha, 0.03); gShineTo = gGloss.to; gShineF0 = gGloss.f0; gGlints = 0.0; }



float3 varnish(Hit h, float3 d, float3 a, float2 finish)
{
    float nv = saturate(-dot(h.normal, d)), rough = saturate(finish.y), alpha = max(rough * rough, 0.02);
    float3 f = lerp(0.04, a, saturate(finish.x));
    f += (max(1.0 - rough, f) - f) * pow(1.0 - nv, 5.0);
    float3 o = h.position + h.normal * 0.012, r = reflect(d, h.normal), light = 0.0;
    uint4 sun = seen_.Load4(48);
    float3 l = asfloat(sun.xyz), m = normalize(l - d);
    float nl = dot(h.normal, l);
    if (sun.w && nl > 0.0)
    {
        float nh = saturate(dot(h.normal, m)), lh = saturate(dot(l, m)), a2 = alpha * alpha, e = nh * nh * (a2 - 1.0) + 1.0;
        float g = min(a2 * INV_PI * nl / max(e * e * 4.0 * lh * lh, 1e-6), 8.0);
        if (g > 0.02 && sunny(o, inSun(l)))
            light += f * g * asfloat(seen_.Load3(64)) * cloudAt(h.position + gCam.position - asfloat(seen_.Load3(80))) * panes();
    }
    if (dot(r, h.normal) <= 0.0) return light;
    gRays++;
    Hit q = beyond(o, r, 0.0, reach);
    f *= panes();
    if (q.kind == 0u) return light + f * (rough < 0.35 ? skyFine(r) : aired(o, r, 10000.0, skyLight(r), 0.0));
    uint what, level;
    float foot = 0.01 + (0.05 + 0.5 * alpha) * q.t, size = cellSize(length(q.position), level);
    float3 b = albedo(q, foot, what);
    light += f * glow(q, r);
    Lit c = lightOn(q.position, q.normal, size, level);
    if (c.known) light += f * b * INV_PI * c.all;
    return light;
}


float throughOf(float thin)
{
    float a = saturate(thin + thin), e = exp2((a * a * 0.0913707 - 0.0961797) / max(0.2 * thin, 1e-4));
    return thin > 0.0 ? 0.75 * e * (e * e + 3.0) : 0.0;
}
float frontOf(float thin) { return 1.0 - 0.6 * saturate(thin + thin); }



float aheadOf(float thin) { return 0.9 * saturate(thin + thin - 1.0); }


#define AROUND_THROUGH INV_PI
float straightOn(float ahead, float eye)
{
    float a = ahead * ahead, b = max(1.0 + a + 2.0 * ahead * eye, 1e-4);
    return (1.0 - 0.9204 * ahead) * (2.0 + (1.0 - a) / (b * sqrt(b))) / 3.0;
}


float leafThin() { float v = asfloat(seen_.Load(OFF_LEAVES + 8u)); return v > 0.0 && v <= 1.0 ? v : 0.5; }

struct Sheet { float through, front, ahead; };
Sheet noSheet() { Sheet s; s.through = 0.0; s.front = 1.0; s.ahead = 0.0; return s; }
Sheet sheetAs(float thin) { Sheet s; s.through = throughOf(thin); s.front = frontOf(thin); s.ahead = aheadOf(thin); return s; }

static Sheet gSheet = { 0.0, 1.0, 0.0 };
static bool gLeaf = false; 





#define CLOTH_MOST 3.0
#define SHEET_FREE 0.3
uint2 sheetKey(uint record, uint head) { uint k = hash32(recordWord(record, 52) * 0x9e3779b1u + (head >> 22)); return uint2(OFF_SHEETS + (k >> 22) * 8u, k << 8); }
Sheet sheetOf(uint record)
{
    uint head = recordWord(record, 0);
    if ((head & 7u) != 0u) return noSheet(); 
    uint2 key = sheetKey(record, head);
    uint2 both = world.Load2(key.x);
    uint v = both.x;
    float thin = float((v >> 1) & 127u) / 127.0;
    if (((v ^ key.y) >> 8) || !(thin > 0.02) || float((both.y >> 16) & 255u) < SHEET_FREE * 255.0) return noSheet();
    if (!(v & 1u)) return sheetAs(thin);
    Sheet s = noSheet();
    s.through = thin * CLOTH_MOST;
    return s;
}







#ifdef HAZE
#define BOUNCES min(bounces, 2u)
#else
#define BOUNCES (TRIES(32u) ? min(bounces, 3u) : bounces)
#endif
#ifdef GOING
#define FIRST(b) false
#else
#define FIRST(b) ((b) == 0u)
#endif
static float3 gGlows; 
#ifdef LENSES
static float3 gShown; 
#endif
static uint gWhy = 0u; 
static uint gFlat; 
static bool gFromPlace = false; 
#ifdef HAZE

static bool gTells = false;
static float gToldMost;
static uint gToldFrom;
static float3 gToldAt, gToldHad;
void told(float3 light, uint from, float3 at, Lit had)
{
    if (!gTells || !(most(light) > gToldMost)) return;
    gToldMost = most(light); gToldFrom = from; gToldAt = at;
    gToldHad = float3(most(max(had.all - had.rest, 0.0)), most(had.rest), length(at));
}
#define TOLD(light, from, h, had) told(light, (from) | (gTells ? recordWord((h).record, 0) >> 22 << 8 : 0u), (h).position, had);
#else
#define TOLD(light, from, h, had)
#endif
#ifdef HAZE
static bool gSpotless = false; 
uint spotHit(Hit h);
#endif


#define CELL_BRIGHT 16.0 
#define CELL_DAY 0.01    
bool asTheDay(float3 light)
{
    float sun = seen_.Load(60) ? lum(asfloat(seen_.Load3(64))) : 0.0;
    return sun > 5000.0 && lum(light) > max(CELL_DAY * sun, CELL_BRIGHT * PI * gLevel / max(gCam.exposure, 1e-20));
}

#define CELL_SUNNY 0.75
bool sunnyAll(float3 place, float3 n, Lit l)
{
    float nl = dot(n, asfloat(seen_.Load3(48)));
    if (!(nl > 0.05)) return false;
    return lum(max(l.all - l.rest, 0.0)) > CELL_SUNNY * nl * lum(asfloat(seen_.Load3(64))) * cloudAt(place + gCam.position - asfloat(seen_.Load3(80)));
}



#define CELL_PART 0.002 
bool sunnyPart(float3 place, float3 n, Lit l)
{
    float sun = lum(asfloat(seen_.Load3(64))), straight = lum(max(l.all - l.rest, 0.0));
    return dot(n, asfloat(seen_.Load3(48))) > 0.05 && straight > max(CELL_PART * sun, 2.0 * PI * gLevel / max(gCam.exposure, 1e-20)) && !sunnyAll(place, n, l);
}
bool meet(Hit h, float3 d, uint b, float spread, inout float3 through, inout float3 light, out float3 behind)
{
    uint what, level;
    float foot = (FIRST(b) && spread < 0.1 ? 0.0015 : 0.004) + (FIRST(b) ? spread : gFine < 0.1 ? gFine : 0.15) * h.t, size = cellSize(length(h.position), level);
    gAsks = GLOSSY;
    float3 a = albedo(h, foot, what), came = through, even = 0.0, more = 1.0;
    bool shines_ = gAsks && gFinished, dimmed = false;
    gGloss.on = shines_ && FIRST(b) && !gCoarse && spread < 0.3;
    gAsks = false;
    bool painted_ = gVarnish && FIRST(b) && spread < 0.1;
    float2 finish = gFinish;
    gGlows = glow(h, d);
#ifdef LENSES
    if (FIRST(b)) gShown = gGlows;
    [branch] if (b == 0u) gGlows += lens(h, a);
#endif
#ifdef HAZE
    if (gSpotless && FIRST(b) && any(gGlows > 0.0) && spotHit(h) != 0xffffffffu) gGlows = 0.0;
#endif
    light += through * gGlows;
    TOLD(through * gGlows, 1u, h, (Lit)0)
    
    
    
    
    
    bool wide = !FIRST(b) || spread >= 0.1, all_ = gCoarse || (wide ? h.t : foot) * (wide ? 1.0 : 3.0) > size * (1.0 + rnd());
    
    behind = 0.0;
    bool leaf = gCut && a.g > 1.2 * a.b && a.g > 0.75 * a.r;
    gLeaf = leaf;
    gSheet = noSheet();
    if (leaf) gSheet = sheetAs(leafThin()); else if (!gVarnish) gSheet = sheetOf(h.record);
    if (leaf)
    {
        uint4 sun = seen_.Load4(48);
        float back = -dot(h.normal, asfloat(sun.xyz));
        if (sun.w && back > 0.0)
            behind = through * a * float3(0.9, 1.0, 0.5) * asfloat(seen_.Load3(64)) *
                (back * INV_PI * cloudAt(h.position + gCam.position - asfloat(seen_.Load3(80))) * gSheet.through * straightOn(gSheet.ahead, -dot(d, asfloat(sun.xyz))));
    }
    gGloss.on = gGloss.on && !painted_ && !any(behind > 0.0);
    gFlat = gGloss.on && spread >= 0.1 && mirrorLike(h) ? (finish.y < MIRROR_ROUGH ? 2u : 1u) : 0u;
    gSunApart = gFromPlace && gFlat == 2u;
    [branch] if (gGloss.on)
    {
        gGloss.lit = false; gGloss.to = -d; gGloss.rough = finish.y;
        gGloss.f0 = glossOf(a, finish.x);
        even = glossWhole(gGloss.f0, sqrt(glossAlpha(spread)), saturate(-dot(h.normal, d)), more);
        a *= (1.0 - finish.x) * (1.0 - max(even.x, max(even.y, even.z)));
    }
    
    
    
    else if (shines_ && !painted_ && !leaf)
    {
        float metal = saturate(finish.x), rough = clamp(finish.y, 0.06, 1.0);
        even = glossWhole(glossOf(a, metal), rough, saturate(-dot(h.normal, d)), more);
        a *= (1.0 - metal) * (1.0 - max(even.x, max(even.y, even.z)));
        dimmed = rough < MIRROR_ROUGH && mirrorLike(h);
        if (!dimmed) a += even;
    }
    through *= painted_ ? a * (1.0 - saturate(finish.x)) : a;
    if (painted_) light += came * varnish(h, d, a, finish);
    gWhy = wide ? 0u : 1u;
#ifndef GOING
    
    
    float3 seen;
    [branch] if (!all_ && wide && b == 0u && !painted_ && gFlat == 0u && !any(gGlows > 0.0) && !any(behind > 0.0) && (!shines_ || (finish.x < 0.5 && finish.y > 0.5))
        && shownThen(h.position, h.normal, true, seen)) { light += came * seen; return true; }
#endif
    
    [branch] if (!leaf && gSheet.through > 0.01)
    {
        gOtherSide = true;
        Lit l = lightOn(h.position, -h.normal, size, level);
        gOtherSide = false;
        float3 on_ = gSheet.through * (max(l.all - l.rest, 0.0) * straightOn(gSheet.ahead, seen_.Load(60) ? -dot(d, asfloat(seen_.Load3(48))) : dot(d, h.normal)) + l.rest * AROUND_THROUGH);
        if (l.known) light += through * INV_PI * on_;
        TOLD(through * INV_PI * on_, 2u, h, l)
    }
    if (!all_) return false;
    Lit l = lightOn(h.position, h.normal, size, level);
    gWhy = l.known ? 2u : 3u;
    if (l.known && b + 1u < BOUNCES && (gInner ? gInner == 1u && sunnyPart(h.position, h.normal, l) : asTheDay(l.all) && !sunnyAll(h.position, h.normal, l))) return false;
    
    [branch] if (b == 0u && gEyeWide > 0.02 && l.known && lum(l.all) * gCam.exposure > 4.0 * PI * gLevel) l.all -= ownLights(h.position, h.normal, 0.09 * size * size + 0.01, max(l.all - l.rest, 0.0));
    
    float3 on_ = max(l.all - l.rest, 0.0) * gSheet.front + l.rest * (leaf ? 1.0 + AROUND_THROUGH * gSheet.through : 1.0);
    if (l.known) light += through * INV_PI * on_ + (dimmed ? came * even * INV_PI * l.rest : 0.0);
    TOLD(through * INV_PI * on_, 2u, h, l)
    [branch] if (l.known && gGloss.on)
    {
        
        
        uint4 sun = seen_.Load4(48);
        float3 straight = max(l.all - l.rest, 0.0), of = 0.0;
        float nl = dot(h.normal, asfloat(sun.xyz));
        if (sun.w && nl > 0.0)
        {
            of = asfloat(seen_.Load3(64)) * (nl * cloudAt(h.position + gCam.position - asfloat(seen_.Load3(80))));
            of *= saturate(lum(straight) / max(lum(of), 1e-20));
            glossGlints(glossAlpha(spread));
            if (!gSunApart) light += came * more * glint(h.normal, asfloat(sun.xyz), 0.0) * of;
            gShine = 0.0;
        }
        gGloss.lit = glossGoes(spread); gWhy = 4u;
        light += came * even * INV_PI * (max(straight - of, 0.0) + (gGloss.lit ? 0.0 : l.rest));
        return !gGloss.lit;
    }
    return l.known;
}


bool onward(Hit h, uint b, float spread, inout float3 through, inout float3 light, out float3 o, out float3 d)
{
    o = h.position + h.normal * 0.012; d = h.normal; gFine = 1.0;
    
    bool glossy = b == 0u && gGloss.on, goes = glossy && glossGoes(spread);
    Pixel s = (Pixel)0;
    float3 even = 0.0, more = 1.0;
    
    float close = (b == 0u ? min(spread, 0.08) : 0.1) * h.t;
    
    
    gWorth = lum(through) * INV_PI * gCam.exposure / gLevel;
    gMirrored = b == 0u && spread < 0.1;
    [branch] if (glossy)
    {
        s = glossAt(h.normal, glossAlpha(spread));
        even = glossWhole(gGloss.f0, s.rough, s.nv, more);
        glossGlints(s.alpha);
        gWorth += lum(gGloss.f0 * more) * min(0.08 / (gShine * gShine), GLINT_MOST) * gCam.exposure / gLevel;
    }
    float3 straight = 0.0;
    if (!(glossy && gGloss.lit)) straight = through * INV_PI * direct<2>(h.position, h.normal, gMirrored ? 2u : 1u, min(close * close, 1.0));
    straight *= gSheet.front;
    if (gLeaf) through *= 1.0 + AROUND_THROUGH * gSheet.through;
    light += straight;
    TOLD(straight, 3u, h, (Lit)0)
    if (glossy) light += gGlints * more;
    gShine = 0.0; gEyeWide = 0.0;
    bool shown = gMirrored;
    gWorth = 0.0; gMirrored = false;
    if (b + 1u >= BOUNCES) return false;
    if (goes && gGloss.lit) through = 0.0;
    else if (shown)
    {
        uint level;
        float size = cellSize(length(h.position), level);
        Lit l = lightOn(h.position, h.normal, size, level);
        
        float3 t_, k_, all_ = l.rest; float n_ = l.known ? 1.0 : 0.0;
        frame(h.normal, t_, k_);
        [unroll] for (uint i = 0u; i < 4u; i++)
        {
            float2 u = (rnd2() - 0.5) * 3.0 * size;
            Lit q = cellLight(cellSeen(h.position + gCam.position + t_ * u.x + k_ * u.y, h.normal, size, level));
            if (q.known) { all_ += q.rest; n_ += 1.0; }
        }
        if (n_ > 0.0)
        {
            light += (goes ? through : through + even) * INV_PI * all_ / n_;
            if (!goes) return false;
            through = 0.0;
        }
    }
    [branch] if (glossy)
    {
        
        float3 both = through + even;
        float keep = clamp(max(both.x, max(both.y, both.z)) * (goes ? 5.0 : 2.5), 0.05, 1.0), mirror = lum(even) / max(lum(both), 1e-6);
        if (rnd() >= keep) return false;
        if (!any(through > 0.0)) mirror = 1.0;
        if (rnd() < mirror)
        {
            float3 t, k;
            frame(s.n, t, k);
            float3 m = facet(float3(dot(s.back, t), dot(s.back, k), s.nv), s.alpha, rnd2());
            d = reflect(-s.back, t * m.x + k * m.y + s.n * m.z);
            gFine = 0.5 * s.alpha;
        }
        else d = cosineSample(s.n, rnd2());
        float nl = dot(s.n, d);
        if (!(nl > 1e-3)) return false;
        float3 h2 = normalize(s.back + d), f = slanted(gGloss.f0, saturate(dot(s.back, h2))) * more * shadowing(s, d);
        if (mirror < 1.0)
        {
            float lobe = facets(s, s.alpha, h2) / (2.0 * (s.nv + s.slant)), wide = nl * INV_PI;
            f = (through * wide + f * lobe) / max(mirror * lobe + (1.0 - mirror) * wide, 1e-9);
        }
        through = f / keep;
        return all(isfinite(through));
    }
    
    float keep = clamp(max(through.x, max(through.y, through.z)) * (b == 0u ? 2.5 : 1.5), 0.05, 1.0);
    if (rnd() >= keep) return false;
    through /= keep;
    d = cosineSample(h.normal, rnd2());
    return true;
}



float3 lead(Hit h, bool met, float3 through, float3 behind, float3 o, float3 d, float start, float spread, out float away, out float3 face)
{
    float3 light = 0.0, first = 1.0;
    away = 10000.0; face = -d;
    gCoarse = false; gFine = 1.0;
    [loop] for (uint b = 0; b < BOUNCES; b++)
    {
        bool ends = false;
        if (!met)
        {
            gRays++;
            bool sharp = FIRST(b) ? spread < 0.1 : gFine < 0.1;
            gSees = sharp ? MIRROR_SEES : LIGHT_SEES;
            h = beyond(o, d, start, reach);
            gSees = LIGHT_SEES;
            
            if (FIRST(b)) first = panes();
            else through *= panes();
            if (h.kind == 0u)
            {
                if (!FIRST(b)) light += through * (sharp ? skyFine(d) : aired(o, d, 10000.0, skyLight(d), 0.0));
                else if (!gDark) light += through * (sharp ? skyFine(d) : skyLight(d));
                if (FIRST(b)) gMissed++;
                break;
            }
            if (FIRST(b)) { away = h.t; face = h.normal; }
            else if (!sharp)
            {
                float3 left, own;
                airOn(o, d, h.t, false, 0.0, left, own);
                light += through * own; through *= left;
            }
            if (sharp)
            {
                float3 seen;
                h.normal = rounded(h, d);
                if (shownThen(h.position, h.normal, false, seen))
                {
#ifdef LENSES
                    if (FIRST(b)) gShown = seen;
#endif
                    light += through * seen; break;
                }
            }
#if defined(GOING) && defined(SORTED)
            dx::MaybeReorderThread(recordWord(h.record, 0) >> 22, 10u);
#endif
            wanted(h, sharp, sharp);
            ends = meet(h, d, b, spread, through, light, behind);
        }
        if (any(behind > 0.0) && sunny(h.position - h.normal * 0.012, asfloat(seen_.Load3(48)))) light += behind * panes();
        if (ends) break;
        met = false;
        if (!onward(h, b, spread, through, light, o, d)) break;
        gCoarse = true;
        start = 0.0; 
    }
    return light * first;
}
float3 follow(float3 o, float3 d, float start, float spread, out float away, out float3 face)
{
    return lead((Hit)0, false, 1.0, 0.0, o, d, start, spread, away, face);
}




[RootSignature(RS)]
[numthreads(64, 1, 1)]
void cellsFind(uint cell : SV_DispatchThreadID)
{
    gTick = seen_.Load(0);
    if (cell >= CELLS || seen_.Load(OFF_KEY + cell * 4u) == 0u) return;
    
    
    if (JUMPED) world.Store(OFF_LIT + cell * 32u + 12u, 0u);
    if (gTick - seen_.Load(OFF_ASKED + cell * 4u) > 2u) return;
    uint unused, at;
    world.InterlockedAdd(OFF_CACHE + 4u, 1u, unused);
    
    
    float asked_ = max(float(seen_.Load(OFF_CACHE + 12u)), 1.0), often = min(min(float(budget), max(asked_ / 6.0, float(budget) / 3.0)) / asked_, 1.0);
    
    uint whose = seen_.Load(OFF_PLACE + cell * 16u + 8u);
    if (!placeOfPicture(whose) || placeAge(whose) > 2u) often *= 0.5;
    
    
    float sure = f16tof32(seen_.Load(OFF_LIT + cell * 32u + 12u));
    if (sure >= CELL_OLD && !(asfloat(seen_.Load(992)) > 0.05)) often *= 0.5;
    bool young = sure < CELL_SURE;
    if (!young && frac(float(hash32(cell) >> 8) / 16777216.0 + float(gTick & 4095u) * often) >= often) return;
    world.InterlockedAdd(OFF_CACHE, 1u, at);
    if (at < TODO_MAX) world.Store(OFF_TODO + at * 4u, cell);
}



float shine(Lamp o, Pixel s, float3 r)
{
    float3 v = o.at - s.p;
    float size = o.size;
    float3 off = dot(v, r) * r - v;
    v += off * saturate(size * rsqrt(max(dot(off, off), 1e-8)));
    float away = rsqrt(max(dot(v, v), 1e-6));
    float3 l = v * away, h = normalize(l + s.back);
    float nl = max(saturate(dot(s.n, l)), 1e-3);
    
    float more = float((o.more >> 16) & 255u) / 255.0, alpha = s.alpha;
    if (more > 0.0) { alpha = lerp(s.rough, 1.0, more); alpha = max(alpha * alpha, 0.0025); }
    float a2 = alpha * alpha, soft = f16tof32(o.more) * away, e = (0.001 + saturate(dot(s.back, h))) * a2;
    e /= max(0.25 * soft * (3.0 * alpha + soft) + e, 1e-12);
    float away_ = stretch(s, alpha, l), slant = s.slant;
    if (more > 0.0) slant = stretch(s, alpha, s.back);
    return facets(s, alpha, h) * e * 0.5 / max(nl * slant + s.nv * away_, 1e-6) * o.gleam;
}

float3 inside(Lamp o, Pixel s, float3 r, float3 l, out float3 soft)
{
    uint4 w = o.looks;
    soft = 1.0;
    if (w.x == 0u) return 1.0;
    uint type = o.type, slot = min(w.x, NOTHING);
    if (!(type == 0u || type == 2u ? isRound(slot, IS_LAMP) : isFlat(slot, IS_LAMP))) return 1.0;
    float3 axis = o.axis, side = o.side, across = cross(axis, side);
    float size = max(o.size, 1e-3), sizes = float((w.y >> 8) & 15u), more = float((o.more >> 16) & 255u) / 255.0;
    float3 v = o.at - s.p, off = dot(v, r) * r - v, t, u;
    off *= min(1.0, (type == 3u ? 2.0 : 1.0) * size * rsqrt(max(dot(off, off), 1e-10)));
    float blur = sizes * lerp(s.rough, 1.0, more);
    if (type == 0u || type == 2u)
    {
        TextureCube<float4> round_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
        float3 k = -normalize(off - r * sqrt(max(size * size - dot(off, off), 1e-8)));
        t = round_.SampleLevel(wrapLinear, float3(dot(across, k), -dot(side, k), dot(axis, k)), blur).rgb;
        u = round_.SampleLevel(wrapLinear, float3(dot(across, l), -dot(side, l), dot(axis, l)), max(sizes - 1.0, 0.0)).rgb;
    }
    else
    {
        Texture2D<float4> flat_ = ResourceDescriptorHeap[NonUniformResourceIndex(slot)];
        float2 middle = float2(f16tof32(w.w & 65535u), f16tof32(w.w >> 16));
        float2 at = middle + float2(dot(off, side) * f16tof32(w.z & 65535u), -dot(off, across) * f16tof32(w.z >> 16));
        t = flat_.SampleLevel(wrapLinear, saturate(at), blur).rgb;
        u = flat_.SampleLevel(wrapLinear, saturate(middle), max(sizes - 1.0, 0.0)).rgb;
    }
    if (all(isfinite(u))) soft = lerp(1.0, max(u, 0.0), float(w.y & 255u) / 255.0);
    return all(isfinite(t)) ? clamp(t, 0.0, 100.0) : 1.0;
}

struct Mirrors
{
    Pixel m, c;
    float3 rm, rc;
    bool two, apart, free; 
    float ahead;           
};
groupshared uint gsList[256], gsListed, gsZlo, gsZhi;


float weigh(Lamp i, Pixel s, Mirrors v)
{
    if (i.clip & notFor(s.person)) return 0.0;
    [branch] if (v.free)
    {
        
        float3 of = guesses(i, s.p, s.n, v.m.n, v.two ? v.c.n : v.m.n);
        if (!any(of > 0.0)) return 0.0;
        return of.x * INV_PI + 0.3 * max(of.y * min(shine(i, v.m, v.rm), 1000.0), v.two ? of.z * min(shine(i, v.c, v.rc), 1000.0) : 0.0);
    }
    float w = guess(i, s.p, s.n);
    if (w <= 0.0) return 0.0;
    if (v.ahead > 0.0) w *= straightOn(v.ahead, dot(normalize(lampNear(i, s.p) - s.p), s.back));
    return w * (INV_PI + 0.3 * min(v.two ? max(shine(i, v.m, v.rm), shine(i, v.c, v.rc)) : shine(i, v.m, v.rm), 1000.0));
}




#define SEEN_LEAST 0.12
#define NO_LAMP 255u
groupshared uint2 gsRec[SEEN_N];
groupshared uint gsRecAt[SEEN_N]; 
float seenMean(uint2 e) { return float((e.x >> 8) & 4095u) / 4095.0; }
float seenSure(uint2 e) { return smoothstep(0.85, 0.97, float(e.x >> 20) / 4095.0) * saturate((float(e.y & 255u) - 12.0) / 24.0); }

float seenNeed(uint2 e)
{
    float v = seenMean(e), c = seenSure(e);
    return lerp(1.0, max(sqrt(v * (1.0 - c) * (1.0 - c) + (1.0 - v) * c * c), SEEN_LEAST), saturate(float(e.y & 255u) / 24.0));
}


#define SETTLED_ASKS 0.25
bool seenSettled(uint2 e) { float v = seenMean(e), c = seenSure(e); return (e.y & 255u) >= 64u && (c >= 1.0 ? v > 0.995 : c <= 0.0 && v < 0.005); }
uint recordOf(uint i)
{
    uint at = SEEN_N;
    [unroll] for (uint k = 0; k < SEEN_N; k++) if (gsRecAt[k] == i) at = k;
    return at;
}

uint packEnd(float3 n) { uint v = packNormal(n); return ((v >> 8) & 255u) | ((v >> 16) & 65280u); }
float3 endFace(uint v) { return unpackNormal((v & 255u) << 8 | 128u | (v & 65280u) << 16 | 0x800000u); }


float bent(float3 way, float far, float3 to, float r2, float3 face)
{
    float there = -dot(way, face), here = -dot(to, face) * rsqrt(max(r2, 1e-10));
    if (!(here > 0.02)) return 0.0;
    float k = far * far / max(r2, 1e-10) * here / max(there, 0.02);
    return k > 0.33 && k < 3.0 ? k : 0.0;
}

bool wasAt(float3 place, out Camera old, out float3 moved, out float2 at, out float deep)
{
    uint side = (gTick & 1u) ^ 1u;
    old = gOld; moved = 0.0; at = 0.0; deep = 0.0;
    if (seen_.Load(OFF_SLOT + 1032u + 4u * side) + 1u != gTick) return false;
    moved = old.position - gCam.position;
    float3 p = place - moved;
    axes(old);
    deep = dot(p, gZ);
    at = float2(dot(p, gX), -dot(p, gY)) / max(deep, 1e-4) * 0.5 + 0.5;
    axes(gCam);
    return deep > 0.05 && old.exposure > 0.0 && all(at >= 0.0) && all(at < 1.0);
}




bool recallPath(Pixel s, out float3 way, out float far, out float3 face, out float3 came, out float stands, out float age)
{
    way = s.n; face = -s.n; far = 0.0; came = 0.0; stands = 0.0; age = 0.0;
    uint side = (gTick & 1u) ^ 1u;
    Camera old;
    float3 moved;
    float2 at;
    float c;
    if (!wasAt(s.p, old, moved, at, c)) return false;
    [loop] for (uint k = 0; k < 4u; k++)
    {
        
        
        int2 q = int2(floor(at * float2(gFull)));
        if (k != 1u) q += int2(round((float2(rnd(), rnd()) - 0.5) * (k == 0u ? 2.9 : 8.0 * float(k))));
        if (any(q < 0) || any(q >= int2(gFull))) continue;
        uint which = uint(q.y) * gFull.x + uint(q.x);
        uint4 v = seen_.Load4(pathAt(which, side));
        uint many = v.w >> 26;
        float z = f16tof32(v.w & 65535u);
        if (many == 0u || abs(z - c) > 0.02 + 0.03 * c) continue;
        uint a = (v.w >> 16) & 31u, b = (v.w >> 21) & 31u;
        if (dot(unpackNormal((a << 11) | 1024u | (((b << 11) | 1024u) << 16)), s.n) < 0.85) continue;
        age = float(k > 1u ? min(many, 2u) : many);
        stands = f16tof32(v.z >> 16);
        if (!(stands > 0.0)) { stands = 0.0; return true; }
        way = unpackNormal(v.x);
        far = f16tof32(v.z & 65535u);
        came = unpack9(v.y) / old.exposure;
        if (far > 5000.0) return true; 
        
        float2 uv = (float2(q) + 0.5) / float2(gFull);
        float3 from = (old.x * (uv.x * 2.0 - 1.0) + old.y * (1.0 - 2.0 * uv.y) + old.z) * z + moved, to = from + way * far - s.p;
        face = endFace(seen_.Load(endAt(which, side)));
        float r2 = dot(to, to), ratio = bent(way, far, to, r2, face);
        if (!(ratio > 0.0) || (k != 1u && far < 4.0 * distance(from, s.p))) { stands = 0.0; age = 0.0; continue; }
        way = to * rsqrt(r2); far = sqrt(r2); stands *= ratio;
        return true;
    }
    stands = 0.0; age = 0.0;
    return false;
}


groupshared uint gsMirrored, gsPeople; 



uint filmBy(uint4 g, uint stuff, uint other) { return !WET || (g.w >> 31) == 0u || (g.z & 128u) == 0u || isHair(stuff, gTick) ? 0u : other >> 30 ? other : FILM_ALONE; }
uint filmAt(uint4 g, uint index) { uint stuff = seen_.Load(stuffAt(index)), other = seen_.Load(OFF_DYE + index * 4u); return filmBy(g, stuff, other); }
bool filmIsSecond(uint film) { return film >> 30 == 1u || film >> 30 == 2u; }

float filmRough(uint4 g, uint film)
{
    float its = float((film >> 24) & 63u) / 63.0;
    return filmIsSecond(film) ? its * float(g.z & 127u) / 127.0 : film >> 30 == 3u ? its : float((g.w >> 24) & 127u) / 127.0;
}
float topRough(uint4 g, uint film) { return filmIsSecond(film) ? filmRough(g, film) : float((g.w >> 24) & 127u) / 127.0; }

Pixel layerOn(Pixel s, uint faces, float rough)
{
    Pixel c = s;
    c.n = oct24(faces);
    c.rough = rough;
    c.alpha = max(c.rough * c.rough, 0.0025);
    c.nv = dot(c.n, c.back);
    if (c.nv < 0.02) { c.n = normalize(c.n + c.back * (0.02 - c.nv)); c.nv = max(dot(c.n, c.back), 0.02); }
    c.t = 0.0; c.much = 0.0;
    c.slant = stretch(c, c.alpha, c.back);
    return c;
}
struct Place
{
    Pixel s, c;       
    Pixel m;          
    bool apart;       
    bool swapped;     
    bool farOfTop;    
    uint layers;      
                      
    bool coat, plant; 
    float thin;       
    float3 through;   
    float front, ahead; 
    bool coatRay;     
    bool velvet;      
    bool one;         
    bool turns, waits; 
    bool keep;        
};
bool isCloth(uint stuff) { return (stuff & (STUFF_VELVET | STUFF_CLOTH)) == (STUFF_VELVET | STUFF_CLOTH); }
float3 throughCloth(uint stuff)
{
    uint at = OFF_CLOTH + (stuff >> 31 ? 0u : 32u);
    float3 colour = asfloat(seen_.Load3(at)), how = asfloat(seen_.Load3(at + 16u));
    float left = 1.0 - float((stuff >> 26) & 31u) / 31.0;
    float3 e = exp2(-0.48089835 * lerp(how.y, how.z, left > 0.0 ? pow(left, how.x) : 0.0) / max(colour, 1e-4)), t = 0.75 * e * (e * e + 3.0);
    return any(colour > 0.0) && all(isfinite(t)) ? t : 0.0;
}
float thinBy(uint stuff)
{
    if (((stuff >> 23) & 7u) != (gTick & 7u)) return 0.0;
    return isCloth(stuff) ? (lum(throughCloth(stuff)) > 0.01 ? 1.0 : 0.0) : float(stuff >> 26) / 63.0;
}
float thinAt(uint index) { return thinBy(seen_.Load(stuffAt(index))); }
bool thinEnough(float thin) { return thin > 0.08; } 

void sheetSeen(uint record, uint stuff, float thin, bool free, float by)
{
    uint head = recordWord(record, 0);
    if ((head & 7u) != 0u) return;
    bool cloth = isCloth(stuff);
    if (cloth) thin = saturate(lum(throughCloth(stuff)) / CLOTH_MOST);
    uint2 key = sheetKey(record, head);
    uint2 was = world.Load2(key.x);
    float share = 0.25;
    if (!((was.x ^ key.y) >> 8)) { thin = lerp(float((was.x >> 1) & 127u) / 127.0, thin, free ? 1.0 / 16.0 : 0.0); share = float((was.y >> 16) & 255u) / 255.0; }
    share = lerp(share, free ? 1.0 : 0.0, 1.0 / 16.0);
    world.Store2(key.x, uint2(key.y | uint(saturate(thin) * 126.0 + by) << 1 | (cloth ? 1u : 0u), head >> 22 | uint(share * 254.0 + by) << 16));
}


bool turnsAt(uint2 id) { return ((id.x ^ id.y ^ gTick) & 1u) != 0u; }

Place place(uint2 id, uint index, uint4 g, float z)
{
    Place o;
    Pixel s;
    s.z = z; s.n = unpackNormal(g.y); s.p = viewRay(id) * z; s.back = -normalize(s.p);
    uint outside_ = seen_.Load(OFF_SUN + index * 4u), said = seen_.Load(stuffAt(index)), stuff = said, dye = seen_.Load(OFF_DYE + index * 4u);
    s.g = planeAt(index, s.rough);
    
    s.nv = dot(s.n, s.back);
    if (s.nv < 0.02) { s.n = normalize(s.n + s.back * (0.02 - s.nv)); s.nv = max(dot(s.n, s.back), 0.02); }
    Outer outer;
    unpackOuter(outside_, outer);
    
    s.hair = THROUGH && isHair(stuff, gTick);
    s.person = outer.person || s.hair;
    s.from = startOf(outer, s.p, s.g, s.back, z);
    
    
    o.coat = (g.w >> 31) != 0u && !s.person;
    if (o.coat) s.rough = float(g.z & 127u) / 127.0;
    s.alpha = max(s.rough * s.rough, 0.0025);
    s.t = 0.0; s.much = 0.0; s.runs = s.dye = 0.0; s.sure = 0.0;
    [branch] if (s.hair)
    {
        float3 root = float3(dye & 255u, (dye >> 8) & 255u, (dye >> 16) & 255u) / 255.0;
        s.dye = hairDye(root * root);
        s.runs = octDecode(float2(stuff & 255u, (stuff >> 8) & 255u) / 255.0);
        if (s.runs.z > 0.0) s.runs = -s.runs;
        s.sure = saturate(-4.0 * s.runs.z);
    }
    if (isHair(stuff, gTick)) stuff = 0u;
    if (((stuff >> 23) & 7u) != (gTick & 7u) || !(stuff >> 16)) stuff = 32u << 16;
    float much = (float((stuff >> 16) & (stuff & STUFF_VELVET ? 62u : 63u)) - 32.0) / 32.0;
    if (much != 0.0)
    {
        float3 along = octDecode(float2(stuff & 255u, (stuff >> 8) & 255u) / 255.0);
        along -= s.n * dot(along, s.n);
        if (dot(along, along) > 0.05)
        {
            s.t = normalize(along); s.much = much;
        }
    }
    
    if (s.hair && abs(dot(s.runs, s.n)) < 0.95) { s.t = normalize(s.runs - s.n * dot(s.runs, s.n)); s.much = -0.8; }
    s.slant = stretch(s, s.alpha, s.back);
    s.even = s.person ? 0.0 : spreads(s.alpha, s.nv);
    uint film = filmBy(g, said, dye);
    
    o.velvet = o.coat && (stuff & STUFF_VELVET) && !film;
    Pixel c = s, m = s;
    [branch] if (o.coat) c = layerOn(s, filmIsSecond(film) ? film & 0xffffffu : g.z >> 8, topRough(g, film));
    o.swapped = o.coat && filmIsSecond(film);
    o.apart = film && (s.person || film >> 30 == 3u);
    
    [branch] if (o.apart) m = layerOn(s, s.person ? g.z >> 8 : film & 0xffffffu, s.person ? topRough(g, 0u) : filmRough(g, film));
    o.coatRay = o.coat && c.rough < 0.55 && !o.velvet; 
    o.farOfTop = o.coatRay && film >> 30 != 1u;
    o.layers = !o.coat ? (o.apart ? 8u : 0u) : !film ? 1u : o.swapped ? 3u : o.apart ? 4u : 2u;
    o.thin = s.person || o.coatRay ? 0.0 : thinBy(said);
    if (!thinEnough(o.thin)) o.thin = 0.0;
    bool cloth = o.thin > 0.0 && isCloth(stuff);
    o.through = cloth ? throughCloth(stuff) : throughOf(o.thin);
    o.front = cloth ? 1.0 : frontOf(o.thin);
    o.ahead = cloth ? 0.0 : aheadOf(o.thin);
    o.plant = o.thin > 0.0 && isPlant(stuff);
    
    
    o.one = !o.apart && s.rough >= (o.coat ? DULL_LEAST : ONE_FROM) && !(outside_ & OUT_TWO);
    o.turns = GLINTS && GLITTER && (outside_ & OUT_TWO);
    o.waits = o.turns && !turnsAt(id);
    
    o.keep = !s.person;
    o.s = s; o.c = c; o.m = m;
    return o;
}

Mirrors mirrorsOf(Place o, Pixel s, bool behind)
{
    Mirrors v;
    v.m = s; v.c = o.c;
    v.two = o.coat && !behind; v.apart = o.apart && !behind; v.free = WET && (v.two || v.apart);
    if (v.apart) v.m = o.m;
    v.ahead = behind ? o.ahead : 0.0;
    v.rm = 2.0 * v.m.nv * v.m.n - v.m.back; v.rc = 2.0 * v.c.nv * v.c.n - v.c.back;
    return v;
}


float2 counts(Pixel s, float3 d, bool one, out float lobe)
{
    float nl = dot(d, s.n);
    lobe = 0.0;
    if (!(nl > 0.0)) return 0.0;
    float3 h = normalize(d + s.back);
    float light = nl * INV_PI * spread(s, nl, saturate(dot(h, s.back)));
    if (!one) return float2(light, 0.0);
    lobe = facets(s, s.alpha, h) / (2.0 * (s.nv + s.slant));
    return float2(light, shadowing(s, d) * lobe);
}

float worth(float3 light, float2 c) { return lum(light) * (c.x + 0.25 * c.y); }


static uint2 gSparks;
uint sparksAt(uint index) { return OFF_SPARKS + index * 8u; }
uint2 sparksOf(float3 own, float3 plain, float as)
{
    float most = max(plain.x, max(plain.y, plain.z));
    if (!(most * as > 1e-7) || !all(isfinite(own)) || !all(isfinite(plain * as))) return 0u;
    
    float3 more = select(plain > 0.002 * most, own / max(plain, 1e-30), lum(own) / max(lum(plain), 1e-30));
    return uint2(pack9(min(more, 1000.0)), pack9(plain * as));
}



void together(uint index, Place o, bool known, float3 lit, float3 gleam, float3 other, float away, float3 lampLit, float3 lampSpots, float3 lampBack, float3 coatSpots, float3 open, float shade, float wide, float top, bool sparked, float3 signs[2], float3 lamps[2])
{
    uint through = 0xffffffffu;
    gSparks = 0u;
    if (known)
    {
        Pixel s = o.s, m = o.m;
        float power = gCam.exposure, rough = m.rough, nv = m.nv;
        float3 light = lit;
        
        
        
        if (s.person) gleam = bounded(gleam, 6.0 * float(gsMirrored) / (256.0 * float(max(gsPeople, 1u))) * gLevel / gCam.exposure);
        
        
        
        
        
        float dull = max(smoothstep(0.2, 0.55, m.rough), s.person ? 1.0 : 0.0);
        float left = lerp(1.0, s.person ? max(veil(m, open, wide), 1e-3) : shade, dull);
        float3 third = 0.0; 
        if (o.coat)
        {
            float over = lerp(1.0, shade, smoothstep(0.2, 0.55, o.c.rough));
            
            third = o.velvet ? (light + lampLit) * over : (o.coatRay ? other : light * whole(o.c.rough, o.c.nv)) * over + bounded(coatSpots, 32.0 * top);
        }
        light *= shade;
        
        
        if (s.person) light += other * shade;
        
        if (o.thin > 0.0)
        {
            light += (other * (AROUND_THROUGH * sqrt(shade)) + lampBack) * o.through;
            lampLit *= o.front;
        }
        gleam = gleam * left + lampSpots;
        if (!s.person) { light += lampLit; lampLit = 0.0; }
        
        if (o.swapped) through = pack9(third * (power / whole(o.c.rough, o.c.nv)));
        else if (o.coat)
        {
            
            
            through = pack9(gleam * (power / whole(rough, nv)));
            gleam = third;
            rough = o.c.rough; nv = o.c.nv;
        }
        else if (s.person) through = pack9(lampLit * power);
        light *= power;
        float as = power / (o.velvet ? 1.0 : whole(rough, nv));
        gleam *= as;
        
        if (sparked) { float part = o.coat ? lerp(1.0, shade, smoothstep(0.2, 0.55, o.c.rough)) : left; gSparks = sparksOf(signs[0] * part + lamps[0], signs[1] * part + lamps[1], as); }
        lit = light;
        InterlockedAdd(gsSum[2], uint(min(lum(light) / gLevel, 64.0) * 256.0));
        InterlockedAdd(gsSum[3], 1u);
        if (PAINTED)
        {
            lit = 0.0; gleam = float3(4.0 * gLevel, 0.0, 0.0);
            through = s.person ? 0u : pack9(float3(0.0, 4.0 * gLevel, 0.0));
        }
    }
    
    world.Store2(OFF_LIGHT + index * 8u, packHalf4(lit, known && o.s.person ? 1.0 + saturate(shade) : 0.0));
    world.Store(OFF_THRU + index * 4u, through);
    world.Store2(OFF_GLOW + index * 8u, packHalf4(gleam, away));
}

void weighLevel()
{
    if (gsSum[3] > 0u && gsSum[2] > 0u)
    {
        float mean = float(gsSum[2]) / (256.0 * float(gsSum[3])) * gLevel;
        world.InterlockedAdd(704, uint(clamp(log2(max(mean, 1e-6)) + 24.0, 0.0, 48.0) * 256.0));
        world.InterlockedAdd(708, 1u);
    }
}






#define FOLD_LEAST 0.05
float3 unfolded(float4 light) { return light.rgb / max(light.w - 1.0, FOLD_LEAST); }
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void skin(uint3 id : SV_DispatchThreadID)
{
    header();
    if (any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x, beside = seen_.Load(OFF_THRU + index * 4u);
    float4 own = unpackHalf4(seen_.Load2(OFF_LIGHT + index * 8u));
    if (own.w < 0.5 || beside == 0xffffffffu) return;
    uint2 g = seen_.Load2(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    float3 n = unpackNormal(g.y), p = viewRay(id.xy) * z;
    float wide = clamp(0.03 * float(gFull.y) / max(2.0 * z * length(gCam.y), 1e-3), 2.0, 12.0);
    float turn = 6.28318530718 * float(hash32(index ^ hash32(gTick)) >> 8) / 16777216.0;
    float4 v[17];
    v[0] = float4(unfolded(own), 1.0);
    float mean = lum(v[0].rgb), total = 1.0;
    [loop] for (uint i = 1u; i < 17u; i++)
    {
        float a = turn + 2.39996323 * float(i), r = wide * sqrt((float(i) - 0.5) / 16.0);
        int2 q = int2(id.xy) + int2(round(float2(cos(a), sin(a)) * r));
        v[i] = 0.0;
        if (any(q < 0) || any(q >= int2(gFull))) continue;
        uint j = uint(q.y) * gFull.x + uint(q.x);
        float4 c = unpackHalf4(seen_.Load2(OFF_LIGHT + j * 8u));
        uint2 f = seen_.Load2(OFF_FG + j * 16u);
        if (c.w < 0.5 || !all(isfinite(c.rgb))) continue;
        float same = saturate(dot(n, unpackNormal(f.y)));
        same *= same; same *= same;
        float w = same * exp(-abs(dot(viewRay(uint2(q)) * asfloat(f.x) - p, n)) / (0.008 + 0.002 * z));
        v[i] = float4(unfolded(c), w);
        mean += w * lum(v[i].rgb); total += w;
    }
    mean /= total;
    float even = 0.0;
    uint k;
    [loop] for (k = 0u; k < 17u; k++) even += v[k].w * min(lum(v[k].rgb), 4.0 * mean);
    even /= total;
    float3 sum = 0;
    [loop] for (k = 0u; k < 17u; k++) sum += v[k].w * bounded(v[k].rgb, 4.0 * even);
    world.Store(OFF_THRU + index * 4u, pack9(sum / total * max(own.w - 1.0, FOLD_LEAST) + unpack9(beside)));
}






#ifdef HAZE










#define HINT_LEAST 48.0 
#define NO_HINT 0xffffffffu
#define HINT_KEEP 0.97
#define CUT_KEEP 0.99
#define CUT_SOON 0.9
#define CUT_STRAY 2.5
#define CUT_LEAST 256.0



#define HINT_NEW 0xfffffff0u
float hintKnows(uint v) { return v >= HINT_NEW ? 0.0 : f16tof32(v & 65535u); }
float hintUsual(uint v) { return f16tof32(((v >> 16) & 0x1fffu) << 3); }

#define INNER 0.02 
uint innerBy(uint hint)
{
    if (hint >= HINTS || !sunHigh()) return 0u;
    uint v = seen_.Load(OFF_HINT + hint * 16u + 8u);
    if (!(hintKnows(v) >= HINT_LEAST)) return 0u;
    return PI * hintUsual(v) * gLevel / max(gCam.exposure, 1e-20) < INNER * lum(asfloat(seen_.Load3(64))) ? 1u : 2u;
}
uint packKnows(float many, float usual, uint side) { return f32tof16(min(many, 60000.0)) | (f32tof16(clamp(usual, 1e-4, 60000.0)) >> 3) << 16 | side << 29; }


uint cutLog(float v, float least, float steps, float top) { return uint(clamp((log2(max(v, 1e-30)) - least) * steps + 0.5, 0.0, top)); }
uint packCut(float soon, float ways, float waysSoon) { return cutLog(soon, -20.0, 128.0, 4095.0) | cutLog(ways, 0.0, 42.0, 1023.0) << 12 | cutLog(waysSoon, 0.0, 42.0, 1023.0) << 22; }
float cutWays(uint v) { return ((v >> 12) & 1023u) ? exp2(float((v >> 12) & 1023u) / 42.0) : 0.0; }
float2 cutSoon(uint v) { return float2((v & 4095u) ? exp2(float(v & 4095u) / 128.0 - 20.0) : 0.0, v >> 22 ? exp2(float(v >> 22) / 42.0) : 0.0); }
float3 sideWay(uint side) { float s = side & 1u ? -1.0 : 1.0; return side < 2u ? float3(s, 0, 0) : side < 4u ? float3(0, s, 0) : float3(0, 0, s); }




#define HINT_LEAN 0.3 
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
    [unroll] for (uint i = 0; i < 4u; i++) if (seen_.Load(OFF_HINT + (k.y + i) * 16u) == k.x) return k.y + i;
    return NO_HINT;
}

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
    [unroll] for (i = 0; i < 4u; i++) { uint2 v = seen_.Load2(OFF_HINT + (first + i) * 16u); keys[i] = v.x; used[i] = v.y; }
    [unroll] for (i = 0; i < 4u; i++) if (keys[i] == key) return first + i;
    if (!make) return NO_HINT;
    uint best = 4u, age = 8u;
    [unroll] for (i = 0; i < 4u; i++) { uint its = keys[i] == 0u ? 0xffffffffu : gTick - used[i]; if (its > age) { age = its; best = i; } }
    if (best == 4u) return NO_HINT;
    uint old, at_ = OFF_HINT + (first + best) * 16u;
    world.InterlockedCompareExchange(at_, keys[best], key, old);
    if (old == key) return first + best;
    if (old != keys[best]) return NO_HINT;
    
    
    uint from = hintFind(hintKey(at, n, side, size * 2.0, level + 1u)), to = first + best;
    if (from == NO_HINT && level > 0u) from = hintFind(hintKey(at, n, side, size * 0.5, level - 1u));
    uint2 knew = from == NO_HINT ? uint2(HINT_NEW | side, 0u) : seen_.Load2(OFF_HINT + from * 16u + 8u);
    if (hintKnows(knew.x) >= HINT_LEAST)
    {
        [loop] for (uint j = 0; j < HINT_BYTES; j += 16u) world.Store4(OFF_HINT_WAY + to * HINT_BYTES + j, seen_.Load4(OFF_HINT_WAY + from * HINT_BYTES + j));
        uint4 cut = seen_.Load4(OFF_HINT_CUT + from * CUT_BYTES + 32u);
        float2 soon = cutSoon(cut.w);
        world.Store4(OFF_HINT_CUT + to * CUT_BYTES + 48u, seen_.Load4(OFF_HINT_CUT + from * CUT_BYTES + 48u));
        world.Store3(OFF_HINT_CUT + to * CUT_BYTES + 68u, seen_.Load3(OFF_HINT_CUT + from * CUT_BYTES + 68u));
        world.Store4(OFF_HINT_CUT + to * CUT_BYTES + 32u, uint4(cut.xyz, packCut(soon.x, min(cutWays(cut.w), HINT_HEIR), min(soon.y, 0.25 * HINT_HEIR))));
    }
    else { knew = uint2(HINT_NEW | side, 0u); world.Store(OFF_HINT_CUT + to * CUT_BYTES + 72u, 0u); }
    if (SIGNS)
    {
        
        uint near_ = nearAt(to), i_;
        bool goes_on = hintKnows(knew.x) >= HINT_LEAST;
        [unroll] for (i_ = 1u; i_ < 2u + (NEAR_ALL + NEAR_SHOWN) / 4u; i_++) world.Store4(near_ + i_ * 16u, goes_on ? seen_.Load4(nearAt(from) + i_ * 16u) : 0u);
        [unroll] for (i_ = 2u + (NEAR_ALL + NEAR_SHOWN) / 4u; i_ < NEAR_BYTES / 16u; i_++) world.Store4(near_ + i_ * 16u, 0u);
        world.Store(near_ + 16u, 0u); world.Store(near_ + 28u, 0u);
        world.Store4(near_, uint4(asuint(at), goes_on ? seen_.Load(nearAt(from) + 12u) : 0u));
    }
    world.Store3(at_ + 4u, uint3(gTick, knew.x, knew.y & 0xff000000u));
    return to;
}

uint hintNear(float3 p, float3 n, float away, uint turn)
{
    float3 t, k; frame(n, t, k);
    uint level, side = hintSide(n, turn);
    float2 u = (float2(turn & 65535u, turn >> 16) / 65536.0 - 0.5) * (4.0 * cellSize(away, level));
    
    float size = 4.0 * cellSize(away, level);
    uint3 one = hintKey(p + gCam.position + t * u.x + k * u.y, n, side, size, level), two = hintKey(p + gCam.position, n, side, size, level), first[4], second[4];
    uint2 hint = NO_HINT, knows = 0u;
    uint i;
    [unroll] for (i = 0u; i < 4u; i++) { first[i] = seen_.Load3(OFF_HINT + (one.y + i) * 16u); second[i] = seen_.Load3(OFF_HINT + (two.y + i) * 16u); }
    [unroll] for (i = 4u; i-- > 0u;)
    {
        bool2 its = bool2(first[i].x == one.x, second[i].x == two.x);
        hint = select(its, uint2(one.y, two.y) + i, hint); knows = select(its, uint2(first[i].z, second[i].z), knows);
    }
    
    return hintKnows(knows.x) >= HINT_LEAST ? hint.x : hintKnows(knows.y) >= HINT_LEAST ? hint.y : NO_HINT;
}
uint hintBin(float3 d) { uint2 q = min(uint2(octEncode(d) * 8.0), 7u); return q.y * 8u + q.x; }
float3 hintWay(uint bin, float2 u) { return octDecode((float2(bin & 7u, bin >> 3) + u) / 8.0); }

float hintFaces(float3 way, float3 n) { return saturate((dot(way, n) + 0.2) / 1.2); }

#define FINER 4u
uint finesOf(uint hint) { return seen_.Load(OFF_HINT_CUT + hint * CUT_BYTES + 72u); }

uint fineOf(uint fines, uint bin)
{
    bool4 its = (uint4(fines, fines >> 8, fines >> 16, fines >> 24) & 255u) == (bin | 128u);
    return its.x ? 0u : its.y ? 1u : its.z ? 2u : its.w ? 3u : FINER;
}

uint hintPlace(uint fines, float3 d)
{
    uint2 q = min(uint2(octEncode(d) * 32.0), 31u), c = q >> 2, p = q & 3u;
    uint bin = c.y * 8u + c.x, fine = fineOf(fines, bin);
    return fine < FINER ? 64u + fine * 16u + p.y * 4u + p.x : bin;
}

float2 finePart(uint part, float2 u) { return (float2(part & 3u, part >> 2) + u) * 0.25; }

float hintFrom(uint hint, float3 d) { return asfloat(seen_.Load(OFF_HINT_WAY + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u)) * gLevel / max(gCam.exposure, 1e-20); }
float hintTotal(uint packed) { return asfloat((packed & 0x3ffffu) << 13); }

float hintChance(uint packed, float3 d, float3 n)
{
    
    uint hint = packed >> 18, at = OFF_HINT_WAY + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u;
    float its = asfloat(world.Load(at)) * hintFaces(hintWay(hintBin(d), 0.5), n), s = abs(d.x) + abs(d.y) + abs(d.z);
    return 16.0 * its / (hintTotal(packed) * s * s * s);
}
float sq(float x) { return x * x; }


void teach(uint hint, float3 d, float3 came)
{
    uint at = OFF_HINT_NEW + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u, old;
    world.InterlockedAdd(at, uint(min(sq(lum(came) * gCam.exposure / gLevel), 65000.0) * 8.0 + 0.5), old);
    world.InterlockedAdd(at + 4u, 1u, old);
}

float openThere(uint hint) { return float(seen_.Load(OFF_HINT + hint * 16u + 12u) >> 24) / 255.0; }




struct Cut
{
    float3 lean; 
    float least; 
};
Cut cutOf(uint hint) { Cut c; c.lean = asfloat(seen_.Load3(OFF_HINT_CUT + hint * CUT_BYTES + 48u)); c.least = asfloat(seen_.Load(OFF_HINT_CUT + hint * CUT_BYTES + 68u)); return c; }

float cutFaces(Cut c, float3 n)
{
    float one_ = length(c.lean), x = dot(c.lean, n), k = 0.3 * saturate(1.0 - one_);
    return one_ > 0.0 ? max(0.5 * (x + sqrt(x * x + k * k)), 0.01) : 1.0;
}

float cutFalls(Cut c, float3 n)
{
    float more = cutFaces(c, n) - c.least;
    return 0.5 * (more + sqrt(more * more + 0.003));
}



void teachCut(uint hint, float3 cut, float left, float3 lean, float stays, float3 n, uint ways, uint dice)
{
    uint at = OFF_HINT_CUT + hint * CUT_BYTES, old;
    Cut c = cutOf(hint);
    float falls = cutFalls(c, n), as_ = gCam.exposure / gLevel, high = max(cut.x, max(cut.y, cut.z)) * as_;
    world.InterlockedAdd(at + 12u, ways, old);
    world.InterlockedAdd(at + 28u, uint(falls * float(ways) * 1024.0 + 0.5), old);
    if (left > 0.0) world.InterlockedAdd(at + 80u, uint(min(left * as_, 2000.0) * 64.0 + float(dice >> 8) * 0x1p-24), old);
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
    
    uint least = uint(stays * cutFaces(c, n) * as_ + 0.5);
    if (least) world.InterlockedAdd(at + 64u, least, old);
}

bool cutKnown(uint hint, out float3 back, out float face, out float left)
{
    uint4 v = seen_.Load4(OFF_HINT_CUT + hint * CUT_BYTES + 32u);
    uint falls = seen_.Load(OFF_HINT_CUT + hint * CUT_BYTES + 60u), stays = seen_.Load(OFF_HINT_CUT + hint * CUT_BYTES + 76u);
    bool known = cutWays(v.w) > CUT_LEAST && all(isfinite(asfloat(v.xyz)));
    face = max(asfloat(falls), 1e-3);
    left = asfloat(stays) * (gLevel / max(gCam.exposure, 1e-20));
    if (!isfinite(left)) left = 0.0;
    back = known ? asfloat(v.xyz) * (gLevel / max(gCam.exposure, 1e-20)) : 0.0;
    return known;
}

groupshared float2 gsTold[64], gsFine[64]; 
groupshared uint gsCame[64], gsFineCame[64], gsFines;
float2 hintTold(uint at, uint2 found, bool new_)
{
    uint kept = new_ ? 0u : world.Load(at + 4u);
    float had = min(f16tof32(kept >> 16), 512.0) * HINT_KEEP, many = had + float(found.y), mean = many > 0.0 ? (f16tof32(kept) * had + float(found.x) / 8.0) / many : 0.0;
    return isfinite(mean) ? float2(mean, many) : 0.0;
}
uint packTold(float2 told) { return f32tof16(min(told.x, 60000.0)) | f32tof16(min(told.y, 60000.0)) << 16; }
float hintWorth(float2 told, float else_, float least) { return sqrt(max((told.x * told.y + else_) / (told.y + 1.0), least)) + 1e-9; }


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
    gTick = seen_.Load(0);
    uint hint = group.y * 256u + group.x, at = OFF_HINT_WAY + hint * HINT_BYTES + lane * 8u, new_ = OFF_HINT_NEW + hint * HINT_BYTES + lane * 8u, i;
    uint4 head = seen_.Load4(OFF_HINT + hint * 16u);
    bool now = head.x != 0u && gTick - head.y <= 1u, first = head.z >= HINT_NEW;
    uint fines = first ? 0u : finesOf(hint), slot = lane >> 4, mine = (fines >> (slot * 8u)) & 255u;
    gsTold[lane] = gsFine[lane] = 0.0; gsCame[lane] = gsFineCame[lane] = 0u;
    if (now)
    {
        uint2 found = world.Load2(new_), finer = world.Load2(new_ + 512u);
        gsTold[lane] = hintTold(at, found, first); gsCame[lane] = found.y;
        if (mine) { gsFine[lane] = hintTold(at + 512u, finer, first); gsFineCame[lane] = finer.y; }
        world.Store2(new_, 0u); world.Store2(new_ + 512u, 0u);
    }
    GroupMemoryBarrierWithGroupSync();
    if (!now) return;
    
    uint fine = fineOf(fines, lane);
    if (fine < FINER)
    {
        float2 told = 0.0;
        uint came_ = 0u;
        [unroll] for (i = 0u; i < 16u; i++) { told += gsFine[fine * 16u + i]; came_ += gsFineCame[fine * 16u + i]; }
        gsTold[lane] = float2(told.x / 16.0, told.y); gsCame[lane] = came_;
    }
    GroupMemoryBarrierWithGroupSync();
    float2 all_ = 0.0;
    [loop] for (i = 0u; i < 64u; i++) all_ += float2(gsTold[i].x * min(gsTold[i].y, 1.0), min(gsTold[i].y, 1.0));
    float usual = all_.x / max(all_.y, 1e-3);
    if (lane == 0u)
    {
        
        float3 up = sideWay(first ? head.z & 7u : head.z >> 29);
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
    
    float mean_ = hintWorth(gsTold[lane], usual, 0.0004 * usual);
    if (fine < FINER && fineOf(gsFines, lane) == fine)
    {
        mean_ = 0.0;
        [unroll] for (i = 0u; i < 16u; i++) mean_ += fineWorth(fine, i, gsTold[lane].x, usual) / 16.0;
    }
    world.Store2(at, uint2(asuint(mean_), packTold(gsTold[lane])));
    uint its = (gsFines >> (slot * 8u)) & 255u;
    if (its)
    {
        
        float2 whole_ = gsTold[its & 63u];
        if (its == mine) world.Store2(at + 512u, uint2(asuint(fineWorth(slot, lane & 15u, whole_.x, usual)), packTold(gsFine[lane])));
        else world.Store2(at + 512u, uint2(asuint(hintWorth(whole_, usual, 0.0004 * usual)), packTold(float2(whole_.x, clamp(whole_.y / 16.0, 0.25, 4.0)))));
    }
    if (lane == 0u && (first || gsFines != fines)) world.Store(OFF_HINT_CUT + hint * CUT_BYTES + 72u, gsFines);
    if (lane == 0u)
    {
        
        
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
        uint2 stayed = world.Load2(cutAt + 76u);
        float left = head.z >= HINT_NEW || !isfinite(asfloat(stayed.x)) ? 0.0 : asfloat(stayed.x);
        if (!all(isfinite(asfloat(kept.xyz))) || !all(isfinite(which)) || !isfinite(least)) { kept = 0u; which = 0.0; least = 0.0; }
        float3 back = asfloat(kept.xyz), told = float3(cut.xyz) / 64.0;
        which.xyz *= lum(back); least *= lum(back);
        float ways = float(cut.w), of_ = cutWays(kept.w);
        float2 soon = cutSoon(kept.w);
        
        
        float changed = asfloat(seen_.Load(992));
        float anew = changed >= 0.0 ? saturate(2.0 * changed) : 0.0;
        of_ = min(of_, 1e6) * lerp(CUT_KEEP, 0.02, anew); soon.y = min(soon.y, 1e6) * lerp(CUT_SOON, 0.02, anew);
        back = of_ + ways > 0.0 ? (back * of_ + told) / (of_ + ways) : 0.0;
        which = of_ + ways > 0.0 ? (which * of_ + float4(float3(int3(by_.xyz)) / 64.0, float(by_.w) / 1024.0)) / (of_ + ways) : 0.0;
        left = of_ + ways > 0.0 ? (left * of_ + float(stayed.y) / 64.0) / (of_ + ways) : 0.0;
        least = of_ + ways > 0.0 ? (least * of_ + float(world.Load(cutAt + 64u)) / 64.0) / (of_ + ways) : 0.0;
        least = min(least / max(lum(back), 1e-20), 0.95);
        which.xyz /= max(max(lum(back), length(which.xyz)), 1e-20);
        soon.x = soon.y + ways > 0.0 ? (soon.x * soon.y + lum(told)) / (soon.y + ways) : 0.0;
        of_ += ways; soon.y += ways;
        
        
        
        float l = lum(back), held = clamp(l, soon.x / CUT_STRAY, soon.x * CUT_STRAY);
        if (held != l) { back *= l > 0.0 ? held / l : 0.0; of_ = min(of_, 2.0 * soon.y); }
        uint sky = seen_.Load(OFF_HINT + hint * 16u + 12u), was = sky >> 24;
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
        world.Store2(cutAt + 76u, uint2(asuint(left), 0u));
    }
}
















#define SPOT_LEAST 0.5     
#define SPOT_WIDE 2.5      
#define SPOT_THIN 0.012    
#define SPOT_FINE 0.0006   
#define SPOT_BOX 8.0       
#define SPOT_OFF 0.13      
#define SPOT_LONG 192.0    
#define SPOT_OLD 240u      
#define SPOT_OUT 1.2       
#define SPOT_SHARE 0.5     
#define SPOT_FAINT 0.1     
#define SPOT_BOUND 4.0     
#define SPOT_SHOWN 8.0     
#define SPOT_MOST 65000.0  
#define SPOT_TURNS 0.2     
#define POOL_MOST 2000.0  
#define NO_SPOT 0xffffffffu
#define SHOWN_ALONE 256u   


int3 spotBox(float3 at, float3 n, float size) { return int3(floor((at + n * (SPOT_OFF * size)) / size)); } 
float spotSize(uint level) { return CELL_M * SPOT_BOX * float(1u << min(level & 255u, 15u)) * (level & SHOWN_ALONE ? 0.5 : 1.0); }




float spotSize(float3 at, float3 n, bool alone, out uint level)
{
    uint kind = alone ? SHOWN_ALONE : 0u;
    level = kind;
    [unroll] for (uint k = 1u; k < 4u; k++)
    {
        float size = spotSize(k | kind);
        if (distance((float3(spotBox(at, n, size)) + 0.5) * size, gCam.position) > (k == 1u ? 20.0 : k == 2u ? 160.0 : 640.0)) level = k | kind;
    }
    return spotSize(level);
}
uint2 spotKey(int3 c, uint level) 
{
    uint h = hash32(uint(c.x) ^ hash32(uint(c.y) ^ hash32(uint(c.z) ^ hash32(level + 0x7d0e5a31u))));
    return uint2(hash32(h ^ (uint(c.x) * 0x9e3779b1u + uint(c.y) * 0x85ebca77u + uint(c.z) * 0xc2b2ae3du + level)) | 1u, h & (SPOTS - 4u));
}

float spotBright(float3 light) { float v = felt(light) * gCam.exposure / gLevel; return isfinite(v) ? min(v, SPOT_MOST) : 0.0; }

uint spotLight(float bright, float3 light, uint dice)
{
    float2 share = saturate(light.rg / max(light.r + light.g + light.b, 1e-20)) * 15.0;
    float3 by = float3(dice & 1023u, (dice >> 10) & 1023u, (dice >> 20) & 1023u) / 1024.0;
    return uint(clamp((log2(bright) + 1.0) * 15.0 + by.x, 0.0, 255.0)) | uint(share.x + by.y) << 8 | uint(share.y + by.z) << 12;
}
float3 spotLight(uint v) { return float3(float2((v >> 8) & 15u, (v >> 12) & 15u) / 15.0, exp2(float(v & 255u) / 15.0 - 1.0)); }

uint spotHue(float3 v, uint more, uint dice)
{
    float3 by = float3(dice & 1023u, (dice >> 10) & 1023u, (dice >> 20) & 1023u) / 1024.0;
    return uint(saturate(v.x) * 254.0 + by.x) | uint(saturate(v.y) * 254.0 + by.y) << 8 | uint(clamp((log2(max(v.z, 1e-6)) + 1.0) * 60.0 + by.z, 0.0, 1023.0)) << 16 | more << 26;
}
float3 spotHue(uint v) { return float3(float2(v & 255u, (v >> 8) & 255u) / 254.0, exp2(float((v >> 16) & 1023u) / 60.0 - 1.0)); }


void spotSeen(float3 p, float3 n, float3 light, bool alone, uint turn)
{
    float bright = spotBright(light);
    if (!SIGNS || !(bright > SPOT_LEAST)) return;
    uint level, spot = NO_SPOT, seen = 0u, best = 4u, age = 8u, i;
    float3 at = p + gCam.position;
    float size = spotSize(at, n, alone, level);
    int3 c = spotBox(at, n, size);
    bool fresh = false;
    uint2 key = spotKey(c, level);
    [loop] for (i = 0u; i < 4u; i++)
    {
        uint3 v = seen_.Load3(spotAt(key.y + i));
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
        if (old == 0u) { world.Store4(spotAt(spot) + 112u, uint4(asuint(c), level)); fresh = true; }
    }
    else fresh = gTick - seen > 4u;
    [branch] if (fresh)
    {
        
        uint was = 0u;
        [loop] for (i = 0u; i < 8u; i++)
        {
            uint other = i < 4u ? level + 1u : level - 1u; 
            uint2 its = spotKey(spotBox(at, n, spotSize(other)), other);
            uint4 v = seen_.Load4(spotAt(its.y + (i & 3u)));
            if (v.x == its.x && gTick - v.y <= 4u) { was = (its.y + (i & 3u)) | (v.w & 7u) << 12 | 0x8000u; break; }
        }
        world.Store(spotAt(spot) + 60u, was);
    }
    
    if (seen == gTick && (turn & 7u)) return;
    if (seen != gTick) world.Store(spotAt(spot) + 4u, gTick);
    uint3 q = min(uint3(saturate(((at - float3(c) * size) / size + SPOT_OFF) / (1.0 + 2.0 * SPOT_OFF)) * 1024.0), 1023u);
    world.Store2(spotAt(spot) + 128u + ((turn >> 3) & 15u) * 8u, uint2(0x80000000u | q.x | q.y << 10 | q.z << 20, packEnd(n) | spotLight(bright, light, hash32(turn)) << 16));
}


uint spotOf(float3 p, float3 n, bool alone)
{
    uint level;
    float size = spotSize(p + gCam.position, n, alone, level);
    uint2 key = spotKey(spotBox(p + gCam.position, n, size), level);
    uint found = NO_SPOT;
    [unroll] for (uint i = 4u; i-- > 0u;) { uint4 v = seen_.Load4(spotAt(key.y + i)); found = select(v.x == key.x, (key.y + i) | (v.w & 7u) << 12, found); }
    return found;
}

#ifdef TILE_SPOTS




#define TILE_EACH 8u
#define TILE_LEAN 0.3   
#define TILE_BEST 0.1   
#define TILE_SURE 3.0   
groupshared uint gsSpotHint[2], gsSpotRow[2u * TILE_EACH], gsSpotPlace[2u * TILE_EACH]; 
groupshared uint4 gsSpotAt[2u * TILE_EACH], gsSpotIs[2u * TILE_EACH];
groupshared uint3 gsSpotLean[2u * TILE_EACH];
groupshared float gsSpotKey[64];
groupshared uint gsSpotTile[8]; 
uint nearbyAt(uint2 tile) { return OFF_NEARBY + (tile.y * ((gFull.x + 7u) >> 3) + tile.x) * 64u; }
#endif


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
    return spotFrom(which, seen_.Load4(at + 16u), seen_.Load4(at + 32u), seen_.Load3(at + 48u), from);
}
float3 ballOf(Spot s, float3 v)
{
    float x = v.x * s.i.x, y = (v.y - s.l.x * x) * s.i.y;
    return float3(x, y, (v.z - s.l.y * x - s.l.z * y) * s.i.z);
}
float3 outOfBall(Spot s, float3 v) { return float3(v.x / s.i.x, s.l.x * v.x + v.y / s.i.y, s.l.y * v.x + s.l.z * v.y + v.z / s.i.z); }

float ballCone(float v2) { float s2 = 1.0 / v2; return s2 / (1.0 + sqrt(max(1.0 - s2, 0.0))); }


float spotWeight(Spot s, float worth_, float3 n, float lean, out float3 v)
{
    v = ballOf(s, s.to);
    float v2 = dot(v, v), d2 = dot(s.to, s.to), wide = PI;
    if (!s.there || !(d2 > 1e-8) || !isfinite(v2)) return 0.0;
    if (v2 > SPOT_OUT) { float k2 = v2 / d2; wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (s.i.x * s.i.y * s.i.z), 6.28318530718); }
    else if (lean == 0.0) return 0.0;
    float3 l = s.to * rsqrt(d2);
    float r = min(sqrt(wide * INV_PI), 1.0) + lean;
    
    float before = saturate((dot(n, l) + r) / (1.0 + r)) * saturate((1.0 - length(s.face) - dot(s.face, l) + 0.5 * lean) * 8.0 + 0.2);
    float w = sqrt(worth_) * wide * before;
    return isfinite(w) ? w : 0.0;
}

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



uint nearPack(uint which, float worth_, float ways) { return (which & 0x7fffu) | uint(clamp((log2(max(worth_, 1e-20)) + 16.0) * 42.6 + 0.5, 1.0, 2047.0)) << 15 | uint(clamp(ways, 0.0, 63.0)) << 26; }
bool nearHas(uint e) { return ((e >> 15) & 2047u) != 0u; }
float nearWorth(uint e) { return exp2(float((e >> 15) & 2047u) / 42.6 - 16.0); }
uint nearRow(uint hint, uint j) { return nearAt(hint) + 32u + j * 4u; }
uint nearBest(uint hint, uint j) { return nearAt(hint) + 32u + (NEAR_ALL + j) * 4u; } 
uint nearTold(uint hint, uint j) { return nearAt(hint) + 32u + (NEAR_ALL + NEAR_SHOWN) * 4u + j * 8u; }

float spotShare(uint hint, float sum)
{
    float x = sum * INV_PI, usual = hint == NO_HINT ? 0.0 : hintUsual(seen_.Load(OFF_HINT + hint * 16u + 8u)), share = SPOT_SHARE * x / (x + SPOT_FAINT + 0.3 * usual);
    return share > 0.02 ? share : 0.0;
}

#ifdef TILE_SPOTS
uint tileRow(uint hint, uint j) { return j + (hint == gsSpotHint[0] ? 0u : TILE_EACH); }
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
    e = seen_.Load(nearRow(hint, j));
    if (!nearHas(e)) return false;
    s = spotFrom(e, from);
    return true;
}

uint nearPlace(bool tile, uint hint, uint j)
{
#ifdef TILE_SPOTS
    if (tile) return gsSpotPlace[tileRow(hint, j)];
#endif
    return j;
}
#ifdef TILE_SPOTS



#define TILE_SHOWN 8u
#define SHOWN_KEPT 33u 
#define SHOWN_OWN 32u
#define SHOWN_FAR 13.0  
#define SHOWN_FOR 32u   
#define SHOWN_NONE 0x7fffu
groupshared uint gsShown[TILE_SHOWN], gsShownWhich[64];
groupshared uint4 gsShownAt[TILE_SHOWN], gsShownIs[TILE_SHOWN];
groupshared uint3 gsShownLean[TILE_SHOWN];
uint ownAt(uint index) { return OFF_OWN + index * 4u; }
uint glitterAt(uint index) { return OFF_GLITTER + index * 16u; }
uint fluxAt(uint2 tile, uint wide, uint side) { return OFF_FLUX + (side * FLUX_TILES + tile.y * ((wide + 7u) >> 3) + tile.x) * 64u; }
#define GLITTER_LEAST 0.02 
#define GLITTER_BOUND 1.0 
uint shownWhich(uint v) { return v & (SPOTS - 1u); }
float shownChance(uint v) { return float((v >> 12) & 16383u) / 32768.0; }
void shownLoad(uint i, uint v)
{
    gsShown[i] = v;
    if (!((v >> 12) & 16383u)) return;
    uint at = spotAt(shownWhich(v));
    gsShownAt[i] = seen_.Load4(at + 16u); gsShownIs[i] = seen_.Load4(at + 32u); gsShownLean[i] = seen_.Load3(at + 48u);
}
Spot shownSpot(uint i, float3 from) { Spot s = spotFrom(0u, gsShownAt[i], gsShownIs[i], gsShownLean[i], from); s.there = true; return s; }

float shownShare() { float sum = 0.0; [unroll] for (uint i = 0u; i < TILE_SHOWN; i++) sum += shownChance(gsShown[i]); return sum; }

void tileSpots(uint2 tile, uint lane)
{
    if (lane < TILE_SHOWN) shownLoad(lane, seen_.Load(nearbyAt(tile) + 32u + lane * 4u));
    if (lane >= 2u * TILE_EACH) return;
    uint slot = lane / TILE_EACH, k = lane % TILE_EACH, e = 0u;
    uint4 v = seen_.Load4(nearbyAt(tile) + slot * 16u);
    uint hint = v.x - 1u, place = k < 4u ? (v.y >> (k * 8u)) & 255u : (v.z >> ((k - 4u) * 8u)) & 255u;
    if (k == 0u) gsSpotHint[slot] = hint;
    if (place && hint < HINTS) e = seen_.Load(nearRow(hint, place - 1u));
    gsSpotRow[lane] = e; gsSpotPlace[lane] = place - 1u;
    if (!nearHas(e)) return;
    uint at = spotAt(e & (SPOTS - 1u));
    gsSpotAt[lane] = world.Load4(at + 16u); gsSpotIs[lane] = world.Load4(at + 32u); gsSpotLean[lane] = world.Load3(at + 48u);
}
#endif

struct Spots { float weight[NEAR_SPOTS]; float sum, share; };
#ifdef TILE_SPOTS
#define TILE_LIGHT TILE_EACH
#else
#define TILE_LIGHT NEAR_SPOTS 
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

bool spotTaken(bool tile, uint hint, Spots o, float3 from, float pick, float2 u, inout float3 d)
{
    float left = pick * o.sum;
    uint j = 0u, last = 0u, e;
    [loop] for (; j < (tile ? TILE_LIGHT : NEAR_SPOTS); j++) if (o.weight[j] > 0.0) { last = j; left -= o.weight[j]; if (left < 0.0) break; }
    Spot s;
    if (!nearSpot(tile, hint, last, from, e, s)) return false;
    float3 v = ballOf(s, s.to);
    if (!s.there || !(dot(v, v) > SPOT_OUT)) return false;
    
    float3 way = unpackNormal(packNormal(spotWay(s, v, u)));
    if (!(spotChance(s, v, way) > 0.0)) return false;
    d = way;
    return true;
}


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


float spotMixed(SpotsMet o, uint k, float others) { return (1.0 - o.share) * others + o.share * o.chance[k]; }
float spotLeft(SpotsMet o, uint k, float others) { return o.share > 0.0 && o.chance[k] > 0.0 ? saturate((1.0 - o.share) * others / spotMixed(o, k, others)) : 1.0; }
float spotSpare(SpotsMet o) { return o.share > 0.0 ? SPOT_BOUND * o.sum * INV_PI / o.share * gLevel / max(gCam.exposure, 1e-20) : 0.0; }
#ifdef TILE_SPOTS




struct Lobe { Pixel s; float3 r; float alpha, seen; }; 
#define LOBE_LEAST 0.004 
#define SHOWN_WIDER 0.12 
bool dull_(Pixel s) { return mirrorSpread(s.rough) * (1.0 - abs(s.much)) > LOBE_LEAST; }
Lobe lobeOf(Pixel s)
{
    Lobe b;
    b.s = s; b.r = 2.0 * s.nv * s.n - s.back; b.alpha = max(mirrorSpread(s.rough), LOBE_LEAST);
    b.seen = 0.5 / (s.nv + stretch(s, b.alpha, s.back));
    return b;
}

float lobeChance(Lobe b, float3 d) { return dot(d, b.s.n) > 0.0 ? facets(b.s, b.alpha, normalize(d + b.s.back)) * b.seen : 0.0; }

float lobeWeight(Spot s, float worth_, Lobe b, out float3 v, out float gives)
{
    v = ballOf(s, s.to); gives = 0.0;
    float v2 = dot(v, v), d2 = dot(s.to, s.to);
    if (!s.there || !(d2 > 1e-8) || !(v2 > SPOT_OUT) || !isfinite(v2)) return 0.0;
    float k2 = v2 / d2, wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (s.i.x * s.i.y * s.i.z), 6.28318530718);
    
    float3 l = s.to * rsqrt(d2), off = b.r - l * dot(b.r, l);
    float away = length(off), its = dot(b.r, l) > 0.0 && away <= sqrt(wide * INV_PI) ? 1.0 : sqrt(wide * INV_PI) / max(away, 1e-6);
    float met = wide * lobeChance(b, its >= 1.0 ? b.r : normalize(l + off * its)); 
    gives = sqrt(worth_) * min(met, 1.0) * saturate((1.0 - length(s.face) - dot(s.face, l)) * 8.0 + 0.2);
    if (!isfinite(gives)) gives = 0.0;
    return gives / (1.0 + 16.0 * met * met);
}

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


void tileChosen(uint lane, float3 from0, float3 from1, float3 n0, float3 n1, uint turn)
{
    uint slot = lane >> 5, i = lane & 31u, first = slot * 32u, hint = gsSpotHint[slot], e = 0u;
    uint4 at_ = 0u, is_ = 0u;
    uint3 lean = 0u;
    float key = 0.0;
    if (slot && hint == gsSpotHint[0]) hint = NO_HINT;
    turn += slot;
    if (i < NEAR_SPOTS)
    {
        if (hint != NO_HINT) e = seen_.Load(nearRow(hint, i));
        [branch] if (nearHas(e))
        {
            uint at = spotAt(e & (SPOTS - 1u));
            at_ = seen_.Load4(at + 16u); is_ = seen_.Load4(at + 32u); lean = seen_.Load3(at + 48u);
            float3 v;
            
            key = spotWeight(spotFrom(e, at_, is_, lean, slot ? from1 : from0), nearWorth(e), slot ? n1 : n0, TILE_LEAN, v) * exp2(float(hash32(turn ^ (i * 0x9e3779b1u)) >> 8) * 0x1p-23 - 1.0);
            if (!isfinite(key)) key = 0.0;
        }
        gsSpotKey[lane] = key;
    }
    GroupMemoryBarrierWithGroupSync();
    if (key > 0.0)
    {
        uint place = 0u;
        float sum = 0.0;
        [loop] for (uint j = 0u; j < NEAR_SPOTS; j++) { float its = gsSpotKey[first + j]; sum += its; place += its > key || (its == key && j < i) ? 1u : 0u; }
        
        if (place < TILE_EACH && spotShare(hint, sum * TILE_SURE) > 0.0)
        {
            uint to = slot * TILE_EACH + place;
            gsSpotRow[to] = e; gsSpotAt[to] = at_; gsSpotIs[to] = is_; gsSpotLean[to] = lean; gsSpotPlace[to] = i;
            InterlockedOr(gsSpotTile[slot * 4u + 1u + place / 4u], (i + 1u) << ((place & 3u) * 8u));
        }
    }
    GroupMemoryBarrierWithGroupSync();
}






void tileShown(uint lane, uint2 tile, bool2 there, float3 from0, float3 from1, float4 mirror0, float4 mirror1, uint turn)
{
    uint which = SHOWN_NONE, place = SHOWN_OWN, at = 0u;
    uint4 at_ = 0u, is_ = 0u;
    uint3 lean = 0u;
    float weight = 0.0, key = 0.0;
    uint4 last0 = seen_.Load4(nearbyAt(tile) + 32u), last1 = seen_.Load4(nearbyAt(tile) + 48u);
    if (SIGNS)
    {
        float worth_ = -1.0, best = 0.0;
        if (gsSpotHint[0] == NO_HINT && lane < TILE_SHOWN)
        {
            
            
            uint had = lane < 4u ? last0[lane & 3u] : last1[lane & 3u], its = seen_.Load(spotAt(shownWhich(had)) + 44u);
            if (shownChance(had) > 0.0 && (its >> 31)) which = shownWhich(had) | ((its >> 24) & 7u) << 12;
        }
        else if (lane < 2u * NEAR_SHOWN)
        {
            uint slot = lane / NEAR_SHOWN, hint = gsSpotHint[slot], j = lane % NEAR_SHOWN;
            uint e = hint == NO_HINT || (slot && hint == gsSpotHint[0]) ? 0u : seen_.Load(nearRow(hint, NEAR_SPOTS + j));
            if (nearHas(e)) { which = e & 0x7fffu; place = lane; worth_ = nearWorth(e); best = TILE_BEST * asfloat(seen_.Load(nearBest(hint, j))) * sqrt(worth_); }
        }
        else if (any(seen_.Load2(OFF_SPOTS + 8u) != 0u))
        {
            uint dice = hash32(turn ^ lane * 0x85ebca77u);
            int2 q = int2(tile * 8u + 4u) + int2(round((float2(dice & 65535u, dice >> 16) / 32768.0 - 1.0) * SHOWN_FAR));
            uint had = any(q < 0) || any(q >= int2(gFull)) ? SHOWN_NONE : seen_.Load(ownAt(uint(q.y) * gFull.x + uint(q.x)));
            if (((gTick - (had >> 16)) & 65535u) <= SHOWN_FOR) which = had & SHOWN_NONE;
        }
        [branch] if (which != SHOWN_NONE)
        {
            at = spotAt(which & (SPOTS - 1u));
            at_ = seen_.Load4(at + 16u); is_ = seen_.Load4(at + 32u); lean = seen_.Load3(at + 48u);
            
            [unroll] for (uint r = 0u; r < 2u; r++)
            {
                if (!there[r]) continue;
                float3 from = r ? from1 : from0;
                float4 mirror = r ? mirror1 : mirror0;
                Spot s = spotFrom(which, at_, is_, lean, from);
                float3 v; float gives;
                weight += lobeWeight(s, worth_ < 0.0 ? s.worth : worth_, wideLobe(from, mirror.xyz, mirror.w), v, gives);
                if (!s.there) best = 0.0;
            }
            weight += best;
            if (!isfinite(weight)) weight = 0.0;
        }
    }
    gsShownWhich[lane] = weight > 0.0 ? which : SHOWN_NONE;
    if (lane < TILE_SHOWN) gsShown[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    
    if (weight > 0.0) { [loop] for (uint j = 0u; j < lane; j++) if (gsShownWhich[j] == which) { weight = 0.0; break; } }
    if (weight > 0.0)
    {
        key = weight * (any((last0 & (SPOTS - 1u)) == shownWhich(which)) || any((last1 & (SPOTS - 1u)) == shownWhich(which)) ? 1.0 : exp2(float(hash32(turn ^ (lane * 0x9e3779b1u)) >> 8) * 0x1p-23 - 1.0));
    }
    gsSpotKey[lane] = key;
    GroupMemoryBarrierWithGroupSync();
    if (key > 0.0)
    {
        uint row = 0u;
        [loop] for (uint j = 0u; j < 64u; j++) { float its = gsSpotKey[j]; row += its > key || (its == key && j < lane) ? 1u : 0u; }
        if (row < TILE_SHOWN) { gsShown[row] = shownWhich(which) | place << 26; gsShownAt[row] = at_; gsShownIs[row] = is_; gsShownLean[row] = lean; gsShownWhich[row] = asuint(weight); }
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < TILE_SHOWN)
    {
        float sum = 0.0;
        [unroll] for (uint j = 0u; j < TILE_SHOWN; j++) if (gsShown[j]) sum += asfloat(gsShownWhich[j]);
        key = gsShown[lane] ? spotShare(gsSpotHint[0], sum * PI) * asfloat(gsShownWhich[lane]) / sum : 0.0;
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < TILE_SHOWN) { gsShown[lane] = key > 0.0 ? gsShown[lane] | uint(clamp(key * 32768.0, 1.0, 16383.0)) << 12 : 0u; world.Store(nearbyAt(tile) + 32u + lane * 4u, gsShown[lane]); }
    GroupMemoryBarrierWithGroupSync();
}

void tileKept(uint lane, uint2 tile)
{
    if (lane < TILE_SHOWN)
    {
        uint at = nearbyAt(tile) + 32u + lane * 4u, v = world.Load(at);
        if (v && (v >> 26) != SHOWN_OWN) v = (v & 0x3ffffffu) | SHOWN_KEPT << 26;
        shownLoad(lane, v);
        world.Store(at, v);
    }
    GroupMemoryBarrierWithGroupSync();
}

bool shownTaken(float3 from, float pick, float2 u, inout float3 d)
{
    uint i = 0u;
    [loop] for (; i < TILE_SHOWN; i++) { pick -= shownChance(gsShown[i]); if (pick < 0.0) break; }
    if (i == TILE_SHOWN) return false;
    Spot s = shownSpot(i, from);
    float3 v = ballOf(s, s.to);
    if (!(dot(v, v) > SPOT_OUT)) return false;
    float3 way = unpackNormal(packNormal(spotWay(s, v, u)));
    if (!(spotChance(s, v, way) > 0.0)) return false;
    d = way;
    return true;
}

float shownIn(uint hint, float3 from, Lobe b)
{
    float sum = 0.0;
    [loop] for (uint i = 0u; i < TILE_SHOWN; i++)
    {
        if (!gsShown[i]) continue;
        Spot s = shownSpot(i, from);
        float3 v; float gives;
        sum += lobeWeight(s, s.worth, b, v, gives);
    }
    return spotShare(hint, sum * PI);
}


float shownMet(float3 from, float3 d, out uint which)
{
    float chance = 0.0, most = 0.0;
    which = TILE_SHOWN;
    [loop] for (uint i = 0u; i < TILE_SHOWN; i++)
    {
        float c = shownChance(gsShown[i]);
        if (!(c > 0.0)) continue;
        Spot s = shownSpot(i, from);
        float3 v = ballOf(s, s.to);
        if (!(dot(v, v) > SPOT_OUT)) continue;
        c *= spotChance(s, v, d);
        if (!isfinite(c)) continue;
        chance += c;
        if (c > most) { most = c; which = i; }
    }
    return chance;
}

uint shownPlace(uint spot)
{
    uint place = TILE_SHOWN;
    [unroll] for (uint i = 0u; i < TILE_SHOWN; i++) if (shownChance(gsShown[i]) > 0.0 && shownWhich(gsShown[i]) == shownWhich(spot)) place = i;
    return place;
}

float shownSpare(uint i, float3 from, Lobe b, float own)
{
    Spot s = shownSpot(i, from);
    float3 v; float gives, w = lobeWeight(s, s.worth, b, v, gives);
    gives += (1.0 - own) * w / max(shownChance(gsShown[i]), 1e-5);
    return isfinite(gives) ? SPOT_BOUND * gives * gLevel / max(gCam.exposure, 1e-20) : 0.0;
}



float lobeFound(float3 p, float3 n, float3 from, Lobe b)
{
    uint which = spotOf(p, n, false);
    if (which == NO_SPOT) return 0.0;
    Spot s = spotFrom(which, from);
    if (!s.there) return 0.0;
    float3 v; float gives;
    lobeWeight(s, s.worth, b, v, gives);
    if (dot(v, v) <= SPOT_OUT) gives = sqrt(s.worth); 
    return isfinite(gives) ? SPOT_BOUND * gives * gLevel / max(gCam.exposure, 1e-20) : 0.0;
}
#endif


void spotTold(uint hint, uint j, float3 came, uint turn)
{
    uint at = nearTold(hint, j), old;
    float its = asfloat(seen_.Load(spotAt(seen_.Load(nearRow(hint, j)) & (SPOTS - 1u)) + 28u));
    world.InterlockedAdd(at, uint(min(sq(spotBright(came)) / max(its, 1e-6), 16.0) * 1024.0 + float(turn & 0xffffu) / 65536.0), old);
    world.InterlockedAdd(at + 4u, 1u, old);
}


uint spotMet(bool shown, float3 p, float3 n, float3 came)
{
    if (!(spotBright(came) > (shown ? 0.25 * SPOT_SHOWN : SPOT_LEAST))) return NO_SPOT;
    uint which = shown ? spotOf(p, n, true) : NO_SPOT;
    return which == NO_SPOT ? spotOf(p, n, false) : which;
}

void spotMissed(uint hint, bool mirror, uint which)
{
    if (which != NO_SPOT) world.Store(nearAt(hint) + (mirror ? 28u : 16u), which | 0x80000000u);
}


[RootSignature(RS)]
[numthreads(64, 1, 1)]
void signs(uint spot : SV_DispatchThreadID)
{
    header();
    if (spot >= SPOTS) return;
    uint at = spotAt(spot), k;
    uint4 head = world.Load4(at);
    bool anew = head.z != 0u;
    bool told = head.w > 7u; 
    head.w &= 7u;
    if (anew) head = uint4(head.z, gTick, 0u, (head.w + 1u) & 7u);
    else if (head.x == 0u) return;
    float3 mean = 0.0, squares = 0.0, mixed = 0.0, face = 0.0, light = 0.0;
    float found = 0.0, bright = 0.0, strays = 0.0;
    uint2 hues = select(anew, 0u, uint2(world.Load(at + 92u), world.Load(at + 108u)));
    float3 slow = spotHue(hues.x), fast = spotHue(hues.y);
    [loop] for (k = 0u; k < 16u; k++)
    {
        uint2 v = world.Load2(at + 128u + k * 8u);
        if (!(v.x >> 31)) continue;
        float3 p = (float3(v.x & 1023u, (v.x >> 10) & 1023u, (v.x >> 20) & 1023u) + 0.5) / 1024.0 * (1.0 + 2.0 * SPOT_OFF) - SPOT_OFF - 0.5;
        found += 1.0; mean += p; squares += p * p; mixed += p.xxy * p.yzz; face += endFace(v.y & 65535u);
        float3 its = spotLight(v.y >> 16);
        light += its; bright += its.z * its.z; strays += max(abs(its.x - slow.x), abs(its.y - slow.y));
    }
    if (found > 0.0) [unroll] for (k = 0u; k < 8u; k++) world.Store4(at + 128u + k * 16u, 0u);
    
    uint4 pool = seen_.Load4(OFF_POOL + spot * 16u);
    float2 known_ = asfloat(pool.xy);
    if (anew) { uint was = world.Load(at + 60u); known_ = was >> 15 ? asfloat(seen_.Load2(OFF_POOL + (was & (SPOTS - 1u)) * 16u)) : 0.0; pool.zw = 0u; }
    known_.y = min(known_.y, POOL_MOST) * 0.85;
    float2 more = float2(pool.zw) / 4096.0;
    known_ = float2((known_.x * known_.y + more.x) / max(known_.y + more.y, 1e-6), known_.y + more.y);
    if (!all(isfinite(known_))) known_ = 0.0;
    world.Store4(OFF_POOL + spot * 16u, uint4(asuint(known_), 0u, 0u));
    if (anew ? found == 0.0 : gTick - head.y > SPOT_OLD)
    {
        
        world.Store4(at, uint4(0u, 0u, 0u, head.w)); world.Store(at + 44u, 0u);
        return;
    }
    if (found > 0.0)
    {
        uint4 where = world.Load4(at + 112u);
        float had = 0.0;
        mean /= found; squares /= found; mixed /= found; face /= found; bright /= found; light /= found; strays /= found;
        
        
        
        float known = float(hues.y >> 26), other = min(float(hues.x >> 26) / 63.0, 1.0);
        fast = lerp(fast, light, found / (min(known, 10.0) + found));
        bool turned = known >= 10.0 && max(abs(fast.x - slow.x), abs(fast.y - slow.y)) > SPOT_TURNS + 1.2 * other;
        if (turned) head.w |= 8u | f32tof16(clamp(fast.z / slow.z, 0.125, 8.0)) << 16;
        slow = turned ? fast : lerp(slow, light, found / (min(known, 60.0) + found));
        other = turned ? 0.1 : known == 0.0 ? 0.3 : lerp(other, strays, found / (min(known, 60.0) + found));
        known = turned ? 10.0 : min(known + found, 63.0);
        uint dice = hash32(spot ^ hash32(gTick));
        world.Store(at + 92u, spotHue(slow, uint(saturate(other) * 62.0 + float(dice >> 30) / 4.0), dice)); world.Store(at + 108u, spotHue(fast, uint(known), dice));
        if (turned || told) world.Store(at + 12u, head.w);
        if (!anew)
        {
            uint4 a = world.Load4(at + 64u);
            uint b = world.Load(at + 44u);
            had = min(asfloat(a.x), turned ? 4.0 : SPOT_LONG); 
            float part = found / (had + found);
            mean = lerp(asfloat(a.yzw), mean, part);
            squares = lerp(asfloat(world.Load3(at + 80u)), squares, part); mixed = lerp(asfloat(world.Load3(at + 96u)), mixed, part);
            face = lerp(endFace(b & 65535u) * (float((b >> 16) & 255u) / 255.0), face, part);
            bright = lerp(asfloat(world.Load(at + 28u)), bright, part);
        }
        had += found;
        world.Store4(at + 64u, uint4(asuint(had), asuint(mean)));
        world.Store3(at + 80u, asuint(squares)); world.Store3(at + 96u, asuint(mixed));
        
        float size = spotSize(where.w), doubt = 0.5 / had;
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
    else if (told) world.Store(at + 12u, head.w);
    uint row, alone = world.Load(at + 124u) & SHOWN_ALONE;
    world.InterlockedAdd(OFF_SPOTS + (alone ? 4u : 0u), 1u, row);
    if (row < SPOTS) world.Store(OFF_SPOTS + 16u + (alone ? SPOTS - 1u - row : row) * 4u, spot | (head.w & 7u) << 12);
}


#define NEAR_LOOKS 64u
#define NEAR_LEAN 0.4
#define NEAR_LEAST 0.002 
#ifdef TILE_SPOTS



#define SHOWN_KEEP 0.95
#define SHOWN_DROPS 0.002 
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
        uint e = seen_.Load(nearRow(hint, first + j)), at = nearTold(hint, first + j);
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
        
        float its = nearGives(mirror, s, worth_, n, b);
        if (mirror) its = max(its, asfloat(seen_.Load(nearBest(hint, j))) * SHOWN_KEEP * sqrt(worth_));
        o.gives[o.have] = ways > 8.0 && worth_ < 4.0 * NEAR_LEAST * s.worth ? 0.0 : its;
        o.own[o.have] = nearPack(e, worth_, ways);
        o.have++;
    }
    leastOf(o, room);
    
    uint glow_ = min(seen_.Load(OFF_SPOTS), SPOTS), many = mirror ? min(glow_ + seen_.Load(OFF_SPOTS + 4u), SPOTS) : glow_, looks = min(many, NEAR_LOOKS);
    uint start = hash32(hint ^ hash32(gTick)), missed = seen_.Load(nearAt(hint) + (mirror ? 28u : 16u));
    
    
    uint head = seen_.Load(OFF_HINT + hint * 16u + 8u), side = head >= HINT_NEW ? head & 7u : head >> 29, level_;
    float3 t, k_; frame(n, t, k_);
    float2 off = (float2(start & 65535u, start >> 16) / 32768.0 - 1.0) * (6.0 * cellSize(length(from), level_));
    uint beside = hintAt(from + gCam.position + t * off.x + k_ * off.y, sideWay(side), side, length(from), false);
    [loop] for (uint k = missed ? 0u : 1u; k <= room + looks; k++)
    {
        
        uint which = missed & 0x7fffu;
        float promise = 1.0, ways = 32.0;
        if (k > room)
        {
            uint row = (start % many + k) % many;
            which = seen_.Load(OFF_SPOTS + 16u + (row < glow_ ? row : SPOTS - 1u - (row - glow_)) * 4u);
            promise = comes; ways = 0.0;
        }
        Spot s;
        if (k > 0u && k <= room)
        {
            uint e = beside == NO_HINT || beside == hint ? 0u : seen_.Load(nearRow(beside, first + k - 1u));
            if (!nearHas(e)) { k = room; continue; }
            which = e & 0x7fffu; ways = min(float(e >> 26), 8.0);
            s = spotFrom(which, from);
            promise = ways > 0.0 ? min(nearWorth(e) / max(s.worth, 1e-20), 1.0) : comes;
        }
        else s = spotFrom(which, from);
        promise *= s.worth;
        float its = nearGives(mirror, s, promise, n, b);
        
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
    uint4 head = seen_.Load4(OFF_HINT + hint * 16u), place = seen_.Load4(nearAt(hint));
    if (head.x == 0u || gTick - head.y > 1u || all(place.xyz == 0u)) return;
    
    if (((hint ^ gTick) & 1u) && nearHas(seen_.Load(nearRow(hint, 0u)))) return;
    float3 n = sideWay(head.z >= HINT_NEW ? head.z & 7u : head.z >> 29), from = asfloat(place.xyz) - gCam.position;
    
    float comes, sure;
    comesOf(place.w, comes, sure);
    uint j;
    Near o;
    nearPick(hint, false, from, n, (Lobe)0, comes, o);
    [unroll] for (j = 0u; j < NEAR_SPOTS / 4u; j++) world.Store4(nearRow(hint, 4u * j), uint4(o.own[4u * j], o.own[4u * j + 1u], o.own[4u * j + 2u], o.own[4u * j + 3u]));
    world.Store2(nearAt(hint) + 12u, uint2(cameOf(o, comes, sure), 0u));
    uint2 mirror = seen_.Load2(nearAt(hint) + 20u);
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



uint spotHit(Hit h)
{
    uint which = spotOf(h.position, h.normal, false);
    if (which == NO_SPOT) return NO_SPOT;
    Spot s = spotFrom(which, h.position);
    float3 v = ballOf(s, s.to);
    return s.there && dot(v, v) <= 1.0 ? which : NO_SPOT;
}


float forward() { float g = asfloat(seen_.Load(OFF_AIR + 12u)); return g > 0.0 && g < 1.0 ? min(g, 0.9) : 0.0; }
float scattered(float c, float g)
{
    float r = rsqrt(max(1.0 + g * g - 2.0 * g * c, 1e-4));
    return 0.0795774715 * (1.0 - g * g) * r * r * r;
}
float3 scatteredWay(float3 along, float g, float2 u)
{
    float s = (1.0 - g * g) / (1.0 - g + 2.0 * g * u.x), c = g > 1e-3 ? clamp((1.0 + g * g - s * s) / (2.0 * g), -1.0, 1.0) : 2.0 * u.x - 1.0;
    float r = sqrt(max(1.0 - c * c, 0.0)), phi = 6.28318530718 * u.y;
    float3 t, k;
    frame(along, t, k);
    return t * (r * cos(phi)) + k * (r * sin(phi)) + along * c;
}
#endif
[RootSignature(RS)]
[numthreads(4, 4, 4)]
void fog(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    loadLamps();
    if (any(id >= uint3(FOG_X, FOG_Y, FOG_Z)) || gFull.x * gFull.y > PIXELS) return;
    uint side = gTick & 1u;
    
    if (all(id == 0u)) world.Store(OFF_FOG + 4u * side, gTick);
    uint3 theirs = seen_.Load3(OFF_FOG + 16u);
    if (gTick - theirs.z < 8u && !(oursInHaze(fogDepth(float(id.z) + 1.0), asfloat(theirs.xy)) > 0.0))
    {
        world.Store2(fogCell(id, side), 0u);
        return;
    }
    
    float4 past = 0.0;
    Camera old = camera(side ^ 1u);
    float2 grid = float2(FOG_X, FOG_Y);
    if (seen_.Load(OFF_FOG + 4u * (side ^ 1u)) + 1u == gTick && old.exposure > 0.0)
    {
        float2 middle = (float2(id.xy) + 0.5) / grid;
        float3 p = (gCam.x * (middle.x * 2.0 - 1.0) + gCam.y * (1.0 - 2.0 * middle.y) + gCam.z) * fogDepth(float(id.z) + 0.5) + gCam.position - old.position;
        axes(old);
        float c = dot(p, gZ);
        float2 uv = c > 0.05 ? float2(dot(p, gX), -dot(p, gY)) / c * 0.5 + 0.5 : -1.0;
        if (all(uv > 0.0) && all(uv < 1.0))
        {
            float3 at = float3(uv * grid, fogSlice(c)) - 0.5, f = frac(at);
            int3 base = int3(floor(at));
            float total = 0.0, age = 0.0;
            float3 sum = 0;
            [loop] for (uint i = 0u; i < 8u; i++)
            {
                uint3 k = uint3(i & 1u, (i >> 1) & 1u, i >> 2);
                int3 q = clamp(base + int3(k), 0, int3(FOG_X, FOG_Y, FOG_Z) - 1);
                float4 v = unpackHalf4(seen_.Load2(fogCell(uint3(q), side ^ 1u)));
                float3 part = lerp(1.0 - f, f, float3(k));
                float w = v.w > 0.0 && all(isfinite(v)) ? part.x * part.y * part.z : 0.0;
                sum += v.rgb * w; age += v.w * w; total += w;
            }
            if (total > 1e-3) past = float4(sum / total * (gCam.exposure / old.exposure), age / total);
        }
    }
    axes(gCam);
    gSeed = hash32(id.x + (id.y << 8) + (id.z << 16) + 0x6f670000u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    float2 u = rnd2(), way = rnd2();
    uint2 pixel = 0u;
    float near = fogDepth(float(id.z)), z = fogDepth(float(id.z) + rnd()), ground = 0.0;
    bool seen = false;
    
    [loop] for (uint j = 0u; j < 5u && !seen; j++)
    {
        pixel = min(uint2((float2(id.xy) + frac(u + float(j) * float2(0.7548777, 0.5698403))) / grid * float2(gFull)), gFull - 1u);
        ground = depthAt(int2(pixel));
        seen = ground <= 0.0 || near < 1.25 * ground;
    }
    float4 now = past;
    if (!seen)
    {
        
        
        
        now.w *= 0.8;
        if (now.w < 1.0)
        {
            float4 around = 0.0;
            [loop] for (uint m = 0u; m < 9u && old.exposure > 0.0; m++)
            {
                int2 q = int2(id.xy) + int2(m % 3u, m / 3u) - 1;
                if (m == 4u || any(q < 0) || any(q >= int2(FOG_X, FOG_Y))) continue;
                float4 v = unpackHalf4(seen_.Load2(fogCell(uint3(q, id.z), side ^ 1u)));
                if (v.w >= 1.0 && all(isfinite(v))) around += float4(v.rgb, 1.0);
            }
            now = around.w > 0.0 ? float4(around.rgb / around.w * (gCam.exposure / old.exposure), 0.5) : 0.0;
        }
    }
    
    else if (past.w < 2.0 || ((id.x ^ id.y ^ id.z ^ gTick) & 1u))
    {
        if (ground > 0.0) z = min(z, 0.97 * ground);
        float up = 1.0 - 2.0 * way.x, r = sqrt(max(1.0 - up * up, 0.0)), phi = 6.28318530718 * way.y, first;
        float3 face;
        gDark = true;
        float3 to = float3(r * cos(phi), r * sin(phi), up);
#ifdef HAZE
        [branch] if (FINE)
        {
            
            to = scatteredWay(normalize(viewRay(pixel)), forward(), way);
            gSpotless = SIGNS != 0u;
        }
        gTells = pureAsked(); gToldMost = 0.0; gToldFrom = 0u; gToldAt = 0.0; gToldHad = 0.0;
#endif
        float3 came = follow(viewRay(pixel) * z, to, 0.0, 0.5, first, face) * gCam.exposure;
        
        float3 all_ = came;
        came = all(came >= 0.0) && all(isfinite(came)) ? came * min(1.0, 8.0 * gLevel / max(most(came), 1e-20)) : 0.0;
        float age = min(past.w + 1.0, 12.0);
        now = float4(lerp(past.rgb, came, 1.0 / age), age);
#ifdef HAZE
        [branch] if (gTells)
        {
            float pure = age >= 4.0 ? pureOf(now.rgb) / (8.0 * gLevel) : 0.0;
            if (pure > 0.5) { uint n; world.InterlockedAdd(OFF_PURE + 116u, 1u, n); }
            if (purest(112u, pure))
            {
                world.Store2(OFF_PURE + 120u, uint2(gTick, gToldFrom));
                world.Store4(OFF_PURE + 128u, asuint(now));
                world.Store4(OFF_PURE + 144u, asuint(float4(all_, gLevel)));
                world.Store4(OFF_PURE + 160u, asuint(float4(viewRay(pixel) * z + gCam.position, gCam.exposure)));
                world.Store4(OFF_PURE + 176u, asuint(float4(gToldAt + gCam.position, pure)));
                world.Store3(OFF_PURE + 192u, asuint(gToldHad));
            }
        }
#endif
    }
    world.Store2(fogCell(id, side), packHalf4(now.rgb, now.w));
}











#define HINT_LEAST 48.0 
#define NO_HINT 0xffffffffu
#define HINT_KEEP 0.97
#define CUT_KEEP 0.99
#define CUT_SOON 0.9
#define CUT_STRAY 2.5
#define CUT_LEAST 256.0



#define HINT_NEW 0xfffffff0u
float hintKnows(uint v) { return v >= HINT_NEW ? 0.0 : f16tof32(v & 65535u); }
float hintUsual(uint v) { return f16tof32(((v >> 16) & 0x1fffu) << 3); }

#define INNER 0.02 
uint innerBy(uint hint)
{
    if (hint >= HINTS || !sunHigh()) return 0u;
    uint v = seen_.Load(OFF_HINT + hint * 16u + 8u);
    if (!(hintKnows(v) >= HINT_LEAST)) return 0u;
    return PI * hintUsual(v) * gLevel / max(gCam.exposure, 1e-20) < INNER * lum(asfloat(seen_.Load3(64))) ? 1u : 2u;
}
uint packKnows(float many, float usual, uint side) { return f32tof16(min(many, 60000.0)) | (f32tof16(clamp(usual, 1e-4, 60000.0)) >> 3) << 16 | side << 29; }


uint cutLog(float v, float least, float steps, float top) { return uint(clamp((log2(max(v, 1e-30)) - least) * steps + 0.5, 0.0, top)); }
uint packCut(float soon, float ways, float waysSoon) { return cutLog(soon, -20.0, 128.0, 4095.0) | cutLog(ways, 0.0, 42.0, 1023.0) << 12 | cutLog(waysSoon, 0.0, 42.0, 1023.0) << 22; }
float cutWays(uint v) { return ((v >> 12) & 1023u) ? exp2(float((v >> 12) & 1023u) / 42.0) : 0.0; }
float2 cutSoon(uint v) { return float2((v & 4095u) ? exp2(float(v & 4095u) / 128.0 - 20.0) : 0.0, v >> 22 ? exp2(float(v >> 22) / 42.0) : 0.0); }
float3 sideWay(uint side) { float s = side & 1u ? -1.0 : 1.0; return side < 2u ? float3(s, 0, 0) : side < 4u ? float3(0, s, 0) : float3(0, 0, s); }




#define HINT_LEAN 0.3 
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
    [unroll] for (uint i = 0; i < 4u; i++) if (seen_.Load(OFF_HINT + (k.y + i) * 16u) == k.x) return k.y + i;
    return NO_HINT;
}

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
    [unroll] for (i = 0; i < 4u; i++) { uint2 v = seen_.Load2(OFF_HINT + (first + i) * 16u); keys[i] = v.x; used[i] = v.y; }
    [unroll] for (i = 0; i < 4u; i++) if (keys[i] == key) return first + i;
    if (!make) return NO_HINT;
    uint best = 4u, age = 8u;
    [unroll] for (i = 0; i < 4u; i++) { uint its = keys[i] == 0u ? 0xffffffffu : gTick - used[i]; if (its > age) { age = its; best = i; } }
    if (best == 4u) return NO_HINT;
    uint old, at_ = OFF_HINT + (first + best) * 16u;
    world.InterlockedCompareExchange(at_, keys[best], key, old);
    if (old == key) return first + best;
    if (old != keys[best]) return NO_HINT;
    
    
    uint from = hintFind(hintKey(at, n, side, size * 2.0, level + 1u)), to = first + best;
    if (from == NO_HINT && level > 0u) from = hintFind(hintKey(at, n, side, size * 0.5, level - 1u));
    uint2 knew = from == NO_HINT ? uint2(HINT_NEW | side, 0u) : seen_.Load2(OFF_HINT + from * 16u + 8u);
    if (hintKnows(knew.x) >= HINT_LEAST)
    {
        [loop] for (uint j = 0; j < HINT_BYTES; j += 16u) world.Store4(OFF_HINT_WAY + to * HINT_BYTES + j, seen_.Load4(OFF_HINT_WAY + from * HINT_BYTES + j));
        uint4 cut = seen_.Load4(OFF_HINT_CUT + from * CUT_BYTES + 32u);
        float2 soon = cutSoon(cut.w);
        world.Store4(OFF_HINT_CUT + to * CUT_BYTES + 48u, seen_.Load4(OFF_HINT_CUT + from * CUT_BYTES + 48u));
        world.Store3(OFF_HINT_CUT + to * CUT_BYTES + 68u, seen_.Load3(OFF_HINT_CUT + from * CUT_BYTES + 68u));
        world.Store4(OFF_HINT_CUT + to * CUT_BYTES + 32u, uint4(cut.xyz, packCut(soon.x, min(cutWays(cut.w), HINT_HEIR), min(soon.y, 0.25 * HINT_HEIR))));
    }
    else { knew = uint2(HINT_NEW | side, 0u); world.Store(OFF_HINT_CUT + to * CUT_BYTES + 72u, 0u); }
    if (SIGNS)
    {
        
        uint near_ = nearAt(to), i_;
        bool goes_on = hintKnows(knew.x) >= HINT_LEAST;
        [unroll] for (i_ = 1u; i_ < 2u + (NEAR_ALL + NEAR_SHOWN) / 4u; i_++) world.Store4(near_ + i_ * 16u, goes_on ? seen_.Load4(nearAt(from) + i_ * 16u) : 0u);
        [unroll] for (i_ = 2u + (NEAR_ALL + NEAR_SHOWN) / 4u; i_ < NEAR_BYTES / 16u; i_++) world.Store4(near_ + i_ * 16u, 0u);
        world.Store(near_ + 16u, 0u); world.Store(near_ + 28u, 0u);
        world.Store4(near_, uint4(asuint(at), goes_on ? seen_.Load(nearAt(from) + 12u) : 0u));
    }
    world.Store3(at_ + 4u, uint3(gTick, knew.x, knew.y & 0xff000000u));
    return to;
}

uint hintNear(float3 p, float3 n, float away, uint turn)
{
    float3 t, k; frame(n, t, k);
    uint level, side = hintSide(n, turn);
    float2 u = (float2(turn & 65535u, turn >> 16) / 65536.0 - 0.5) * (4.0 * cellSize(away, level));
    
    float size = 4.0 * cellSize(away, level);
    uint3 one = hintKey(p + gCam.position + t * u.x + k * u.y, n, side, size, level), two = hintKey(p + gCam.position, n, side, size, level), first[4], second[4];
    uint2 hint = NO_HINT, knows = 0u;
    uint i;
    [unroll] for (i = 0u; i < 4u; i++) { first[i] = seen_.Load3(OFF_HINT + (one.y + i) * 16u); second[i] = seen_.Load3(OFF_HINT + (two.y + i) * 16u); }
    [unroll] for (i = 4u; i-- > 0u;)
    {
        bool2 its = bool2(first[i].x == one.x, second[i].x == two.x);
        hint = select(its, uint2(one.y, two.y) + i, hint); knows = select(its, uint2(first[i].z, second[i].z), knows);
    }
    
    return hintKnows(knows.x) >= HINT_LEAST ? hint.x : hintKnows(knows.y) >= HINT_LEAST ? hint.y : NO_HINT;
}
uint hintBin(float3 d) { uint2 q = min(uint2(octEncode(d) * 8.0), 7u); return q.y * 8u + q.x; }
float3 hintWay(uint bin, float2 u) { return octDecode((float2(bin & 7u, bin >> 3) + u) / 8.0); }

float hintFaces(float3 way, float3 n) { return saturate((dot(way, n) + 0.2) / 1.2); }

#define FINER 4u
uint finesOf(uint hint) { return seen_.Load(OFF_HINT_CUT + hint * CUT_BYTES + 72u); }

uint fineOf(uint fines, uint bin)
{
    bool4 its = (uint4(fines, fines >> 8, fines >> 16, fines >> 24) & 255u) == (bin | 128u);
    return its.x ? 0u : its.y ? 1u : its.z ? 2u : its.w ? 3u : FINER;
}

uint hintPlace(uint fines, float3 d)
{
    uint2 q = min(uint2(octEncode(d) * 32.0), 31u), c = q >> 2, p = q & 3u;
    uint bin = c.y * 8u + c.x, fine = fineOf(fines, bin);
    return fine < FINER ? 64u + fine * 16u + p.y * 4u + p.x : bin;
}

float2 finePart(uint part, float2 u) { return (float2(part & 3u, part >> 2) + u) * 0.25; }

float hintFrom(uint hint, float3 d) { return asfloat(seen_.Load(OFF_HINT_WAY + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u)) * gLevel / max(gCam.exposure, 1e-20); }
float hintTotal(uint packed) { return asfloat((packed & 0x3ffffu) << 13); }

float hintChance(uint packed, float3 d, float3 n)
{
    
    uint hint = packed >> 18, at = OFF_HINT_WAY + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u;
    float its = asfloat(world.Load(at)) * hintFaces(hintWay(hintBin(d), 0.5), n), s = abs(d.x) + abs(d.y) + abs(d.z);
    return 16.0 * its / (hintTotal(packed) * s * s * s);
}
float sq(float x) { return x * x; }


void teach(uint hint, float3 d, float3 came)
{
    uint at = OFF_HINT_NEW + hint * HINT_BYTES + hintPlace(finesOf(hint), d) * 8u, old;
    world.InterlockedAdd(at, uint(min(sq(lum(came) * gCam.exposure / gLevel), 65000.0) * 8.0 + 0.5), old);
    world.InterlockedAdd(at + 4u, 1u, old);
}

float openThere(uint hint) { return float(seen_.Load(OFF_HINT + hint * 16u + 12u) >> 24) / 255.0; }




struct Cut
{
    float3 lean; 
    float least; 
};
Cut cutOf(uint hint) { Cut c; c.lean = asfloat(seen_.Load3(OFF_HINT_CUT + hint * CUT_BYTES + 48u)); c.least = asfloat(seen_.Load(OFF_HINT_CUT + hint * CUT_BYTES + 68u)); return c; }

float cutFaces(Cut c, float3 n)
{
    float one_ = length(c.lean), x = dot(c.lean, n), k = 0.3 * saturate(1.0 - one_);
    return one_ > 0.0 ? max(0.5 * (x + sqrt(x * x + k * k)), 0.01) : 1.0;
}

float cutFalls(Cut c, float3 n)
{
    float more = cutFaces(c, n) - c.least;
    return 0.5 * (more + sqrt(more * more + 0.003));
}



void teachCut(uint hint, float3 cut, float left, float3 lean, float stays, float3 n, uint ways, uint dice)
{
    uint at = OFF_HINT_CUT + hint * CUT_BYTES, old;
    Cut c = cutOf(hint);
    float falls = cutFalls(c, n), as_ = gCam.exposure / gLevel, high = max(cut.x, max(cut.y, cut.z)) * as_;
    world.InterlockedAdd(at + 12u, ways, old);
    world.InterlockedAdd(at + 28u, uint(falls * float(ways) * 1024.0 + 0.5), old);
    if (left > 0.0) world.InterlockedAdd(at + 80u, uint(min(left * as_, 2000.0) * 64.0 + float(dice >> 8) * 0x1p-24), old);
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
    
    uint least = uint(stays * cutFaces(c, n) * as_ + 0.5);
    if (least) world.InterlockedAdd(at + 64u, least, old);
}

bool cutKnown(uint hint, out float3 back, out float face, out float left)
{
    uint4 v = seen_.Load4(OFF_HINT_CUT + hint * CUT_BYTES + 32u);
    uint falls = seen_.Load(OFF_HINT_CUT + hint * CUT_BYTES + 60u), stays = seen_.Load(OFF_HINT_CUT + hint * CUT_BYTES + 76u);
    bool known = cutWays(v.w) > CUT_LEAST && all(isfinite(asfloat(v.xyz)));
    face = max(asfloat(falls), 1e-3);
    left = asfloat(stays) * (gLevel / max(gCam.exposure, 1e-20));
    if (!isfinite(left)) left = 0.0;
    back = known ? asfloat(v.xyz) * (gLevel / max(gCam.exposure, 1e-20)) : 0.0;
    return known;
}

groupshared float2 gsTold[64], gsFine[64]; 
groupshared uint gsCame[64], gsFineCame[64], gsFines;
float2 hintTold(uint at, uint2 found, bool new_)
{
    uint kept = new_ ? 0u : world.Load(at + 4u);
    float had = min(f16tof32(kept >> 16), 512.0) * HINT_KEEP, many = had + float(found.y), mean = many > 0.0 ? (f16tof32(kept) * had + float(found.x) / 8.0) / many : 0.0;
    return isfinite(mean) ? float2(mean, many) : 0.0;
}
uint packTold(float2 told) { return f32tof16(min(told.x, 60000.0)) | f32tof16(min(told.y, 60000.0)) << 16; }
float hintWorth(float2 told, float else_, float least) { return sqrt(max((told.x * told.y + else_) / (told.y + 1.0), least)) + 1e-9; }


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
    gTick = seen_.Load(0);
    uint hint = group.y * 256u + group.x, at = OFF_HINT_WAY + hint * HINT_BYTES + lane * 8u, new_ = OFF_HINT_NEW + hint * HINT_BYTES + lane * 8u, i;
    uint4 head = seen_.Load4(OFF_HINT + hint * 16u);
    bool now = head.x != 0u && gTick - head.y <= 1u, first = head.z >= HINT_NEW;
    uint fines = first ? 0u : finesOf(hint), slot = lane >> 4, mine = (fines >> (slot * 8u)) & 255u;
    gsTold[lane] = gsFine[lane] = 0.0; gsCame[lane] = gsFineCame[lane] = 0u;
    if (now)
    {
        uint2 found = world.Load2(new_), finer = world.Load2(new_ + 512u);
        gsTold[lane] = hintTold(at, found, first); gsCame[lane] = found.y;
        if (mine) { gsFine[lane] = hintTold(at + 512u, finer, first); gsFineCame[lane] = finer.y; }
        world.Store2(new_, 0u); world.Store2(new_ + 512u, 0u);
    }
    GroupMemoryBarrierWithGroupSync();
    if (!now) return;
    
    uint fine = fineOf(fines, lane);
    if (fine < FINER)
    {
        float2 told = 0.0;
        uint came_ = 0u;
        [unroll] for (i = 0u; i < 16u; i++) { told += gsFine[fine * 16u + i]; came_ += gsFineCame[fine * 16u + i]; }
        gsTold[lane] = float2(told.x / 16.0, told.y); gsCame[lane] = came_;
    }
    GroupMemoryBarrierWithGroupSync();
    float2 all_ = 0.0;
    [loop] for (i = 0u; i < 64u; i++) all_ += float2(gsTold[i].x * min(gsTold[i].y, 1.0), min(gsTold[i].y, 1.0));
    float usual = all_.x / max(all_.y, 1e-3);
    if (lane == 0u)
    {
        
        float3 up = sideWay(first ? head.z & 7u : head.z >> 29);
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
    
    float mean_ = hintWorth(gsTold[lane], usual, 0.0004 * usual);
    if (fine < FINER && fineOf(gsFines, lane) == fine)
    {
        mean_ = 0.0;
        [unroll] for (i = 0u; i < 16u; i++) mean_ += fineWorth(fine, i, gsTold[lane].x, usual) / 16.0;
    }
    world.Store2(at, uint2(asuint(mean_), packTold(gsTold[lane])));
    uint its = (gsFines >> (slot * 8u)) & 255u;
    if (its)
    {
        
        float2 whole_ = gsTold[its & 63u];
        if (its == mine) world.Store2(at + 512u, uint2(asuint(fineWorth(slot, lane & 15u, whole_.x, usual)), packTold(gsFine[lane])));
        else world.Store2(at + 512u, uint2(asuint(hintWorth(whole_, usual, 0.0004 * usual)), packTold(float2(whole_.x, clamp(whole_.y / 16.0, 0.25, 4.0)))));
    }
    if (lane == 0u && (first || gsFines != fines)) world.Store(OFF_HINT_CUT + hint * CUT_BYTES + 72u, gsFines);
    if (lane == 0u)
    {
        
        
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
        uint2 stayed = world.Load2(cutAt + 76u);
        float left = head.z >= HINT_NEW || !isfinite(asfloat(stayed.x)) ? 0.0 : asfloat(stayed.x);
        if (!all(isfinite(asfloat(kept.xyz))) || !all(isfinite(which)) || !isfinite(least)) { kept = 0u; which = 0.0; least = 0.0; }
        float3 back = asfloat(kept.xyz), told = float3(cut.xyz) / 64.0;
        which.xyz *= lum(back); least *= lum(back);
        float ways = float(cut.w), of_ = cutWays(kept.w);
        float2 soon = cutSoon(kept.w);
        
        
        float changed = asfloat(seen_.Load(992));
        float anew = changed >= 0.0 ? saturate(2.0 * changed) : 0.0;
        of_ = min(of_, 1e6) * lerp(CUT_KEEP, 0.02, anew); soon.y = min(soon.y, 1e6) * lerp(CUT_SOON, 0.02, anew);
        back = of_ + ways > 0.0 ? (back * of_ + told) / (of_ + ways) : 0.0;
        which = of_ + ways > 0.0 ? (which * of_ + float4(float3(int3(by_.xyz)) / 64.0, float(by_.w) / 1024.0)) / (of_ + ways) : 0.0;
        left = of_ + ways > 0.0 ? (left * of_ + float(stayed.y) / 64.0) / (of_ + ways) : 0.0;
        least = of_ + ways > 0.0 ? (least * of_ + float(world.Load(cutAt + 64u)) / 64.0) / (of_ + ways) : 0.0;
        least = min(least / max(lum(back), 1e-20), 0.95);
        which.xyz /= max(max(lum(back), length(which.xyz)), 1e-20);
        soon.x = soon.y + ways > 0.0 ? (soon.x * soon.y + lum(told)) / (soon.y + ways) : 0.0;
        of_ += ways; soon.y += ways;
        
        
        
        float l = lum(back), held = clamp(l, soon.x / CUT_STRAY, soon.x * CUT_STRAY);
        if (held != l) { back *= l > 0.0 ? held / l : 0.0; of_ = min(of_, 2.0 * soon.y); }
        uint sky = seen_.Load(OFF_HINT + hint * 16u + 12u), was = sky >> 24;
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
        world.Store2(cutAt + 76u, uint2(asuint(left), 0u));
    }
}

#define TILE_SPOTS















#define SPOT_LEAST 0.5     
#define SPOT_WIDE 2.5      
#define SPOT_THIN 0.012    
#define SPOT_FINE 0.0006   
#define SPOT_BOX 8.0       
#define SPOT_OFF 0.13      
#define SPOT_LONG 192.0    
#define SPOT_OLD 240u      
#define SPOT_OUT 1.2       
#define SPOT_SHARE 0.5     
#define SPOT_FAINT 0.1     
#define SPOT_BOUND 4.0     
#define SPOT_SHOWN 8.0     
#define SPOT_MOST 65000.0  
#define SPOT_TURNS 0.2     
#define POOL_MOST 2000.0  
#define NO_SPOT 0xffffffffu
#define SHOWN_ALONE 256u   


int3 spotBox(float3 at, float3 n, float size) { return int3(floor((at + n * (SPOT_OFF * size)) / size)); } 
float spotSize(uint level) { return CELL_M * SPOT_BOX * float(1u << min(level & 255u, 15u)) * (level & SHOWN_ALONE ? 0.5 : 1.0); }




float spotSize(float3 at, float3 n, bool alone, out uint level)
{
    uint kind = alone ? SHOWN_ALONE : 0u;
    level = kind;
    [unroll] for (uint k = 1u; k < 4u; k++)
    {
        float size = spotSize(k | kind);
        if (distance((float3(spotBox(at, n, size)) + 0.5) * size, gCam.position) > (k == 1u ? 20.0 : k == 2u ? 160.0 : 640.0)) level = k | kind;
    }
    return spotSize(level);
}
uint2 spotKey(int3 c, uint level) 
{
    uint h = hash32(uint(c.x) ^ hash32(uint(c.y) ^ hash32(uint(c.z) ^ hash32(level + 0x7d0e5a31u))));
    return uint2(hash32(h ^ (uint(c.x) * 0x9e3779b1u + uint(c.y) * 0x85ebca77u + uint(c.z) * 0xc2b2ae3du + level)) | 1u, h & (SPOTS - 4u));
}

float spotBright(float3 light) { float v = felt(light) * gCam.exposure / gLevel; return isfinite(v) ? min(v, SPOT_MOST) : 0.0; }

uint spotLight(float bright, float3 light, uint dice)
{
    float2 share = saturate(light.rg / max(light.r + light.g + light.b, 1e-20)) * 15.0;
    float3 by = float3(dice & 1023u, (dice >> 10) & 1023u, (dice >> 20) & 1023u) / 1024.0;
    return uint(clamp((log2(bright) + 1.0) * 15.0 + by.x, 0.0, 255.0)) | uint(share.x + by.y) << 8 | uint(share.y + by.z) << 12;
}
float3 spotLight(uint v) { return float3(float2((v >> 8) & 15u, (v >> 12) & 15u) / 15.0, exp2(float(v & 255u) / 15.0 - 1.0)); }

uint spotHue(float3 v, uint more, uint dice)
{
    float3 by = float3(dice & 1023u, (dice >> 10) & 1023u, (dice >> 20) & 1023u) / 1024.0;
    return uint(saturate(v.x) * 254.0 + by.x) | uint(saturate(v.y) * 254.0 + by.y) << 8 | uint(clamp((log2(max(v.z, 1e-6)) + 1.0) * 60.0 + by.z, 0.0, 1023.0)) << 16 | more << 26;
}
float3 spotHue(uint v) { return float3(float2(v & 255u, (v >> 8) & 255u) / 254.0, exp2(float((v >> 16) & 1023u) / 60.0 - 1.0)); }


void spotSeen(float3 p, float3 n, float3 light, bool alone, uint turn)
{
    float bright = spotBright(light);
    if (!SIGNS || !(bright > SPOT_LEAST)) return;
    uint level, spot = NO_SPOT, seen = 0u, best = 4u, age = 8u, i;
    float3 at = p + gCam.position;
    float size = spotSize(at, n, alone, level);
    int3 c = spotBox(at, n, size);
    bool fresh = false;
    uint2 key = spotKey(c, level);
    [loop] for (i = 0u; i < 4u; i++)
    {
        uint3 v = seen_.Load3(spotAt(key.y + i));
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
        if (old == 0u) { world.Store4(spotAt(spot) + 112u, uint4(asuint(c), level)); fresh = true; }
    }
    else fresh = gTick - seen > 4u;
    [branch] if (fresh)
    {
        
        uint was = 0u;
        [loop] for (i = 0u; i < 8u; i++)
        {
            uint other = i < 4u ? level + 1u : level - 1u; 
            uint2 its = spotKey(spotBox(at, n, spotSize(other)), other);
            uint4 v = seen_.Load4(spotAt(its.y + (i & 3u)));
            if (v.x == its.x && gTick - v.y <= 4u) { was = (its.y + (i & 3u)) | (v.w & 7u) << 12 | 0x8000u; break; }
        }
        world.Store(spotAt(spot) + 60u, was);
    }
    
    if (seen == gTick && (turn & 7u)) return;
    if (seen != gTick) world.Store(spotAt(spot) + 4u, gTick);
    uint3 q = min(uint3(saturate(((at - float3(c) * size) / size + SPOT_OFF) / (1.0 + 2.0 * SPOT_OFF)) * 1024.0), 1023u);
    world.Store2(spotAt(spot) + 128u + ((turn >> 3) & 15u) * 8u, uint2(0x80000000u | q.x | q.y << 10 | q.z << 20, packEnd(n) | spotLight(bright, light, hash32(turn)) << 16));
}


uint spotOf(float3 p, float3 n, bool alone)
{
    uint level;
    float size = spotSize(p + gCam.position, n, alone, level);
    uint2 key = spotKey(spotBox(p + gCam.position, n, size), level);
    uint found = NO_SPOT;
    [unroll] for (uint i = 4u; i-- > 0u;) { uint4 v = seen_.Load4(spotAt(key.y + i)); found = select(v.x == key.x, (key.y + i) | (v.w & 7u) << 12, found); }
    return found;
}

#ifdef TILE_SPOTS




#define TILE_EACH 8u
#define TILE_LEAN 0.3   
#define TILE_BEST 0.1   
#define TILE_SURE 3.0   
groupshared uint gsSpotHint[2], gsSpotRow[2u * TILE_EACH], gsSpotPlace[2u * TILE_EACH]; 
groupshared uint4 gsSpotAt[2u * TILE_EACH], gsSpotIs[2u * TILE_EACH];
groupshared uint3 gsSpotLean[2u * TILE_EACH];
groupshared float gsSpotKey[64];
groupshared uint gsSpotTile[8]; 
uint nearbyAt(uint2 tile) { return OFF_NEARBY + (tile.y * ((gFull.x + 7u) >> 3) + tile.x) * 64u; }
#endif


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
    return spotFrom(which, seen_.Load4(at + 16u), seen_.Load4(at + 32u), seen_.Load3(at + 48u), from);
}
float3 ballOf(Spot s, float3 v)
{
    float x = v.x * s.i.x, y = (v.y - s.l.x * x) * s.i.y;
    return float3(x, y, (v.z - s.l.y * x - s.l.z * y) * s.i.z);
}
float3 outOfBall(Spot s, float3 v) { return float3(v.x / s.i.x, s.l.x * v.x + v.y / s.i.y, s.l.y * v.x + s.l.z * v.y + v.z / s.i.z); }

float ballCone(float v2) { float s2 = 1.0 / v2; return s2 / (1.0 + sqrt(max(1.0 - s2, 0.0))); }


float spotWeight(Spot s, float worth_, float3 n, float lean, out float3 v)
{
    v = ballOf(s, s.to);
    float v2 = dot(v, v), d2 = dot(s.to, s.to), wide = PI;
    if (!s.there || !(d2 > 1e-8) || !isfinite(v2)) return 0.0;
    if (v2 > SPOT_OUT) { float k2 = v2 / d2; wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (s.i.x * s.i.y * s.i.z), 6.28318530718); }
    else if (lean == 0.0) return 0.0;
    float3 l = s.to * rsqrt(d2);
    float r = min(sqrt(wide * INV_PI), 1.0) + lean;
    
    float before = saturate((dot(n, l) + r) / (1.0 + r)) * saturate((1.0 - length(s.face) - dot(s.face, l) + 0.5 * lean) * 8.0 + 0.2);
    float w = sqrt(worth_) * wide * before;
    return isfinite(w) ? w : 0.0;
}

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



uint nearPack(uint which, float worth_, float ways) { return (which & 0x7fffu) | uint(clamp((log2(max(worth_, 1e-20)) + 16.0) * 42.6 + 0.5, 1.0, 2047.0)) << 15 | uint(clamp(ways, 0.0, 63.0)) << 26; }
bool nearHas(uint e) { return ((e >> 15) & 2047u) != 0u; }
float nearWorth(uint e) { return exp2(float((e >> 15) & 2047u) / 42.6 - 16.0); }
uint nearRow(uint hint, uint j) { return nearAt(hint) + 32u + j * 4u; }
uint nearBest(uint hint, uint j) { return nearAt(hint) + 32u + (NEAR_ALL + j) * 4u; } 
uint nearTold(uint hint, uint j) { return nearAt(hint) + 32u + (NEAR_ALL + NEAR_SHOWN) * 4u + j * 8u; }

float spotShare(uint hint, float sum)
{
    float x = sum * INV_PI, usual = hint == NO_HINT ? 0.0 : hintUsual(seen_.Load(OFF_HINT + hint * 16u + 8u)), share = SPOT_SHARE * x / (x + SPOT_FAINT + 0.3 * usual);
    return share > 0.02 ? share : 0.0;
}

#ifdef TILE_SPOTS
uint tileRow(uint hint, uint j) { return j + (hint == gsSpotHint[0] ? 0u : TILE_EACH); }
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
    e = seen_.Load(nearRow(hint, j));
    if (!nearHas(e)) return false;
    s = spotFrom(e, from);
    return true;
}

uint nearPlace(bool tile, uint hint, uint j)
{
#ifdef TILE_SPOTS
    if (tile) return gsSpotPlace[tileRow(hint, j)];
#endif
    return j;
}
#ifdef TILE_SPOTS



#define TILE_SHOWN 8u
#define SHOWN_KEPT 33u 
#define SHOWN_OWN 32u
#define SHOWN_FAR 13.0  
#define SHOWN_FOR 32u   
#define SHOWN_NONE 0x7fffu
groupshared uint gsShown[TILE_SHOWN], gsShownWhich[64];
groupshared uint4 gsShownAt[TILE_SHOWN], gsShownIs[TILE_SHOWN];
groupshared uint3 gsShownLean[TILE_SHOWN];
uint ownAt(uint index) { return OFF_OWN + index * 4u; }
uint glitterAt(uint index) { return OFF_GLITTER + index * 16u; }
uint fluxAt(uint2 tile, uint wide, uint side) { return OFF_FLUX + (side * FLUX_TILES + tile.y * ((wide + 7u) >> 3) + tile.x) * 64u; }
#define GLITTER_LEAST 0.02 
#define GLITTER_BOUND 1.0 
uint shownWhich(uint v) { return v & (SPOTS - 1u); }
float shownChance(uint v) { return float((v >> 12) & 16383u) / 32768.0; }
void shownLoad(uint i, uint v)
{
    gsShown[i] = v;
    if (!((v >> 12) & 16383u)) return;
    uint at = spotAt(shownWhich(v));
    gsShownAt[i] = seen_.Load4(at + 16u); gsShownIs[i] = seen_.Load4(at + 32u); gsShownLean[i] = seen_.Load3(at + 48u);
}
Spot shownSpot(uint i, float3 from) { Spot s = spotFrom(0u, gsShownAt[i], gsShownIs[i], gsShownLean[i], from); s.there = true; return s; }

float shownShare() { float sum = 0.0; [unroll] for (uint i = 0u; i < TILE_SHOWN; i++) sum += shownChance(gsShown[i]); return sum; }

void tileSpots(uint2 tile, uint lane)
{
    if (lane < TILE_SHOWN) shownLoad(lane, seen_.Load(nearbyAt(tile) + 32u + lane * 4u));
    if (lane >= 2u * TILE_EACH) return;
    uint slot = lane / TILE_EACH, k = lane % TILE_EACH, e = 0u;
    uint4 v = seen_.Load4(nearbyAt(tile) + slot * 16u);
    uint hint = v.x - 1u, place = k < 4u ? (v.y >> (k * 8u)) & 255u : (v.z >> ((k - 4u) * 8u)) & 255u;
    if (k == 0u) gsSpotHint[slot] = hint;
    if (place && hint < HINTS) e = seen_.Load(nearRow(hint, place - 1u));
    gsSpotRow[lane] = e; gsSpotPlace[lane] = place - 1u;
    if (!nearHas(e)) return;
    uint at = spotAt(e & (SPOTS - 1u));
    gsSpotAt[lane] = world.Load4(at + 16u); gsSpotIs[lane] = world.Load4(at + 32u); gsSpotLean[lane] = world.Load3(at + 48u);
}
#endif

struct Spots { float weight[NEAR_SPOTS]; float sum, share; };
#ifdef TILE_SPOTS
#define TILE_LIGHT TILE_EACH
#else
#define TILE_LIGHT NEAR_SPOTS 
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

bool spotTaken(bool tile, uint hint, Spots o, float3 from, float pick, float2 u, inout float3 d)
{
    float left = pick * o.sum;
    uint j = 0u, last = 0u, e;
    [loop] for (; j < (tile ? TILE_LIGHT : NEAR_SPOTS); j++) if (o.weight[j] > 0.0) { last = j; left -= o.weight[j]; if (left < 0.0) break; }
    Spot s;
    if (!nearSpot(tile, hint, last, from, e, s)) return false;
    float3 v = ballOf(s, s.to);
    if (!s.there || !(dot(v, v) > SPOT_OUT)) return false;
    
    float3 way = unpackNormal(packNormal(spotWay(s, v, u)));
    if (!(spotChance(s, v, way) > 0.0)) return false;
    d = way;
    return true;
}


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


float spotMixed(SpotsMet o, uint k, float others) { return (1.0 - o.share) * others + o.share * o.chance[k]; }
float spotLeft(SpotsMet o, uint k, float others) { return o.share > 0.0 && o.chance[k] > 0.0 ? saturate((1.0 - o.share) * others / spotMixed(o, k, others)) : 1.0; }
float spotSpare(SpotsMet o) { return o.share > 0.0 ? SPOT_BOUND * o.sum * INV_PI / o.share * gLevel / max(gCam.exposure, 1e-20) : 0.0; }
#ifdef TILE_SPOTS




struct Lobe { Pixel s; float3 r; float alpha, seen; }; 
#define LOBE_LEAST 0.004 
#define SHOWN_WIDER 0.12 
bool dull_(Pixel s) { return mirrorSpread(s.rough) * (1.0 - abs(s.much)) > LOBE_LEAST; }
Lobe lobeOf(Pixel s)
{
    Lobe b;
    b.s = s; b.r = 2.0 * s.nv * s.n - s.back; b.alpha = max(mirrorSpread(s.rough), LOBE_LEAST);
    b.seen = 0.5 / (s.nv + stretch(s, b.alpha, s.back));
    return b;
}

float lobeChance(Lobe b, float3 d) { return dot(d, b.s.n) > 0.0 ? facets(b.s, b.alpha, normalize(d + b.s.back)) * b.seen : 0.0; }

float lobeWeight(Spot s, float worth_, Lobe b, out float3 v, out float gives)
{
    v = ballOf(s, s.to); gives = 0.0;
    float v2 = dot(v, v), d2 = dot(s.to, s.to);
    if (!s.there || !(d2 > 1e-8) || !(v2 > SPOT_OUT) || !isfinite(v2)) return 0.0;
    float k2 = v2 / d2, wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (s.i.x * s.i.y * s.i.z), 6.28318530718);
    
    float3 l = s.to * rsqrt(d2), off = b.r - l * dot(b.r, l);
    float away = length(off), its = dot(b.r, l) > 0.0 && away <= sqrt(wide * INV_PI) ? 1.0 : sqrt(wide * INV_PI) / max(away, 1e-6);
    float met = wide * lobeChance(b, its >= 1.0 ? b.r : normalize(l + off * its)); 
    gives = sqrt(worth_) * min(met, 1.0) * saturate((1.0 - length(s.face) - dot(s.face, l)) * 8.0 + 0.2);
    if (!isfinite(gives)) gives = 0.0;
    return gives / (1.0 + 16.0 * met * met);
}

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


void tileChosen(uint lane, float3 from0, float3 from1, float3 n0, float3 n1, uint turn)
{
    uint slot = lane >> 5, i = lane & 31u, first = slot * 32u, hint = gsSpotHint[slot], e = 0u;
    uint4 at_ = 0u, is_ = 0u;
    uint3 lean = 0u;
    float key = 0.0;
    if (slot && hint == gsSpotHint[0]) hint = NO_HINT;
    turn += slot;
    if (i < NEAR_SPOTS)
    {
        if (hint != NO_HINT) e = seen_.Load(nearRow(hint, i));
        [branch] if (nearHas(e))
        {
            uint at = spotAt(e & (SPOTS - 1u));
            at_ = seen_.Load4(at + 16u); is_ = seen_.Load4(at + 32u); lean = seen_.Load3(at + 48u);
            float3 v;
            
            key = spotWeight(spotFrom(e, at_, is_, lean, slot ? from1 : from0), nearWorth(e), slot ? n1 : n0, TILE_LEAN, v) * exp2(float(hash32(turn ^ (i * 0x9e3779b1u)) >> 8) * 0x1p-23 - 1.0);
            if (!isfinite(key)) key = 0.0;
        }
        gsSpotKey[lane] = key;
    }
    GroupMemoryBarrierWithGroupSync();
    if (key > 0.0)
    {
        uint place = 0u;
        float sum = 0.0;
        [loop] for (uint j = 0u; j < NEAR_SPOTS; j++) { float its = gsSpotKey[first + j]; sum += its; place += its > key || (its == key && j < i) ? 1u : 0u; }
        
        if (place < TILE_EACH && spotShare(hint, sum * TILE_SURE) > 0.0)
        {
            uint to = slot * TILE_EACH + place;
            gsSpotRow[to] = e; gsSpotAt[to] = at_; gsSpotIs[to] = is_; gsSpotLean[to] = lean; gsSpotPlace[to] = i;
            InterlockedOr(gsSpotTile[slot * 4u + 1u + place / 4u], (i + 1u) << ((place & 3u) * 8u));
        }
    }
    GroupMemoryBarrierWithGroupSync();
}






void tileShown(uint lane, uint2 tile, bool2 there, float3 from0, float3 from1, float4 mirror0, float4 mirror1, uint turn)
{
    uint which = SHOWN_NONE, place = SHOWN_OWN, at = 0u;
    uint4 at_ = 0u, is_ = 0u;
    uint3 lean = 0u;
    float weight = 0.0, key = 0.0;
    uint4 last0 = seen_.Load4(nearbyAt(tile) + 32u), last1 = seen_.Load4(nearbyAt(tile) + 48u);
    if (SIGNS)
    {
        float worth_ = -1.0, best = 0.0;
        if (gsSpotHint[0] == NO_HINT && lane < TILE_SHOWN)
        {
            
            
            uint had = lane < 4u ? last0[lane & 3u] : last1[lane & 3u], its = seen_.Load(spotAt(shownWhich(had)) + 44u);
            if (shownChance(had) > 0.0 && (its >> 31)) which = shownWhich(had) | ((its >> 24) & 7u) << 12;
        }
        else if (lane < 2u * NEAR_SHOWN)
        {
            uint slot = lane / NEAR_SHOWN, hint = gsSpotHint[slot], j = lane % NEAR_SHOWN;
            uint e = hint == NO_HINT || (slot && hint == gsSpotHint[0]) ? 0u : seen_.Load(nearRow(hint, NEAR_SPOTS + j));
            if (nearHas(e)) { which = e & 0x7fffu; place = lane; worth_ = nearWorth(e); best = TILE_BEST * asfloat(seen_.Load(nearBest(hint, j))) * sqrt(worth_); }
        }
        else if (any(seen_.Load2(OFF_SPOTS + 8u) != 0u))
        {
            uint dice = hash32(turn ^ lane * 0x85ebca77u);
            int2 q = int2(tile * 8u + 4u) + int2(round((float2(dice & 65535u, dice >> 16) / 32768.0 - 1.0) * SHOWN_FAR));
            uint had = any(q < 0) || any(q >= int2(gFull)) ? SHOWN_NONE : seen_.Load(ownAt(uint(q.y) * gFull.x + uint(q.x)));
            if (((gTick - (had >> 16)) & 65535u) <= SHOWN_FOR) which = had & SHOWN_NONE;
        }
        [branch] if (which != SHOWN_NONE)
        {
            at = spotAt(which & (SPOTS - 1u));
            at_ = seen_.Load4(at + 16u); is_ = seen_.Load4(at + 32u); lean = seen_.Load3(at + 48u);
            
            [unroll] for (uint r = 0u; r < 2u; r++)
            {
                if (!there[r]) continue;
                float3 from = r ? from1 : from0;
                float4 mirror = r ? mirror1 : mirror0;
                Spot s = spotFrom(which, at_, is_, lean, from);
                float3 v; float gives;
                weight += lobeWeight(s, worth_ < 0.0 ? s.worth : worth_, wideLobe(from, mirror.xyz, mirror.w), v, gives);
                if (!s.there) best = 0.0;
            }
            weight += best;
            if (!isfinite(weight)) weight = 0.0;
        }
    }
    gsShownWhich[lane] = weight > 0.0 ? which : SHOWN_NONE;
    if (lane < TILE_SHOWN) gsShown[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    
    if (weight > 0.0) { [loop] for (uint j = 0u; j < lane; j++) if (gsShownWhich[j] == which) { weight = 0.0; break; } }
    if (weight > 0.0)
    {
        key = weight * (any((last0 & (SPOTS - 1u)) == shownWhich(which)) || any((last1 & (SPOTS - 1u)) == shownWhich(which)) ? 1.0 : exp2(float(hash32(turn ^ (lane * 0x9e3779b1u)) >> 8) * 0x1p-23 - 1.0));
    }
    gsSpotKey[lane] = key;
    GroupMemoryBarrierWithGroupSync();
    if (key > 0.0)
    {
        uint row = 0u;
        [loop] for (uint j = 0u; j < 64u; j++) { float its = gsSpotKey[j]; row += its > key || (its == key && j < lane) ? 1u : 0u; }
        if (row < TILE_SHOWN) { gsShown[row] = shownWhich(which) | place << 26; gsShownAt[row] = at_; gsShownIs[row] = is_; gsShownLean[row] = lean; gsShownWhich[row] = asuint(weight); }
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < TILE_SHOWN)
    {
        float sum = 0.0;
        [unroll] for (uint j = 0u; j < TILE_SHOWN; j++) if (gsShown[j]) sum += asfloat(gsShownWhich[j]);
        key = gsShown[lane] ? spotShare(gsSpotHint[0], sum * PI) * asfloat(gsShownWhich[lane]) / sum : 0.0;
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < TILE_SHOWN) { gsShown[lane] = key > 0.0 ? gsShown[lane] | uint(clamp(key * 32768.0, 1.0, 16383.0)) << 12 : 0u; world.Store(nearbyAt(tile) + 32u + lane * 4u, gsShown[lane]); }
    GroupMemoryBarrierWithGroupSync();
}

void tileKept(uint lane, uint2 tile)
{
    if (lane < TILE_SHOWN)
    {
        uint at = nearbyAt(tile) + 32u + lane * 4u, v = world.Load(at);
        if (v && (v >> 26) != SHOWN_OWN) v = (v & 0x3ffffffu) | SHOWN_KEPT << 26;
        shownLoad(lane, v);
        world.Store(at, v);
    }
    GroupMemoryBarrierWithGroupSync();
}

bool shownTaken(float3 from, float pick, float2 u, inout float3 d)
{
    uint i = 0u;
    [loop] for (; i < TILE_SHOWN; i++) { pick -= shownChance(gsShown[i]); if (pick < 0.0) break; }
    if (i == TILE_SHOWN) return false;
    Spot s = shownSpot(i, from);
    float3 v = ballOf(s, s.to);
    if (!(dot(v, v) > SPOT_OUT)) return false;
    float3 way = unpackNormal(packNormal(spotWay(s, v, u)));
    if (!(spotChance(s, v, way) > 0.0)) return false;
    d = way;
    return true;
}

float shownIn(uint hint, float3 from, Lobe b)
{
    float sum = 0.0;
    [loop] for (uint i = 0u; i < TILE_SHOWN; i++)
    {
        if (!gsShown[i]) continue;
        Spot s = shownSpot(i, from);
        float3 v; float gives;
        sum += lobeWeight(s, s.worth, b, v, gives);
    }
    return spotShare(hint, sum * PI);
}


float shownMet(float3 from, float3 d, out uint which)
{
    float chance = 0.0, most = 0.0;
    which = TILE_SHOWN;
    [loop] for (uint i = 0u; i < TILE_SHOWN; i++)
    {
        float c = shownChance(gsShown[i]);
        if (!(c > 0.0)) continue;
        Spot s = shownSpot(i, from);
        float3 v = ballOf(s, s.to);
        if (!(dot(v, v) > SPOT_OUT)) continue;
        c *= spotChance(s, v, d);
        if (!isfinite(c)) continue;
        chance += c;
        if (c > most) { most = c; which = i; }
    }
    return chance;
}

uint shownPlace(uint spot)
{
    uint place = TILE_SHOWN;
    [unroll] for (uint i = 0u; i < TILE_SHOWN; i++) if (shownChance(gsShown[i]) > 0.0 && shownWhich(gsShown[i]) == shownWhich(spot)) place = i;
    return place;
}

float shownSpare(uint i, float3 from, Lobe b, float own)
{
    Spot s = shownSpot(i, from);
    float3 v; float gives, w = lobeWeight(s, s.worth, b, v, gives);
    gives += (1.0 - own) * w / max(shownChance(gsShown[i]), 1e-5);
    return isfinite(gives) ? SPOT_BOUND * gives * gLevel / max(gCam.exposure, 1e-20) : 0.0;
}



float lobeFound(float3 p, float3 n, float3 from, Lobe b)
{
    uint which = spotOf(p, n, false);
    if (which == NO_SPOT) return 0.0;
    Spot s = spotFrom(which, from);
    if (!s.there) return 0.0;
    float3 v; float gives;
    lobeWeight(s, s.worth, b, v, gives);
    if (dot(v, v) <= SPOT_OUT) gives = sqrt(s.worth); 
    return isfinite(gives) ? SPOT_BOUND * gives * gLevel / max(gCam.exposure, 1e-20) : 0.0;
}
#endif


void spotTold(uint hint, uint j, float3 came, uint turn)
{
    uint at = nearTold(hint, j), old;
    float its = asfloat(seen_.Load(spotAt(seen_.Load(nearRow(hint, j)) & (SPOTS - 1u)) + 28u));
    world.InterlockedAdd(at, uint(min(sq(spotBright(came)) / max(its, 1e-6), 16.0) * 1024.0 + float(turn & 0xffffu) / 65536.0), old);
    world.InterlockedAdd(at + 4u, 1u, old);
}


uint spotMet(bool shown, float3 p, float3 n, float3 came)
{
    if (!(spotBright(came) > (shown ? 0.25 * SPOT_SHOWN : SPOT_LEAST))) return NO_SPOT;
    uint which = shown ? spotOf(p, n, true) : NO_SPOT;
    return which == NO_SPOT ? spotOf(p, n, false) : which;
}

void spotMissed(uint hint, bool mirror, uint which)
{
    if (which != NO_SPOT) world.Store(nearAt(hint) + (mirror ? 28u : 16u), which | 0x80000000u);
}


[RootSignature(RS)]
[numthreads(64, 1, 1)]
void signs(uint spot : SV_DispatchThreadID)
{
    header();
    if (spot >= SPOTS) return;
    uint at = spotAt(spot), k;
    uint4 head = world.Load4(at);
    bool anew = head.z != 0u;
    bool told = head.w > 7u; 
    head.w &= 7u;
    if (anew) head = uint4(head.z, gTick, 0u, (head.w + 1u) & 7u);
    else if (head.x == 0u) return;
    float3 mean = 0.0, squares = 0.0, mixed = 0.0, face = 0.0, light = 0.0;
    float found = 0.0, bright = 0.0, strays = 0.0;
    uint2 hues = select(anew, 0u, uint2(world.Load(at + 92u), world.Load(at + 108u)));
    float3 slow = spotHue(hues.x), fast = spotHue(hues.y);
    [loop] for (k = 0u; k < 16u; k++)
    {
        uint2 v = world.Load2(at + 128u + k * 8u);
        if (!(v.x >> 31)) continue;
        float3 p = (float3(v.x & 1023u, (v.x >> 10) & 1023u, (v.x >> 20) & 1023u) + 0.5) / 1024.0 * (1.0 + 2.0 * SPOT_OFF) - SPOT_OFF - 0.5;
        found += 1.0; mean += p; squares += p * p; mixed += p.xxy * p.yzz; face += endFace(v.y & 65535u);
        float3 its = spotLight(v.y >> 16);
        light += its; bright += its.z * its.z; strays += max(abs(its.x - slow.x), abs(its.y - slow.y));
    }
    if (found > 0.0) [unroll] for (k = 0u; k < 8u; k++) world.Store4(at + 128u + k * 16u, 0u);
    
    uint4 pool = seen_.Load4(OFF_POOL + spot * 16u);
    float2 known_ = asfloat(pool.xy);
    if (anew) { uint was = world.Load(at + 60u); known_ = was >> 15 ? asfloat(seen_.Load2(OFF_POOL + (was & (SPOTS - 1u)) * 16u)) : 0.0; pool.zw = 0u; }
    known_.y = min(known_.y, POOL_MOST) * 0.85;
    float2 more = float2(pool.zw) / 4096.0;
    known_ = float2((known_.x * known_.y + more.x) / max(known_.y + more.y, 1e-6), known_.y + more.y);
    if (!all(isfinite(known_))) known_ = 0.0;
    world.Store4(OFF_POOL + spot * 16u, uint4(asuint(known_), 0u, 0u));
    if (anew ? found == 0.0 : gTick - head.y > SPOT_OLD)
    {
        
        world.Store4(at, uint4(0u, 0u, 0u, head.w)); world.Store(at + 44u, 0u);
        return;
    }
    if (found > 0.0)
    {
        uint4 where = world.Load4(at + 112u);
        float had = 0.0;
        mean /= found; squares /= found; mixed /= found; face /= found; bright /= found; light /= found; strays /= found;
        
        
        
        float known = float(hues.y >> 26), other = min(float(hues.x >> 26) / 63.0, 1.0);
        fast = lerp(fast, light, found / (min(known, 10.0) + found));
        bool turned = known >= 10.0 && max(abs(fast.x - slow.x), abs(fast.y - slow.y)) > SPOT_TURNS + 1.2 * other;
        if (turned) head.w |= 8u | f32tof16(clamp(fast.z / slow.z, 0.125, 8.0)) << 16;
        slow = turned ? fast : lerp(slow, light, found / (min(known, 60.0) + found));
        other = turned ? 0.1 : known == 0.0 ? 0.3 : lerp(other, strays, found / (min(known, 60.0) + found));
        known = turned ? 10.0 : min(known + found, 63.0);
        uint dice = hash32(spot ^ hash32(gTick));
        world.Store(at + 92u, spotHue(slow, uint(saturate(other) * 62.0 + float(dice >> 30) / 4.0), dice)); world.Store(at + 108u, spotHue(fast, uint(known), dice));
        if (turned || told) world.Store(at + 12u, head.w);
        if (!anew)
        {
            uint4 a = world.Load4(at + 64u);
            uint b = world.Load(at + 44u);
            had = min(asfloat(a.x), turned ? 4.0 : SPOT_LONG); 
            float part = found / (had + found);
            mean = lerp(asfloat(a.yzw), mean, part);
            squares = lerp(asfloat(world.Load3(at + 80u)), squares, part); mixed = lerp(asfloat(world.Load3(at + 96u)), mixed, part);
            face = lerp(endFace(b & 65535u) * (float((b >> 16) & 255u) / 255.0), face, part);
            bright = lerp(asfloat(world.Load(at + 28u)), bright, part);
        }
        had += found;
        world.Store4(at + 64u, uint4(asuint(had), asuint(mean)));
        world.Store3(at + 80u, asuint(squares)); world.Store3(at + 96u, asuint(mixed));
        
        float size = spotSize(where.w), doubt = 0.5 / had;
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
    else if (told) world.Store(at + 12u, head.w);
    uint row, alone = world.Load(at + 124u) & SHOWN_ALONE;
    world.InterlockedAdd(OFF_SPOTS + (alone ? 4u : 0u), 1u, row);
    if (row < SPOTS) world.Store(OFF_SPOTS + 16u + (alone ? SPOTS - 1u - row : row) * 4u, spot | (head.w & 7u) << 12);
}


#define NEAR_LOOKS 64u
#define NEAR_LEAN 0.4
#define NEAR_LEAST 0.002 
#ifdef TILE_SPOTS



#define SHOWN_KEEP 0.95
#define SHOWN_DROPS 0.002 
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
        uint e = seen_.Load(nearRow(hint, first + j)), at = nearTold(hint, first + j);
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
        
        float its = nearGives(mirror, s, worth_, n, b);
        if (mirror) its = max(its, asfloat(seen_.Load(nearBest(hint, j))) * SHOWN_KEEP * sqrt(worth_));
        o.gives[o.have] = ways > 8.0 && worth_ < 4.0 * NEAR_LEAST * s.worth ? 0.0 : its;
        o.own[o.have] = nearPack(e, worth_, ways);
        o.have++;
    }
    leastOf(o, room);
    
    uint glow_ = min(seen_.Load(OFF_SPOTS), SPOTS), many = mirror ? min(glow_ + seen_.Load(OFF_SPOTS + 4u), SPOTS) : glow_, looks = min(many, NEAR_LOOKS);
    uint start = hash32(hint ^ hash32(gTick)), missed = seen_.Load(nearAt(hint) + (mirror ? 28u : 16u));
    
    
    uint head = seen_.Load(OFF_HINT + hint * 16u + 8u), side = head >= HINT_NEW ? head & 7u : head >> 29, level_;
    float3 t, k_; frame(n, t, k_);
    float2 off = (float2(start & 65535u, start >> 16) / 32768.0 - 1.0) * (6.0 * cellSize(length(from), level_));
    uint beside = hintAt(from + gCam.position + t * off.x + k_ * off.y, sideWay(side), side, length(from), false);
    [loop] for (uint k = missed ? 0u : 1u; k <= room + looks; k++)
    {
        
        uint which = missed & 0x7fffu;
        float promise = 1.0, ways = 32.0;
        if (k > room)
        {
            uint row = (start % many + k) % many;
            which = seen_.Load(OFF_SPOTS + 16u + (row < glow_ ? row : SPOTS - 1u - (row - glow_)) * 4u);
            promise = comes; ways = 0.0;
        }
        Spot s;
        if (k > 0u && k <= room)
        {
            uint e = beside == NO_HINT || beside == hint ? 0u : seen_.Load(nearRow(beside, first + k - 1u));
            if (!nearHas(e)) { k = room; continue; }
            which = e & 0x7fffu; ways = min(float(e >> 26), 8.0);
            s = spotFrom(which, from);
            promise = ways > 0.0 ? min(nearWorth(e) / max(s.worth, 1e-20), 1.0) : comes;
        }
        else s = spotFrom(which, from);
        promise *= s.worth;
        float its = nearGives(mirror, s, promise, n, b);
        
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
    uint4 head = seen_.Load4(OFF_HINT + hint * 16u), place = seen_.Load4(nearAt(hint));
    if (head.x == 0u || gTick - head.y > 1u || all(place.xyz == 0u)) return;
    
    if (((hint ^ gTick) & 1u) && nearHas(seen_.Load(nearRow(hint, 0u)))) return;
    float3 n = sideWay(head.z >= HINT_NEW ? head.z & 7u : head.z >> 29), from = asfloat(place.xyz) - gCam.position;
    
    float comes, sure;
    comesOf(place.w, comes, sure);
    uint j;
    Near o;
    nearPick(hint, false, from, n, (Lobe)0, comes, o);
    [unroll] for (j = 0u; j < NEAR_SPOTS / 4u; j++) world.Store4(nearRow(hint, 4u * j), uint4(o.own[4u * j], o.own[4u * j + 1u], o.own[4u * j + 2u], o.own[4u * j + 3u]));
    world.Store2(nearAt(hint) + 12u, uint2(cameOf(o, comes, sure), 0u));
    uint2 mirror = seen_.Load2(nearAt(hint) + 20u);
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


#define KNOWN 0x10000000u
#define OF_CELL 0x20000000u                    
#define CELL_RAYS 4u                           




uint hitAt(uint i) { return i < PIXELS ? pathAt(i, gTick & 1u) : OFF_LIGHT + (i - PIXELS) * 16u; }




#define GOES 0x80000000u
#define APART 0x20000000u   
#define LEAFY 0x10000000u   
#define FRONT_AT 24u        
#define FRONT_STEPS 25.0
#define GLOSSED 0x40000000u 
uint heavies() { return min(seen_.Load(OFF_RAYS + 32u), RAYS); }
uint goings() { return min(seen_.Load(OFF_RAYS + 20u), RAYS - heavies() + PIXELS); }

#define HEAVY_ALONE 0x10000u 
uint2 theseGo() { return seen_.Load2(OFF_RAYS + 36u); }
uint leafAt(uint k) { return endAt(k, gTick & 1u); }
uint heavyAt(uint k) { return heldAt(0u, gTick & 1u) + (RAYS - 1u - k) * 4u; }
uint goingAt(uint k)
{
    uint room = RAYS - heavies();
    return k < room ? heldAt(0u, gTick & 1u) + k * 4u : leafAt(PIXELS - 1u - min(k - room, PIXELS - 1u));
}
#define CELL_SHARE 0.5
#define PACK 256u                              
uint rowOf(uint3 group, uint lane) { return (group.y * 256u + group.x) * 64u + lane; }
uint3 groupsFor(uint n) { uint g = (n + 63u) / 64u; return uint3(min(g, 256u), (g + 255u) / 256u, 1u); }
uint3 packsFor(uint n) { uint g = (n + PACK - 1u) / PACK; return uint3(min(g, 256u), (g + 255u) / 256u, 1u); }

uint cellRays() { return CELL_RAYS * min(seen_.Load(OFF_CACHE), TODO_MAX); }
uint inRow() { return min(cellRays() + seen_.Load(OFF_RAYS), RAYS); }
void seedFor(uint2 ray, uint stage)
{
    uint own = ray.x & ~KNOWN;
    if (own & OF_CELL) own = (own & 0x3f800000u) | seen_.Load(OFF_TODO + (own & 0x7fffffu) * 4u); 
    gSeed = hash32(own * 0x9e3779b1u + stage) ^ hash32(gTick >> 10u);
    gDimension = 0u;
}
struct Start { uint kind; float3 from, way; float begin, spread; };
#define CELL_OUT 0.012 

Start startOfRay(uint2 ray)
{
    Start o;
    uint index = ray.x & 0x7fffffu;
    if (ray.x & OF_CELL)
    {
        uint4 at = seen_.Load4(OFF_FROM + index * 16u);
        o.kind = 0u; o.way = unpackNormal(ray.y); o.begin = 0.0; o.spread = 0.15;
        o.from = asfloat(at.xyz) - gCam.position + unpackNormal(at.w) * CELL_OUT;
        return o;
    }
    uint2 id = uint2(index % gFull.x, index / gFull.x);
    uint4 g = seen_.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    float own;
    uint outside_ = seen_.Load(OFF_SUN + index * 4u), stuff = seen_.Load(stuffAt(index)), other = seen_.Load(OFF_DYE + index * 4u);
    float3 p = viewRay(id) * z, n = planeAt(index, own);
    Outer outer;
    unpackOuter(outside_, outer);
    o.kind = (ray.x >> 23) & 3u;
    o.way = unpackNormal(ray.y);
    o.begin = o.kind == 2u ? 0.01 : outer.person ? 0.03 : 0.0;
    o.from = o.kind == 2u ? p - n * (0.02 + 0.0014 * z) : startOf(outer, p, n, -normalize(p), z);
    o.spread = 0.12;
    if (o.kind & 1u)
    {
        bool coat = (g.w >> 31) != 0u && !outer.person;
        uint film = filmBy(g, stuff, other);
        float rough = o.kind == 3u ? topRough(g, film) : film && outer.person ? topRough(g, 0u) : film >> 30 == 3u ? filmRough(g, film)
            : coat ? float(g.z & 127u) / 127.0 : own;
        o.spread = MIRROR_PIXEL + 0.5 * mirrorSpread(rough);
    }
    return o;
}
#define OF_PICTURE 0x8000u 


static float3 gGlaze = 1.0; 
uint packGlaze(float3 left, uint dice) { uint3 q = uint3(saturate(left) * float3(7.0, 15.0, 7.0) + float(dice >> 8) * 0x1p-24); return q.x << 22 | q.y << 25 | q.z << 29; }
float3 unpackGlaze(uint v) { return float3((v >> 22) & 7u, (v >> 25) & 15u, v >> 29) / float3(7.0, 15.0, 7.0); }
uint fewer(uint n) { return ((n & 65535u) * 2047u + 32767u) / 65535u | (((n >> 16) * 2047u + 32767u) / 65535u) << 11; }
uint wider(uint n) { return ((n & 2047u) * 65535u + 1023u) / 2047u | ((((n >> 11) & 2047u) * 65535u + 1023u) / 2047u) << 16; }

uint innerOf(uint2 ray)
{
    uint hinted = world.Load(ray.x & OF_CELL ? OFF_WENT + (ray.x & 0x7fffffu) * 4u : OFF_HINTED + (ray.x & 0x7fffffu) * 4u);
    return hinted ? innerBy(hinted >> 18) : 0u;
}
uint2 packFound(float3 light, float far, float3 face) { return uint2(pack9(light * gCam.exposure), f32tof16(min(far, 65000.0)) | (packEnd(face) << 16)); }



#define SORTED_SHADE (128u + 88u)
#define SORTED_HEAVY (256u + 88u)
#define SORTED_ON (384u + 88u)

[RootSignature(RS)]
[numthreads(1, 1, 1)]
void tally()
{
    header();
    uint n = inRow();
    dump.Store3(0, groupsFor(n));
    dump.Store3(48, packsFor(n));
    dump.Store3(SORTED_SHADE, uint3(n, 1u, 1u));
    world.Store2(OFF_RAYS + 16u, 0u);
    world.Store2(OFF_RAYS + 32u, 0u);
    gridMade();
}

[RootSignature(RS)]
[numthreads(1, 1, 1)]
void tallyMore()
{
    dump.Store3(64, packsFor(heavies()));
    dump.Store3(SORTED_HEAVY, uint3(heavies(), 1u, 1u));
    if (samples & HEAVY_ALONE) return; 
    dump.Store3(16, groupsFor(min(seen_.Load(OFF_RAYS + 16u), PIXELS)));
    uint had = theseGo().x, all_ = goings();
    world.Store2(OFF_RAYS + 36u, uint2(all_, had));
    dump.Store3(32, groupsFor(all_ - had));
    dump.Store3(SORTED_ON, uint3(all_ - had, 1u, 1u));
}






#define NOWHERE 0x7fc00000u 
struct Cell { float count; uint cell; 
    float3 p, n; float size, sure; uint4 was, was1; };
bool cellAsked(uint at, bool aimed, out Cell c)
{
    c = (Cell)0;
    if (at >= min(seen_.Load(OFF_CACHE), TODO_MAX)) return false;
    c.cell = seen_.Load(OFF_TODO + at * 4u);
    uint4 where = world.Load4(aimed ? OFF_FROM + at * 16u : OFF_PLACE + c.cell * 16u);
    if (!aimed) world.Store4(OFF_FROM + at * 16u, where);
    else if (where.x == NOWHERE) return false;
    c.was = seen_.Load4(OFF_LIT + c.cell * 32u); c.was1 = seen_.Load4(OFF_LIT + c.cell * 32u + 16u);
    c.p = asfloat(where.xyz) - gCam.position; c.n = unpackNormal(where.w);
    uint level;
    c.size = cellSize(length(c.p), level);
    c.sure = f16tof32(c.was.w);
    if (!all(isfinite(asfloat(c.was.xyz))) || !all(isfinite(asfloat(c.was1.xyz)))) c.sure = 0.0;
    
    if (((gTick - (c.was.w >> 16)) & 65535u) > 90u) c.sure = min(c.sure, 2.0);
    
    c.count = c.sure < CELL_SURE ? 4.0 : 1.0;
    return all(isfinite(c.p));
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void cellsAim(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint at = (group.y * 64u + group.x) * 64u + lane;
    if (at - lane >= min(seen_.Load(OFF_CACHE), TODO_MAX)) return;
    if (at >= min(seen_.Load(OFF_CACHE), TODO_MAX)) return;
    Cell c;
    if (!cellAsked(at, false, c))
    {
        
        [unroll] for (uint e = 0; e < CELL_RAYS; e++) world.Store2(rayAt(at * CELL_RAYS + e), uint2(at | OF_CELL | KNOWN, 0u));
        return;
    }
    
    
    
    [branch] if (seen_.Load(OFF_FROM + at * 16u) & 1u)
    {
        float deep = behindThin(c.p, -c.n, CELL_OUT, false);
        if (buried(c.p, c.n, deep, 0.5, false))
        {
            world.Store(OFF_FROM + at * 16u, NOWHERE);
            [unroll] for (uint e = 0; e < CELL_RAYS; e++) world.Store2(rayAt(at * CELL_RAYS + e), uint2(at | OF_CELL | KNOWN, 0u));
            return;
        }
        world.Store3(OFF_FROM + at * 16u, asuint(c.p + gCam.position + c.n * (deep - CELL_OUT)));
    }
    else if (isNear(c.p))
    {
        float gap = block(1u, LIGHT_SEES & 0x7Fu, c.p + c.n * 0.001, c.n, 0.0, 2.0 * CELL_OUT);
        if (gap >= 0.0) world.Store3(OFF_FROM + at * 16u, asuint(asfloat(seen_.Load3(OFF_FROM + at * 16u)) - c.n * (CELL_OUT - 0.5 * gap)));
    }
    gSeed = hash32(c.cell * 0x9e3779b1u + 0x3c6ef372u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    uint hint = hintAt(asfloat(seen_.Load3(OFF_FROM + at * 16u)), c.n, hintSide(c.n, hash32(c.cell) + gTick), length(c.p), false);
    if (hint != NO_HINT && !(hintKnows(seen_.Load(OFF_HINT + hint * 16u + 8u)) >= HINT_LEAST)) hint = NO_HINT;
    
    float rows[8] = { 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0 }, sum_ = 0.0;
    uint table = OFF_HINT_WAY + hint * HINT_BYTES, hinted = 0u, fines = 0u;
    if (hint != NO_HINT)
    {
        [unroll] for (uint r = 0; r < 8u; r++)
        {
            [loop] for (uint b = r * 8u; b < r * 8u + 8u; b += 2u)
            {
                uint4 v = world.Load4(table + b * 8u);
                rows[r] += asfloat(v.x) * hintFaces(hintWay(b, 0.5), c.n) + asfloat(v.z) * hintFaces(hintWay(b + 1u, 0.5), c.n);
            }
            sum_ += rows[r];
        }
        if (sum_ > 1e-12 && isfinite(sum_)) { hinted = hint << 18 | asuint(sum_) >> 13; sum_ = hintTotal(hinted); }
        fines = finesOf(hint);
    }
    world.Store(OFF_WENT + at * 4u, hinted);
    Spots spots = (Spots)0;
    float3 from = asfloat(seen_.Load3(OFF_FROM + at * 16u)) - gCam.position + c.n * CELL_OUT;
    if (SIGNS && hinted) spots = spotsFor(false, hint, from, c.n);
    [loop] for (uint i = 0; i < CELL_RAYS; i++)
    {
        float2 u = rnd2();
        
        
        if (SIGNS) gDimension = max(gDimension, 4u);
        float3 d;
        if (hinted && rnd() < CELL_SHARE)
        {
            float left = rnd() * sum_;
            uint b = 0u, end;
            [unroll] for (uint r = 0; r < 7u; r++) if (b == r * 8u && left >= rows[r]) { left -= rows[r]; b += 8u; }
            float its = 0.0, over_ = left;
            [loop] for (end = b + 8u; b < end; b++)
            {
                its = asfloat(world.Load(table + b * 8u)) * hintFaces(hintWay(b, 0.5), c.n);
                if (left < its || b + 1u == end) break;
                left -= its;
            }
            uint fine = fineOf(fines, b);
            if (fine < FINER)
            {
                
                float into = min(left / max(its, 1e-20), 0.9999999) * 16.0 * asfloat(world.Load(table + b * 8u));
                uint part = 0u;
                [loop] for (; part < 15u; part++) { float v = asfloat(world.Load(table + 512u + (fine * 16u + part) * 8u)); if (into < v) break; into -= v; }
                u = finePart(part, u);
            }
            d = hintWay(b, u);
        }
        else d = cosineSample(c.n, u);
        if (spots.share > 0.0)
        {
            float pick = rnd();
            u = rnd2();
            if (pick < spots.share) spotTaken(false, hint, spots, from, pick / spots.share, u, d);
        }
        world.Store2(rayAt(at * CELL_RAYS + i), uint2(at | i << 25 | OF_CELL, packNormal(d)));
    }
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void cellsSettle(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint at = (group.y * 64u + group.x) * 64u + lane;
    if (at - lane >= min(seen_.Load(OFF_CACHE), TODO_MAX)) return;
    loadLamps();
    Cell c;
    if (!cellAsked(at, true, c)) return;
    gSeed = hash32(c.cell * 0x9e3779b1u + 0x1b873593u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    float3 before = asfloat(c.was.xyz), before1 = asfloat(c.was1.xyz), sun = 0.0, rest = 0.0;
    float sure = c.sure, turns = float(CELL_RAYS);
    
    
    float top = 8.0 * CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20);
    uint first = at * CELL_RAYS, hinted = seen_.Load(OFF_WENT + at * 4u);
    SpotsMet met = (SpotsMet)0;
    if (SIGNS && hinted) met = spotsMet(false, hinted >> 18, c.p + c.n * CELL_OUT, c.n, rayAt(first), CELL_RAYS);
    float spare = spotSpare(met), wider = 1.0 / (1.0 - met.share), bright = 0.0;
    uint brightest = 0u; 
    gWorth = 0.5 * INV_PI * gCam.exposure / gLevel;
    uint2 whose = seen_.Load2(OFF_PLACE + c.cell * 16u);
    gInner = whose.y & 1u; gOtherSide = (whose.x & 1u) != 0u;
    sun = direct<4>(c.p, c.n, CELL_RAYS, min(0.09 * c.size * c.size, 1.0));
    
    sun += thrownOn(c.p, c.p + c.n * CELL_OUT, c.n, c.n, world.Load(OFF_SUNS + 4u), 32u);
    [loop] for (uint i = 0; i < CELL_RAYS; i++)
    {
        uint2 found = seen_.Load2(foundAt(first + i));
        float3 d = unpackNormal(seen_.Load(rayAt(first + i) + 4u)), came = aired(c.p + c.n * CELL_OUT, d, f16tof32(found.y & 32767u), unpack9(found.x) / gCam.exposure, 0.0);
        float room = 0.0;
        if (hinted)
        {
            float even = max(dot(d, c.n), 0.0) * INV_PI;
            float chance = lerp(even, hintChance(hinted, d, c.n), CELL_SHARE);
            if (met.share > 0.0)
            {
                if (met.chance[i] > 0.0) spotTold(hinted >> 18, met.which[i], came, hash32(gSeed + i));
                room = (1.0 - spotLeft(met, i, chance)) * spare;
                chance = spotMixed(met, i, chance);
            }
            came *= even / max(chance, 1e-20);
        }
        if (most(came) > bright) { bright = most(came); brightest = i; }
        rest += bounded(came, (top + 8.0 * INV_PI * lum(before1)) * wider + room) * PI;
    }
    rest /= turns;
    
    
    
    if (sure > 0.0)
    {
        float3 t, k, all_ = before1; float parts = 1.0;
        uint level; cellSize(length(c.p), level);
        frame(c.n, t, k);
        float3 mid = c.p + gCam.position;
        t *= c.size; k *= c.size;
        Lit4 near = cellsLight(mid - t, mid + t, mid - k, mid + k, c.n, c.size, level);
        [unroll] for (uint j = 0u; j < 4u; j++)
        {
            Lit q = near.of[j];
            if (!q.known) continue;
            float its = lum(q.rest), own = lum(before1), w = saturate(4.0 - max(its, own) / max(min(its, own), 1e-20));
            all_ += q.rest * w; parts += w;
        }
        before1 = all_ / parts;
    }
    if (!all(isfinite(sun + rest))) return;
    float pure = pureOf(sun + rest);
    [branch] if (pureAsked() && purest(48u, pure))
    {
        uint way = seen_.Load(rayAt(first + brightest) + 4u);
        Hit h = beyond(c.p + c.n * CELL_OUT, unpackNormal(way), 0.003, reach);
        world.Store3(OFF_PURE + 52u, uint3(gTick, f32tof16(sure) | f32tof16(h.kind ? h.t : 0.0) << 16, h.kind ? recordWord(h.record, 0) >> 22 : 1023u));
        world.Store4(OFF_PURE + 64u, asuint(float4(sun, gCam.exposure / gLevel)));
        world.Store4(OFF_PURE + 80u, uint4(asuint(rest), way));
        world.Store4(OFF_PURE + 96u, asuint(float4(c.p + gCam.position, pure)));
    }
    
    
    
    float long_ = lum(before) + lum(before1), value = lum(sun) + lum(rest), quick = f16tof32(c.was1.w) * 16.0, strays = f16tof32(c.was1.w >> 16) * 16.0;
    if (sure < CELL_SURE) { quick = value; strays = value; }
    else
    {
        if (abs(quick - long_) > 1.5 * strays + 0.05 * long_) sure = min(sure, 5.0);
        strays = lerp(strays, abs(value - quick), 1.0 / 8.0);
        quick = lerp(quick, value, 1.0 / 6.0);
    }
    
    turns = c.count;
    float next = min(sure + turns, clamp(0.5 / max(asfloat(seen_.Load(992)), 1e-3), 2.0, CELL_OLD)), part = saturate(turns / next);
    world.Store4(OFF_LIT + c.cell * 32u, uint4(asuint(lerp(sure > 0.0 ? before : 0.0, sun, saturate(turns / min(next, 12.0)))), f32tof16(max(next, CELL_SURE)) | gTick << 16));
    world.Store4(OFF_LIT + c.cell * 32u + 16u, uint4(asuint(lerp(sure > 0.0 ? before1 : 0.0, rest, part)), f32tof16(min(quick / 16.0, 60000.0)) | f32tof16(min(strays / 16.0, 60000.0)) << 16));
    tellWrong();
}


#define HINT_SHARE 0.7
#define HINT_BOUND 4.0
#define BEHIND_BOUND 16.0 

float daylight() { return seen_.Load(60) ? smoothstep(100.0, 5000.0, lum(asfloat(seen_.Load3(64)))) : 0.0; }
float hintedChance(uint hinted, float3 d, float3 n, float else_) { return hinted ? lerp(else_, hintChance(hinted, d, n), HINT_SHARE) : else_; }







uint waysAsked(Pixel s) { return min((samples & 255u) * (s.person && s.z < 14.0 ? 2u : 1u), 4u); }




#ifdef BIG
uint rayShare() { return min(clamp(gFull.x * gFull.y / 8u * 21u, 4194304u, RAYS), RAYS - cellRays()); }
#else
uint rayShare() { return RAYS - cellRays(); }
#endif
uint waysOf(Pixel s, uint2 at)
{
    uint n = waysAsked(s), all_ = seen_.Load(OFF_RAYS + 28u), room = rayShare();
    if (all_ == 0u) return 1u;
    if (all_ <= room / 32u * 31u) return n;
    float turn = frac(52.9829189 * frac(dot(float2(at), float2(0.06711056, 0.00583715))) + float(gTick & 1023u) * 0.61803399);
    return clamp(uint(float(n) * 0.92 * float(room) / float(all_) + turn), 0u, n);
}
#define NO_ROOM 0xff000000u 
#define ROW_RESTS 0x40000000u 





#define REST_HALF 0.7  
#define REST_MOST 0.35 
#define REST_CALM 0.12 
uint turnsOf(uint2 id, uint index, float3 n)
{
    uint2 v = seen_.Load2(evenAt(id >> 3, gFull.x, (gTick & 1u) ^ 1u));
    if (!(v.y >> 16)) return 1u;
    float around = lum(float3(f16tof32(v.x & 65535u), f16tof32(v.x >> 16), f16tof32(v.y & 65535u))), all_ = lum(max(unpackHalf4(seen_.Load2(OFF_LIGHT + index * 8u)).rgb, 0.0));
    uint4 sun = seen_.Load4(48);
    if (sun.w)
    {
        float had = float(seen_.Load(OFF_SUN + index * 4u) & 255u) / 255.0;
        all_ += lum(asfloat(seen_.Load3(64))) * max(dot(n, asfloat(sun.xyz)), 0.0) * INV_PI * had * had * gOld.exposure;
    }
    float apart = f16tof32(seen_.Load(evenStray(id >> 3, gFull.x, (gTick & 1u) ^ 1u)) >> 16);
    if (apart > REST_CALM * all_) return 1u;
    return around < REST_MOST * all_ && apart < 0.5 * REST_CALM * all_ ? 4u : around < REST_HALF * all_ ? 2u : 1u;
}
bool restsNow(uint2 id, uint turns) { return turns > 1u && (((id.x ^ id.y ^ gTick) & 1u) || (turns > 2u && ((id.y ^ (gTick >> 1)) & 1u))); }



#define GAP_OUT 0.12
#define GAP_FAR 3.0
#define GAP_Z 15.0
bool inGap(float3 p, float3 back)
{
    RayDesc w = { p + back * OUT_EYE, 0.0, -back, OUT_EYE + GAP_FAR };
    QUERY(RAY_FLAG_CULL_BACK_FACING_TRIANGLES | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH | RAY_FLAG_FORCE_OPAQUE) q;
    q.TraceRayInline(scene1, RAY_FLAG_NONE, LIGHT_SEES, w);
    q.Proceed();
    return q.CommittedStatus() != COMMITTED_TRIANGLE_HIT;
}



#define SLIT_LOW 0.06  
#define SLIT_FAR 0.4   
#define SLIT_OUT 0.03  
float inSlit(float3 p, float3 n, float3 back)
{
    float t = block(1u, LIGHT_SEES, p + back * SLIT_FAR + n * SLIT_LOW, -back, 0.0, SLIT_FAR);
    return t < 0.0 ? 0.0 : SLIT_FAR - t + SLIT_OUT;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void starts(uint3 id : SV_DispatchThreadID)
{
    header();
    if (any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x;
    uint3 g = seen_.Load3(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    if (!(z > 0.0 && z < FAR_FADE)) return;
    float3 p = viewRay(id.xy) * z, n = plane(int2(id.xy), p, z, unpackNormal(g.y));
    world.Store(OFF_PLANE + index * 4u, packPlane(n, roughnessAt(id.xy, float(g.z & 127u) / 127.0)));
    Outer outer = outside(p, n, -normalize(p), z);
    [branch] if (TWO_SCENES && !outer.found && z < GAP_Z && inGap(p, -normalize(p))) { outer.before = GAP_OUT; outer.found = true; }
    [branch] if (TWO_SCENES && z < GAP_Z && n.z < -0.7) outer.before = max(outer.before, inSlit(p, n, -normalize(p)));
    world.Store(OFF_SUN + index * 4u, (seen_.Load(OFF_SUN + index * 4u) & 255u) | packOuter(outer));
    
    uint dice = hash32(index ^ hash32(gTick * 0x9e3779b9u)), stuff = seen_.Load(stuffAt(index));
    float thin = (dice & 63u) || outer.person || isPlant(stuff) || isHair(stuff, gTick) ? 0.0 : thinAt(index);
    [branch] if (thinEnough(thin) && isNear(p) && block(1u, LAMP_SEES, p + n * 0.04, -n, 0.0, 0.06) >= 0.0)
    {
        uint its = gBlocker;
        sheetSeen(its, stuff, thin, alone(p, n), float(dice >> 8) * 0x1p-24);
    }
    tellWrong();
}


groupshared uint gsWho[64], gsOf[16];
uint inTurn(uint lane, uint key)
{
    if (lane < 16u) gsOf[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    InterlockedOr(gsOf[key * 2u + (lane >> 5)], 1u << (lane & 31u));
    GroupMemoryBarrierWithGroupSync();
    uint before = countbits(gsOf[key * 2u + (lane >> 5)] & ((1u << (lane & 31u)) - 1u));
    [unroll] for (uint k = 0u; k < 16u; k++) if (k < key * 2u + (lane >> 5)) before += countbits(gsOf[k]);
    gsWho[before] = lane;
    GroupMemoryBarrierWithGroupSync();
    return gsWho[lane];
}
groupshared uint gsWant, gsFrom, gsAsked;
groupshared uint gsHintPick[2], gsHint[2];
groupshared float3 gsHintAt[2], gsHintNormal[2];
groupshared float4 gsHintMirror[2]; 
groupshared float gsHintWay[128]; 
groupshared float gsHintFine[128]; 
groupshared uint gsHintFines[2];
bool sameFace(uint which, float3 p, float3 n, float z) { return dot(n, gsHintNormal[which]) > 0.5 && abs(dot(p - gsHintAt[which], gsHintNormal[which])) < 0.02 * z + 0.1; }
bool hintFits(uint which, float3 p, float3 n, float z) { return gsHint[which] != NO_HINT && sameFace(which, p, n, z); }
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void aim(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    if (lane == 0u) { gsWant = 0u; gsAsked = 0u; gsHintPick[0] = gsHintPick[1] = 0xffffffffu; gsHint[0] = gsHint[1] = NO_HINT; }
    if (lane < 2u * TILE_EACH) gsSpotRow[lane] = 0u;
    if (lane < 8u) gsSpotTile[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    uint index = id.y * gFull.x + id.x, n = 0u, at = 0u;
    uint4 g = all(id.xy < gFull) ? seen_.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x);
    bool known = z > 0.0 && z < FAR_FADE;
    
    
    
    
    
    uint turn = hash32(group.y * 4099u + group.x + gTick * 0x9e3779b9u);
    float3 its = known ? viewRay(id.xy) * z : 0.0, itsNormal = unpackNormal(g.y);
    uint best_ = ((lane + turn) & 63u) << 8 | lane;
    if (known) InterlockedMin(gsHintPick[0], best_);
    GroupMemoryBarrierWithGroupSync();
    if (gsHintPick[0] == best_) { gsHintAt[0] = its; gsHintNormal[0] = itsNormal; }
    GroupMemoryBarrierWithGroupSync();
    if (known && !sameFace(0u, its, itsNormal, z)) InterlockedMin(gsHintPick[1], best_);
    GroupMemoryBarrierWithGroupSync();
    if (gsHintPick[0] == best_ || gsHintPick[1] == best_)
    {
        uint w = gsHintPick[0] == best_ ? 0u : 1u, film = filmAt(g, index);
        bool coat = (g.w >> 31) != 0u;
        float rough;
        planeAt(index, rough);
        if (w) { gsHintAt[1] = its; gsHintNormal[1] = itsNormal; }
        gsHintMirror[w] = float4(coat ? oct24(filmIsSecond(film) ? film & 0xffffffu : g.z >> 8) : itsNormal, coat ? topRough(g, film) : rough);
    }
    GroupMemoryBarrierWithGroupSync();
    
    if (lane < 2u && gsHintPick[0] != 0xffffffffu)
    {
        uint w = lane && gsHintPick[1] != 0xffffffffu ? 1u : 0u;
        gsHint[lane] = hintNear(gsHintAt[w], gsHintNormal[w], length(gsHintAt[w]), hash32(turn + (lane ? 7u : 0u)));
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u && gsHintPick[1] == 0xffffffffu) { gsHintAt[1] = gsHintAt[0]; gsHintNormal[1] = gsHintNormal[0]; gsHintMirror[1] = gsHintMirror[0]; }
    GroupMemoryBarrierWithGroupSync();
    [unroll] for (uint v = 0; v < 2u; v++)
    {
        uint table = OFF_HINT_WAY + gsHint[v] * HINT_BYTES + lane * 8u;
        gsHintWay[v * 64u + lane] = gsHint[v] == NO_HINT ? 0.0 : asfloat(seen_.Load(table));
        gsHintFine[v * 64u + lane] = gsHint[v] == NO_HINT ? 0.0 : asfloat(seen_.Load(table + 512u));
        if (lane == 0u) gsHintFines[v] = gsHint[v] == NO_HINT ? 0u : finesOf(gsHint[v]);
    }
    if (lane < 2u) { gsSpotHint[lane] = SIGNS ? gsHint[lane] : NO_HINT; gsSpotTile[lane * 4u] = gsSpotHint[lane] + 1u; }
    GroupMemoryBarrierWithGroupSync();
    tileChosen(lane, gsHintAt[0], gsHintAt[1], gsHintNormal[0], gsHintNormal[1], turn);
    
    if (TRIES(16u) && ((group.x + group.y + gTick) & 1u)) tileKept(lane, group.xy);
    else tileShown(lane, group.xy, uint2(gsHintPick[0], gsHintPick[1]) != 0xffffffffu, gsHintAt[0], gsHintAt[1], gsHintMirror[0], gsHintMirror[1], turn);
    if (lane < 2u) world.Store4(nearbyAt(group.xy) + lane * 16u, uint4(gsSpotTile[lane * 4u], gsSpotTile[lane * 4u + 1u], gsSpotTile[lane * 4u + 2u], gsSpotTile[lane * 4u + 3u]));
    
    
    bool rest = known && restsNow(id.xy, max(HALF_OF_THEM ? 2u : 1u, RESTS ? turnsOf(id.xy, index, itsNormal) : 1u));
    uint who = inTurn(lane, !known ? 2u : rest ? 1u : 0u);
    id.xy = group.xy * 8u + uint2(who & 7u, who >> 3);
    index = id.y * gFull.x + id.x;
    g = all(id.xy < gFull) ? seen_.Load4(OFF_FG + index * 16u) : 0u;
    z = asfloat(g.x); known = z > 0.0 && z < FAR_FADE;
    rest = known && lane >= countbits(gsOf[0]) + countbits(gsOf[1]);
    its = known ? viewRay(id.xy) * z : 0.0; itsNormal = unpackNormal(g.y);
    uint2 mine[9];
    uint2 done = 0u; 
    uint2 dones[4] = { done, done, done, done };
    bool without = false, rests = false;
    if (known)
    {
        Place o = place(id.xy, index, g, z);
        Pixel s = o.s, c = o.c;
        float2 facetAt;
        axes(gCam);
        rest = rest && o.keep;
        if (rest)
        {
            float3 way, had, face;
            float far, stands, age;
            gSeed = hash32(index + 0x2f6b2c1du) ^ hash32(gTick >> 10u); gDimension = 0u;
            rest = recallPath(s, way, far, face, had, stands, age);
        }
        rests = rest;
        uint given = waysOf(s, id.xy), ways = max(given, 1u), count = 2u * ways, hinted = 0u;
        float all_ = 0.0, rows[8] = { 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0 };
        uint which = hash32(index ^ gTick * 0x9e3779b9u) >> 31;
        if (!hintFits(which, its, itsNormal, z)) which = hintFits(which ^ 1u, its, itsNormal, z) ? which ^ 1u : 2u;
        if (which < 2u)
        {
            [unroll] for (uint r = 0; r < 8u; r++)
            {
                [unroll] for (uint b = 0; b < 8u; b++) rows[r] += gsHintWay[which * 64u + r * 8u + b] * hintFaces(hintWay(r * 8u + b, 0.5), s.n);
                all_ += rows[r];
            }
            if (all_ > 1e-12 && isfinite(all_)) { hinted = gsHint[which] << 18 | asuint(all_) >> 13; all_ = hintTotal(hinted); }
        }
        world.Store(OFF_HINTED + index * 4u, hinted);
        Spots spots = (Spots)0;
        if (SIGNS && hinted && !rest) spots = spotsFor(true, hinted >> 18, s.from, s.n);
        
        
        float shown = shownShare();
        if (shown > TWO_FROM && o.one && !o.coat && !s.person && shownIn(gsSpotHint[0], s.from, lobeOf(o.m)) > TWO_FROM)
        {
            o.one = false; o.waits = GLINTS && GLITTER && !turnsAt(id.xy);
            world.Store(OFF_SUN + index * 4u, seen_.Load(OFF_SUN + index * 4u) | OUT_TWO);
        }
        bool plants = !s.person && z < 150.0;
        [loop] for (uint k = 0; k < count + (o.thin > 0.0 || o.coatRay ? 1u : 0u); k++)
        {
            uint kind = k == count ? (o.coatRay ? 3u : 2u) : k & 1u;
            if (((o.one || o.waits) && kind == 1u) || (kind == 0u && rest)) continue;
            float3 d;
            bool go;
            uint seen = 0u;
            if (kind < 2u) { gSeed = hash32(index + (k >> 1) * 0x51ed270bu) ^ hash32(gTick >> 10u); gDimension = 0u; }
            float2 u = rnd2();
            facetAt = rnd2();
            
            bool top = kind == 3u, mirrors = (kind & 1u) != 0u;
            if (mirrors || (kind == 0u && o.one && rnd() < 0.5))
            {
                Pixel by = o.m;
                if (top) by = c;
                d = mirrorWay(by, facetAt);
                if (mirrors && shown > 0.0 && (top || !s.person) && dull_(by))
                {
                    float pick = rnd();
                    u = rnd2();
                    shownTaken(s.from, pick, u, d);
                }
            }
            else d = cosineSample(kind == 2u ? -s.n : s.n, u);
            if (kind == 0u)
            {
                if (hinted && rnd() < HINT_SHARE)
                {
                    float left = rnd() * all_;
                    
                    uint b = 0u, end;
                    [unroll] for (uint r = 0; r < 7u; r++) if (b == r * 8u && left >= rows[r]) { left -= rows[r]; b += 8u; }
                    float its = 0.0, worth_ = 0.0;
                    [loop] for (end = b + 8u; b < end; b++)
                    {
                        worth_ = gsHintWay[which * 64u + b];
                        its = worth_ * hintFaces(hintWay(b, 0.5), s.n);
                        if (left < its || b + 1u == end) break;
                        left -= its;
                    }
                    uint fine = fineOf(gsHintFines[which], b);
                    if (fine < FINER)
                    {
                        
                        float into = min(left / max(its, 1e-20), 0.9999999) * 16.0 * worth_;
                        uint part = 0u;
                        [loop] for (; part < 15u; part++) { float v = gsHintFine[which * 64u + fine * 16u + part]; if (into < v) break; into -= v; }
                        u = finePart(part, u);
                    }
                    d = hintWay(b, u);
                }
                
                if (spots.share > 0.0)
                {
                    float pick = rnd();
                    u = rnd2();
                    if (pick < spots.share) spotTaken(true, hinted >> 18, spots, s.from, pick / spots.share, u, d);
                }
                uint met_;
                go = dot(d, s.n) > 0.0 && dot(d, s.g) > 0.0;
                if (go && plants && among(s, s.from, d, rnd(), met_))
                {
                    seen = KNOWN;
                    dones[k >> 1] = packFound(plantLight(met_), 0.2, -d);
                }
            }
            else if (kind == 2u) go = dot(d, s.g) < 0.0;
            else
            {
                float low = dot(d, s.g);
                go = top || o.apart ? dot(d, top ? c.n : o.m.n) > 0.0 : dot(d, s.n) > 0.0 && low > -0.02;
                
                if ((top || o.apart) && low < 0.01) d = normalize(d + s.g * (0.01 - low));
            }
            if (go) mine[n++] = uint2(index | kind << 23 | (k >> 1) << 25 | seen, packNormal(d));
        }
        InterlockedAdd(gsAsked, (2u * n * waysAsked(s) + ways) / (2u * ways));
        without = !given;
        if (without) n = 0u;
        if (n) InterlockedAdd(gsWant, n, at);
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u) { uint from = 0u; if (gsWant) world.InterlockedAdd(OFF_RAYS, gsWant, from); gsFrom = cellRays() + from; if (gsAsked) world.InterlockedAdd(OFF_RAYS + 24u, gsAsked, from); }
    GroupMemoryBarrierWithGroupSync();
    
    
    
    
    if (gsFrom + gsWant > RAYS)
    {
        [loop] for (uint e = gsFrom + lane; e < RAYS; e += 64u) world.Store2(rayAt(e), uint2(KNOWN, 0u));
        if (known) world.Store(OFF_THRU + index * 4u, NO_ROOM);
        return;
    }
    if (!known) return;
    at += gsFrom;
    world.Store(OFF_THRU + index * 4u, without ? NO_ROOM : at | n << 24 | (rests ? ROW_RESTS : 0u));
    [loop] for (uint i = 0; i < n; i++)
    {
        world.Store2(rayAt(at + i), mine[i]);
        if (mine[i].x & KNOWN) world.Store2(foundAt(at + i), dones[(mine[i].x >> 25) & 3u]);
    }
}

[RootSignature(RS)]
[numthreads(64, 1, 1)]
void shoot(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint i = rowOf(group, lane);
    if (i >= inRow()) return;
    uint2 ray = seen_.Load2(rayAt(i));
    if (ray.x & KNOWN) return;
    Start s = startOfRay(ray);
    gSees = s.spread < 0.1 ? MIRROR_SEES : LIGHT_SEES;
    gLearns = true;
    Hit h = beyond(s.from, s.way, s.begin, reach);
    gSees = LIGHT_SEES;
    bool glazed = gPane;
    float3 left = panes();
    glazed = glazed && any(left < 1.0);
    
    
    if (s.kind == 2u && ((!h.kind && s.way.z < 0.0) || buried(s.from, s.way, s.begin, h.kind ? min(h.t, 0.5) : 0.5, h.kind && h.t < 0.5))) { h = (Hit)0; h.prim = 1u; }
    else if (h.kind && s.spread < 0.1) h.normal = rounded(h, s.way);
    uint area = f32tof16(clamp(h.stretch, 0.0, 65000.0));
    uint2 there = h.kind ? uint2(asuint(max(h.t, 1e-6)), packNormal(h.normal)) : 0u;
    if (glazed && (h.kind || !h.prim)) there = uint2(h.kind ? there.x | 0x80000000u : 0u, (h.kind ? fewer(there.y) : 1u) | packGlaze(left, hash32(i ^ gTick * 0x9e3779b9u)));
    world.Store4(hitAt(i), uint4(there, ((h.record / 116u) & 0xffffffu) | (area << 24), (h.prim & 0xffffffu) | ((area >> 8) << 24)));
    world.Store2(foundAt(i), uint2(uint(h.bary.x * 65535.0 + 0.5) | uint(h.bary.y * 65535.0 + 0.5) << 16, (h.instance & 0xffffffu) | (h.shaped ? 1u << 24 : 0u)));
    uint many = WaveActiveCountBits(glazed), unused;
    if (many && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 32u, many, unused);
    tellWrong();
}
Hit loadHit(uint i, Start s, bool whole_)
{
    Hit h = (Hit)0;
    uint4 a = seen_.Load4(hitAt(i));
    bool glazed = a.x ? (a.x >> 31) != 0u : a.y != 0u;
    gGlaze = glazed ? unpackGlaze(a.y) : 1.0;
    h.t = asfloat(a.x & 0x7fffffffu);
    h.kind = a.x ? 1u : 0u;
    h.normal = unpackNormal(glazed ? wider(a.y) : a.y);
    h.position = s.from + s.way * h.t;
    if (!whole_) return h;
    uint2 b = seen_.Load2(foundAt(i));
    h.record = (a.z & 0xffffffu) * 116u; h.prim = a.w & 0xffffffu; h.instance = b.y & 0xffffffu;
    h.stretch = f16tof32((a.z >> 24) | ((a.w >> 24) << 8));
    h.shaped = (b.y >> 24) != 0u;
    h.bary = float2(b.x & 65535u, b.x >> 16) / 65535.0;
    return h;
}
uint listed(uint counter, bool mine)
{
    uint n = WaveActiveCountBits(mine), at = 0u, before = WavePrefixCountBits(mine);
    if (n && WaveIsFirstLane()) world.InterlockedAdd(counter, n, at);
    return WaveReadLaneFirst(at) + before;
}

void colour(uint i, out bool leaf, out bool goes, out bool missed)
{
    leaf = false; goes = false; missed = false;
    uint2 ray = seen_.Load2(rayAt(i));
    Start s = startOfRay(ray);
    Hit h = loadHit(i, s, true);
    seedFor(ray, 0x5ade0000u);
    gInner = innerOf(ray);
    float3 light = 0.0, through = 1.0, behind = 0.0, face = -s.way;
    float far = 10000.0;
    gCoarse = (ray.x & OF_CELL) != 0u;
    gFromPlace = !gCoarse && s.kind == 0u; gFlat = 0u; gSunApart = false; gLeaf = false; gSheet = noSheet();
    gEye = s.from; gEyeWide = !gCoarse && (s.kind & 1u) ? s.spread : 0.0;
#ifndef HEAVY
    if (!h.kind && h.prim) far = 5000.0;
    else if (!h.kind)
    {
        
        light = s.spread < 0.1 || (s.kind & 1u) ? skyFine(s.way) : skyLight(s.way); missed = true;
    }
    else
#endif
    {
        wanted(h, s.kind & 1u, s.spread < 0.1);
        goes = !meet(h, s.way, 0u, s.spread, through, light, behind);
#ifndef LIGHT_ONES
        uint dice = hash32(i ^ gTick * 0x9e3779b9u);
        if (!gRoom) spotSeen(h.position, h.normal, gGlows, false, dice);
        [branch] if (!(dice & 7u) && !gRoom && (!(dice & 56u) || glowing(recordWord(h.record, 0) >> 22))) glowTold(h, gGlows);
        
        if ((s.kind & 1u) && !gCoarse && any(gGlows > 0.0)) light = max(light - gGlows * highlightHas(h.position, h.normal, s.from, s.spread), 0.0);
#endif
        if (gFlat) mirrorSeen(h.position, h.normal, recordWord(h.record, 0) >> 22, gFlat == 2u, gGloss.f0, gGloss.rough, hash32(i ^ gTick * 0x85ebca6bu));
        leaf = any(behind > 0.0);
        far = h.t; face = h.normal;
        if (leaf || goes) world.Store2(hitAt(i) + 8u, uint2(gGloss.on ? packGloss() : pack9(behind * gCam.exposure), pack9(through)));
    }
    world.Store2(foundAt(i), packFound(light * gGlaze, far, face));
}
void toDo(uint i, bool leaf, bool goes, bool missed)
{
    
    leaf = leaf && !goes;
    uint a = listed(OFF_RAYS + 16u, leaf), b = listed(OFF_RAYS + 20u, goes), sky = WaveActiveCountBits(missed), unused;
    if (leaf && a < PIXELS) world.Store(leafAt(a), i);
    uint entry = i | GOES | (goes && gLeaf ? LEAFY : uint((1.0 - gSheet.front) * FRONT_STEPS + 0.5) << FRONT_AT) | (goes && gGloss.on ? GLOSSED | (gSunApart ? APART : 0u) : 0u);
#ifdef HEAVY
    if (goes) world.Store(goingAt(b), entry);
#else
    if (goes) world.Store(heldAt(0u, gTick & 1u) + b * 4u, entry); 
#endif
    if (sky && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 4u, sky, unused);
    
    if (goes && gCoarse) gWhy = 5u;
    [unroll] for (uint w = 0u; w < 6u; w++)
    {
        uint n = WaveActiveCountBits(goes && gWhy == w);
        if (n && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + (w ? 40u + w * 4u : 12u), n);
    }
}
uint headOf(uint record) { return recordWord((record & 0xffffffu) * 116u, 0); }
#ifndef HEAVY







bool shownHere(uint i, uint2 ray, inout bool asks)
{
    uint dice = hash32(i ^ gTick * 0x9e3779b9u);
    bool mirror = ((ray.x >> 23) & 1u) != 0u; 
    if (!SHOWN || (ray.x & KNOWN) || (!mirror && !(SHOWS_LIGHT && (dice & 3u)))) return false;
    Start s = startOfRay(ray);
    Hit h = loadHit(i, s, false);
    mirror = mirror && s.spread < 0.1;
    if (!h.kind || (!mirror && !(SHOWS_LIGHT && (dice & 3u)))) return false;
    seedFor(ray, 0x5ee70000u);
    float3 light;
    [branch] if (!mirror)
    {
        if (glowing(headOf(seen_.Load(hitAt(i) + 8u)) >> 22) || !shownThen(h.position, h.normal, true, light) || !gMatte || spotBright(light) > SPOT_SHOWN) return false;
        world.Store2(foundAt(i), packFound(light * gGlaze, h.t, h.normal));
        return true;
    }
    asks = true;
    if (!shownThen(h.position, h.normal, false, light)) return false;
    if (SIGNS && spotBright(light) > SPOT_SHOWN)
    {
        
        uint number = headOf(seen_.Load(hitAt(i) + 8u)) >> 22;
        spotSeen(h.position, h.normal, light, !glowing(number) || roomy(number), hash32(i ^ gTick * 0x9e3779b9u));
        light *= 1.0 - highlightHas(h.position, h.normal, s.from, s.spread);
    }
    light *= gGlaze;
    world.Store2(foundAt(i), packFound(light, h.t, h.normal) | uint2(0u, OF_PICTURE));
    if (lum(light) * gCam.exposure > 4.0)
    {
        uint number = headOf(seen_.Load(hitAt(i) + 8u)) >> 22, at = OFF_SHINES + ((number >> 5) & 15u) * 4u, bit = 1u << (number & 31u), old_;
        if (!(world.Load(at) & bit)) world.InterlockedOr(at, bit, old_);
    }
    return true;
}

void shownOf(bool asks, bool had)
{
    uint3 n = uint3(WaveActiveCountBits(asks), WaveActiveCountBits(asks && had), WaveActiveCountBits(!asks && had));
    if (!any(n) || !WaveIsFirstLane()) return;
    world.InterlockedAdd(OFF_CNT + 16u, n.x);
    world.InterlockedAdd(OFF_CNT + 20u, n.y);
    world.InterlockedAdd(OFF_SHOWN + 92u, n.z);
}
#endif
#ifdef SORTED



[shader("raygeneration")]
void shadeSorted()
{
    header();
    uint i = DispatchRaysIndex().x;
#ifdef HEAVY
    i = seen_.Load(heavyAt(i));
    if (i >= RAYS) return;
    dx::MaybeReorderThread(headOf(seen_.Load(hitAt(i) + 8u)) >> 22, 10u);
#else
    
    uint2 ray = seen_.Load2(rayAt(i));
    bool asks = false, had = shownHere(i, ray, asks), there = !(ray.x & KNOWN) && !had;
    shownOf(asks, had);
    uint4 met = there ? seen_.Load4(hitAt(i)) : 0u;
    uint head = met.x ? headOf(met.z) : 0u;
    bool later = met.x && heavy(head);
    uint c = listed(OFF_RAYS + 32u, later);
    if (later) world.Store(heavyAt(c), i);
    if (later || !there) return;
    dx::MaybeReorderThread(met.x ? head >> 22 : 0x400u, 11u);
#endif
    header();
    bool leaf, goes, missed;
    colour(i, leaf, goes, missed);
    toDo(i, leaf, goes, missed);
    tellWrong();
}
#else




#define NOT_HERE 63u
groupshared uint gsMany[64], gsStart[64], gsOrder[PACK];
void inOrder(uint lane, uint key)
{
    uint unused, to;
    if (lane < 64u) gsMany[lane] = 0u;
    GroupMemoryBarrierWithGroupSync();
    InterlockedAdd(gsMany[key], 1u, unused);
    GroupMemoryBarrierWithGroupSync();
    if (lane < 64u)
    {
        uint before = 0u;
        [loop] for (uint k = 0u; k < lane; k++) before += gsMany[k];
        gsStart[lane] = before;
    }
    GroupMemoryBarrierWithGroupSync();
    InterlockedAdd(gsStart[key], 1u, to);
    gsOrder[to] = lane | (key == NOT_HERE ? 0x80000000u : 0u);
    GroupMemoryBarrierWithGroupSync();
}
[RootSignature(RS)]
[numthreads(PACK, 1, 1)]
#ifdef HEAVY
void shadeHeavy(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
#else
void shade(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
#endif
{
    header();
    uint first = (group.y * 256u + group.x) * PACK, i = first + lane, key = NOT_HERE;
    
#ifdef HEAVY
    if (i < heavies()) key = (headOf(seen_.Load(hitAt(min(seen_.Load(heavyAt(i)), RAYS - 1u)) + 8u)) >> 22) % 62u;
#else
    bool later = false, asks = false, had = false;
    uint2 ray = i < inRow() ? seen_.Load2(rayAt(i)) : KNOWN;
    if (!(ray.x & KNOWN)) had = shownHere(i, ray, asks);
    shownOf(asks, had);
    if (!(ray.x & KNOWN) && !had)
    {
        uint4 met = seen_.Load4(hitAt(i));
        uint head = met.x ? headOf(met.z) : 0u;
        later = met.x && heavy(head);
        key = later ? NOT_HERE : met.x ? (head >> 22) % 62u : 62u;
    }
    uint c = listed(OFF_RAYS + 32u, later);
    if (later) world.Store(heavyAt(c), i);
#endif
    inOrder(lane, key);
    i = first + (gsOrder[lane] & 0xffffu);
    bool here = !(gsOrder[lane] >> 31), leaf = false, goes = false, missed = false;
#ifdef HEAVY
    if (here) i = seen_.Load(heavyAt(i));
    here = here && i < RAYS;
#endif
    if (here) colour(i, leaf, goes, missed);
    toDo(i, leaf, goes, missed);
    tellWrong();
}
#endif
void addTo(uint i, float3 light)
{
    uint at = foundAt(i);
    world.Store(at, pack9(unpack9(world.Load(at)) + light));
}
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void leafSun(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint k = rowOf(group, lane);
    if (k >= min(seen_.Load(OFF_RAYS + 16u), PIXELS)) return;
    uint i = seen_.Load(leafAt(k));
    if (i >= RAYS) return;
    Hit h = loadHit(i, startOfRay(seen_.Load2(rayAt(i))), false);
    if (sunny(h.position - h.normal * 0.012, asfloat(seen_.Load3(48)))) addTo(i, unpack9(seen_.Load(hitAt(i) + 8u)) * gGlaze * panes());
    tellWrong();
}


#ifdef SORTED
[shader("raygeneration")]
void goOnSorted()
{
    header();
    uint2 go = theseGo();
    uint k = go.y + DispatchRaysIndex().x, many = go.x;
#else
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void goOn(uint3 group : SV_GroupID, uint lane : SV_GroupIndex)
{
    header();
    uint2 go = theseGo();
    uint k = go.y + rowOf(group, lane), many = go.x;
    if (go.y + rowOf(group, 0u) >= many) return;
#endif
    loadLamps();
    uint entry = k < many ? seen_.Load(goingAt(k)) : 0u, i = (entry & ~(GLOSSED | APART | LEAFY | 15u << FRONT_AT)) ^ GOES;
    if (i < RAYS)
    {
        uint2 ray = seen_.Load2(rayAt(i)), left = seen_.Load2(hitAt(i) + 8u);
        Start s = startOfRay(ray);
        Hit h = loadHit(i, s, false);
        axes(gCam);
        seedFor(ray, 0x60e50000u);
        gInner = innerOf(ray);
        if (entry & GLOSSED) { unpackGloss(left.x, -s.way); left.x = 0u; }
        gSunApart = (entry & APART) != 0u;
        gLeaf = (entry & LEAFY) != 0u;
        gSheet = noSheet();
        if (gLeaf) gSheet = sheetAs(leafThin()); else gSheet.front = 1.0 - float((entry >> FRONT_AT) & 15u) / FRONT_STEPS;
        gEye = s.from; gEyeWide = !(ray.x & OF_CELL) && (s.kind & 1u) ? s.spread : 0.0;
        float away; float3 face;
        float3 more = lead(h, true, unpack9(left.y), unpack9(left.x) / gCam.exposure, h.position, s.way, 0.0, s.spread, away, face) * gGlaze;
        if (all(isfinite(more))) addTo(i, more * gCam.exposure);
    }
    uint rays = WaveActiveSum(gRays), unused;
    if (rays && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT, rays, unused);
    tellWrong();
}


uint partOf(uint2 pixel)
{
    if (seen_.Load(OFF_TRUTH + ((gTick ^ 1u) & 1u) * 32u + 16u) + 1u != gTick) return 0u;
    uint2 part = min(((pixel & ~7u) + 4u) * uint2(8u, 6u) / gFull, uint2(7u, 5u));
    return OFF_PARTS + (part.y * 8u + part.x) * PART_SIZE;
}

float toldOf(float3 light) { return clamp(lum(light) * gCam.exposure, 0.0, 1e5); }
uint4 told32(float4 light) { return uint4(WaveActiveSum(light) * 32.0 + 0.5); }
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void settle(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    if (gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x, hinted = 0u;
    uint4 g = all(id.xy < gFull) ? seen_.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x);
    bool known = z > 0.0 && z < FAR_FADE;
    
    tileSpots(id.xy >> 3, lane);
    
    uint row = known ? seen_.Load(OFF_THRU + index * 4u) : 0u, sent = row == NO_ROOM ? 0u : (row >> 24) & 15u;
    uint who = inTurn(lane, !known ? 4u : row == NO_ROOM || (row & ROW_RESTS) ? (sent ? 2u : 3u) : sent > 1u ? 0u : 1u);
    id.xy = (id.xy & ~7u) + uint2(who & 7u, who >> 3);
    index = id.y * gFull.x + id.x;
    g = all(id.xy < gFull) ? seen_.Load4(OFF_FG + index * 16u) : 0u;
    z = asfloat(g.x); known = z > 0.0 && z < FAR_FADE;
    hinted = known ? seen_.Load(OFF_HINTED + index * 4u) : 0u; row = known ? seen_.Load(OFF_THRU + index * 4u) : 0u;
    if (all(id.xy == 0u))
    {
        MARK(3u)
        world.Store(OFF_PATH + 400u, gTick);
        world.Store(OFF_SLOT + 1032u + 4u * (gTick & 1u), gTick);
        uint unused;
        world.InterlockedAdd(OFF_CNT, inRow(), unused);
    }
    if (any(id.xy >= gFull)) return;
    uint side = gTick & 1u;
    world.Store(glitterAt(index) + 12u, 0u);
    if (!known) { world.Store(pathAt(index, side) + 12u, 0u); return; }
    Place o = place(id.xy, index, g, z);
    Pixel s = o.s, c = o.c;
    float top = CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20), away = 0.0, coatAway = 0.0;
    float3 light = 0, gleam = 0, other = 0;
    axes(gCam);
    gSeed = hash32(index + 0x2f6b2c1du) ^ hash32(gTick >> 10u); gDimension = 0u;
    float3 way = s.n, had = 0.0, face = -s.n;
    float far = 0.0, stands = 0.0, age = 0.0;
    bool past = o.keep && recallPath(s, way, far, face, had, stands, age);
    uint many = max(waysOf(s, id.xy), 1u), first = row & 0xffffffu, count = (row >> 24) & 15u;
    bool rest = past && (row & ROW_RESTS);
    if (row == NO_ROOM) { rest = true; count = 0u; }
    
    
    
    uint here = hintNear(s.p, unpackNormal(g.y), z, hash32(index ^ gTick * 0x9e3779b9u));
    float sky_ = here != NO_HINT ? openThere(here) : 0.0, outdoors = smoothstep(0.15, 0.4, sky_);
    float3 shaded = lerp(1.0, SHADE, smoothstep(0.03, 0.12, sky_) * daylight()), covered = cover(id.xy, s.p + gCam.position, z);
    shaded *= covered;
    if (all((id.xy & 15u) == 7u)) { uint unused; world.InterlockedAdd(OFF_COVER + 88u, uint(lum(covered) * 4096.0 + 0.5), unused); world.InterlockedAdd(OFF_COVER + 92u, 1u, unused); }
    float tried = 0.0, sentFar = 0.0;
    float3 cut = 0.0, lean = 0.0; float stays = 0.0; 
    float3 sentWay = s.n, sentLight = 0.0, sentFace = -s.n;
    uint taught = NO_HINT;
    
    if (!rest && (hash32(((id.y >> 3) << 16 | (id.x >> 3)) ^ hash32(gTick * 0x9e3779b9u)) & 1u))
    {
        float3 its = unpackNormal(g.y);
        taught = hintAt(s.p + gCam.position, its, hintSide(its, index * 0x85ebca77u + gTick), z, true);
        if (taught != NO_HINT && seen_.Load(OFF_HINT + taught * 16u + 4u) != gTick)
        {
            world.Store(OFF_HINT + taught * 16u + 4u, gTick);
            if (SIGNS)
            {
                
                world.Store3(nearAt(taught), asuint(s.p + gCam.position));
                if (o.coatRay) world.Store(nearAt(taught) + 20u, packEnd(c.n) | f32tof16(c.rough) << 16);
                else if (!s.person && !(o.one && o.coat)) world.Store(nearAt(taught) + 20u, packEnd(o.m.n) | f32tof16(o.m.rough) << 16);
            }
        }
    }
    
    
    
    
    
    
    
    float limit = top, all_ = top, least = s.person && !THROUGH ? 0.4 : 1.0;
    if (here != NO_HINT)
    {
        float3 unused_; float unused1_, unused2_;
        limit = min(top, HINT_BOUND * hintUsual(seen_.Load(OFF_HINT + here * 16u + 8u)) * gLevel / max(gCam.exposure, 1e-20));
        if (cutKnown(here, unused_, unused1_, unused2_)) top = limit;
    }
    
    
    SpotsMet met = (SpotsMet)0;
    
    if (SIGNS && hinted) met = spotsMet(true, hinted >> 18, s.from, s.n, rayAt(first), count);
    float spare = spotSpare(met), wider = 1.0 / (1.0 - met.share); 
    uint toSpots = 0u, part_ = partOf(id.xy);
    
    float shown = shownShare();
    uint4 shared_ = 0u;
    if (GLITTER && shown > 0.0 && row != NO_ROOM && (o.coatRay || (!o.one && !s.person)))
    {
        Pixel by = o.m;
        if (o.coatRay) by = c;
        if (mirrorSpread(by.rough) > GLITTER_LEAST && by.much == 0.0) shared_ = uint4(uint(saturate(by.rough) * 255.0 + 0.5) << 24, 0u, 0u, packEnd(by.n) | (o.waits ? 0u : GLITTER_IS) | (o.turns ? GLITTER_TURN : 0u));
    }
    bool behind = false; 
    float2 brought = 0.0; float4 steps = 0.0; 
    [loop] for (uint k = 0; k < count; k++)
    {
        uint2 ray = seen_.Load2(rayAt(first + k)), found = seen_.Load2(foundAt(first + k));
        uint kind = (ray.x >> 23) & 3u;
        float3 d = unpackNormal(ray.y), came = unpack9(found.x) / gCam.exposure;
        float dist = f16tof32(found.y & 32767u);
        if (!(kind & 1u)) came = aired(s.from, d, dist, came, outdoors); 
        
        
        float left = 1.0, room = 0.0, mixed = 0.0;
        if (met.share > 0.0 && kind != 2u)
        {
            float lobe_, even_ = max(dot(d, s.n), 0.0) * INV_PI;
            counts(s, d, o.one, lobe_);
            float others = hintedChance(hinted, d, s.n, o.one ? 0.5 * (even_ + lobe_) : even_);
            uint luck = hash32((index ^ gTick * 0x9e3779b9u) + k * 0x51ed270bu);
            left = spotLeft(met, k, others); room = (1.0 - left) * spare; mixed = spotMixed(met, k, others);
            if (kind == 0u && met.chance[k] > 0.0)
            {
                toSpots++;
                if (taught != NO_HINT) spotTold(hinted >> 18, met.which[k], came, luck);
                
                if (float(luck >> 16) >= left * 65536.0) left = -1.0;
            }
        }
        
        float its_ = 1.0, own = 1.0, spare_ = here != NO_HINT && kind != 2u ? 2.0 * hintFrom(here, d) : 0.0;
        if (SIGNS && (kind == 3u || (kind == 1u && !s.person)))
        {
            uint which = NO_SPOT;
            Pixel by = o.m;
            if (kind == 3u) by = c;
            
            if (!dull_(by)) { if (found.y & OF_PICTURE) spare_ = max(spare_, lum(came)); }
            else
            {
                Lobe lobe_ = lobeOf(by);
                float there = 0.0; 
                [branch] if (shown > 0.0)
                {
                    there = shownMet(s.from, d, which);
                    float mirrors_ = (1.0 - shown) * lobeChance(lobe_, d), all1 = mirrors_ + there;
                    if (all1 > 0.0) { own = saturate(mirrors_ / all1); its_ = own / (1.0 - shown); }
                    [branch] if (which < TILE_SHOWN)
                    {
                        toSpots++;
                        spare_ = max(spare_, shownSpare(which, s.from, lobe_, own));
                        uint its = gsShown[which] >> 26;
                        if (taught != NO_HINT && its < SHOWN_OWN) spotTold(gsSpotHint[its / NEAR_SHOWN], NEAR_SPOTS + its % NEAR_SHOWN, came, hash32((index ^ gTick * 0x9e3779b9u) + k * 0x51ed270bu));
                    }
                }
                else which = TILE_SHOWN;
                uint its = dist < 5000.0 ? spotMet((found.y & OF_PICTURE) != 0u, s.from + d * dist, endFace(found.y >> 16), came) : NO_SPOT;
                if (its != NO_SPOT)
                {
                    world.Store(ownAt(index), (its & SHOWN_NONE) | gTick << 16);
                    if (taught != NO_HINT && hinted && (which == TILE_SHOWN || (gsShown[which] >> 26) == SHOWN_OWN)) spotMissed(hinted >> 18, true, its);
                }
                [branch] if (!(found.y & OF_PICTURE) && dist < 5000.0 && lum(came) * its_ > 4.0 * (top + room + spare_)) spare_ = max(spare_, lobeFound(s.from + d * dist, endFace(found.y >> 16), s.from, lobe_));
                if (shared_.w && kind == (o.coatRay ? 3u : 1u) && (kind == 3u || !((ray.x >> 25) & 3u)))
                {
                    
                    float3 light_ = hazed(d, dist, came, outdoors);
                    light_ *= min(1.0, GLITTER_BOUND * (top + room + spare_) / max(lum(light_) * its_, 1e-20));
                    uint way_ = packNormal(d);
                    shared_.x |= ((way_ >> 4) & 4095u) | (way_ >> 20) << 12;
                    shared_.y = all(isfinite(light_)) ? pack9(light_ * gCam.exposure) : 0u;
                    
                    
                    
                    uint of_ = its == NO_SPOT ? TILE_SHOWN : shownPlace(its);
                    bool met_ = of_ < TILE_SHOWN || (its != NO_SPOT && which == TILE_SHOWN);
                    if (of_ == TILE_SHOWN) of_ = which;
                    shared_.z = f32tof16(min(dist, 60000.0));
                    if (there > 0.0 && of_ < TILE_SHOWN)
                    {
                        shared_.z |= uint(clamp((log2(there / shownChance(gsShown[of_])) + 4.0) * 1900.0, 0.0, 65535.0)) << 16;
                        shared_.w |= shownWhich(gsShown[of_]) << 16 | GLITTER_SPOT;
                    }
                    if (met_) shared_.w |= shownWhich(its) << 16 | GLITTER_MET;
                }
            }
        }
        if (SIGNS && hinted && taught != NO_HINT && kind < 2u && !(found.y & OF_PICTURE) && met.chance[k] == 0.0 && dist < 5000.0)
        {
            uint its = spotMet(false, s.from + d * dist, endFace(found.y >> 16), came);
            spotMissed(hinted >> 18, false, its);
            if (o.one && !o.coat && !s.person) spotMissed(hinted >> 18, true, its); 
        }
        if (taught != NO_HINT && kind < 2u && left >= 0.0 && !(found.y & OF_PICTURE)) teach(taught, d, came * min(left, own));
        if (taught != NO_HINT && kind < 2u && left >= 0.0 && dist > 5000.0) { uint old_; world.InterlockedAdd(OFF_HINT + taught * 16u + 12u, 1u, old_); }
        
        if (kind == 0u) came *= shaded;
        else if (kind == 2u) came *= covered;
        if (kind == 0u)
        {
            float lobe;
            float2 part = counts(s, d, o.one, lobe);
            float even = max(dot(d, s.n), 0.0) * INV_PI, chance = hintedChance(hinted, d, s.n, o.one ? 0.5 * (even + lobe) : even);
            if (met.share > 0.0) chance = mixed;
            float weight = part.x / max(chance, 1e-20), shiny = part.y / max(chance, 1e-20);
            if (!(part.x > 0.0)) continue;
            float3 seen = bounded(came * weight, least * top * wider + room);
            if (all(isfinite(came * weight)))
            {
                float3 off = max(came * weight - bounded(came * weight, least * limit * wider + room), 0.0);
                cut += off; lean += d * lum(off); stays += lum(off) * saturate(1.0 - lum(off) / max(lum(came * weight), 1e-20));
            }
            float value = lum(came) > 0.0 && weight > 0.0 ? lum(seen) / lum(came * weight) : 0.0; 
            light += seen;
            if (part_) steps += float4(toldOf(came * weight), dist > 5000.0 ? toldOf(came * weight) : 0.0, toldOf(seen), 0.0);
            float3 shone = bounded(came * shiny * value, 4.0 * (top * wider + room + spare_ * shiny));
            gleam += shone; if (o.one) away += dist; 
            if (part_ && o.one) brought += float2(toldOf(came * shiny), toldOf(shone));
            if (o.keep && value > 0.0)
            {
                float3 whole_ = came * value;
                float its = worth(whole_, part) / chance;
                tried += its;
                if (rnd() * tried < its)
                {
                    sentWay = d; sentFar = dist; sentLight = whole_; sentFace = endFace(found.y >> 16);
                    
                    if (dist < 5000.0) { float3 to = s.from + d * dist - s.p; sentFar = max(length(to), 1e-3); sentWay = to / sentFar; }
                }
            }
        }
        else if (kind & 1u)
        {
            float3 all1 = hazed(d, dist, came, outdoors) * ((kind == 1u ? shadowing(o.m, d) : shadowing(c, d)) * its_), shone = bounded(all1, 4.0 * (top + room + spare_));
            if (kind == 1u) { gleam += shone; away += dist; }
            else { other = shone; coatAway = dist; }
            if (part_) brought += float2(toldOf(all1), toldOf(shone));
        }
        
        else { other = came * (o.plant && z < 150.0 ? saturate(dist / 0.6) : 1.0); coatAway = dist; behind = all(isfinite(other)) && all(other >= 0.0); if (!behind) other = 0.0; }
    }
    if (taught != NO_HINT && here != NO_HINT) teachCut(here, cut, lum(light), lean, stays, s.n, many, hash32(index ^ gTick * 0x85ebca77u));
    if (shared_.w) world.Store4(glitterAt(index), shared_);
    toSpots = WaveActiveSum(toSpots);
    if (toSpots && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 28u, toSpots);
    if (part_)
    {
        uint4 all4 = told32(float4(brought, 0.0, 0.0) / float(many)), its4 = told32(steps / float(many));
        if (WaveIsFirstLane())
        {
            world.InterlockedAdd(part_ + 20u, all4.x); world.InterlockedAdd(part_ + 24u, all4.y);
            world.InterlockedAdd(part_ + 32u, its4.x); world.InterlockedAdd(part_ + 36u, its4.y); world.InterlockedAdd(part_ + 40u, its4.z);
        }
    }
    
    
    
    float its_ = behind ? lum(other) : 0.0, beside_ = WaveActiveSum(its_) - its_, others_ = float(WaveActiveCountBits(behind)) - 1.0;
    if (behind) other = bounded(other, max(all_, others_ > 0.0 ? BEHIND_BOUND * beside_ / others_ : 0.0));
    light /= float(many); gleam /= float(many); away /= float(many);
    
    world.Store(OFF_HINTED + index * 4u, rest || s.person || !all(isfinite(light)) ? 0u : max(pack9(light * gCam.exposure), 1u));
    if (rest && o.one) away = far;
    if (o.keep)
    {
        float lobe, parts = rest ? 0.0 : float(many);
        bool fresh = true;
        if (past)
        {
            age = min(age, PATH_TURNS);
            float2 part = counts(s, way, o.one, lobe);
            float had_ = 0.0;
            if (stands > 0.0 && dot(way, s.g) > 0.0 && part.x > 0.0)
            {
                stands = min(stands, 2.0 * (top * wider + spare) / max(lum(had) * part.x, 1e-20));
                had_ = age * stands * worth(had, part);
            }
            parts += age;
            tried += had_;
            if (had_ > 0.0 && rnd() * tried < had_) { sentWay = way; sentFar = far; sentLight = had; sentFace = face; fresh = false; }
        }
        float aim_ = worth(sentLight, counts(s, sentWay, o.one, lobe)), stand = aim_ > 0.0 && parts > 0.0 ? tried / (parts * aim_) : 0.0;
        if (!isfinite(stand)) stand = 0.0;
        uint n = packNormal(s.n);
        world.Store4(pathAt(index, side), uint4(packNormal(sentWay), pack9(sentLight * gCam.exposure), f32tof16(sentFar) | (f32tof16(min(stand, 60000.0)) << 16),
            f32tof16(z) | (((n >> 11) & 31u) << 16) | (((n >> 27) & 31u) << 21) | (clamp(uint(parts + 0.5), 1u, 63u) << 26)));
        world.Store(endAt(index, side), packEnd(sentFace) | (fresh ? 0x10000u : 0u) | (here + 1u) << 17);
        
        world.Store2(heldAt(index, side), packHalf4(light * gCam.exposure, 0.0));
        if (rest && o.one) gleam = 0.0;
    }
    else
    {
        world.Store2(heldAt(index, side), packHalf4(light * gCam.exposure, 0.0));
        world.Store(pathAt(index, side) + 12u, 0u);
        world.Store(endAt(index, side), (here + 1u) << 17);
    }
    world.Store2(OFF_GLOW + index * 8u, packHalf4(gleam * gCam.exposure, o.farOfTop ? coatAway : away));
    world.Store(OFF_THRU + index * 4u, pack9(other * gCam.exposure));
}









#define CHOICE_WAY 1u        
#define CHOICE_LOOK 2u       
#define CHOICE_LOST 4u       
#define CHOICE_OPEN 8u       
uint choiceAt(uint index) { return OFF_RAYS + 64u + index * 16u; }
uint slots()
{
    
    uint n = clamp(picks, 2u, 4u), all_ = 8u * (gFull.x * gFull.y);
    return n * all_ > PIXELS * ASKS_SIZE ? (n == 4u && 3u * all_ <= PIXELS * ASKS_SIZE ? 3u : 2u) : n;
}
uint lampsAt(uint index) { return OFF_ASKS + index * 8u * slots(); }


#define LAMP_HIDDEN 0x100u
uint packLamp(uint i, float w) { return i | (asuint(clamp(w, 1e-30, 1e30)) & 0x7ffffe00u); }


#define LAMP_GLAZED 0x80000000u
uint packGlazed(uint v, uint3 left)
{
    return LAMP_GLAZED | left.z << 27 | left.y << 23 | left.x << 19 | (clamp(((v & 0x7ffffe00u) + 0x10000u) >> 17, 0x1f40u, 0x273fu) - 0x1f40u) << 8 | (v & 255u);
}
float lampWeight(uint v) { return asfloat(v & LAMP_GLAZED ? (((v >> 8) & 2047u) + 0x1f40u) << 17 : v & 0x7ffffe00u); }
bool lampHidden(uint v) { return (v & (LAMP_GLAZED | LAMP_HIDDEN)) == LAMP_HIDDEN; }
float3 lampLeft(uint v) { return v & LAMP_GLAZED ? float3((v >> 19) & 15u, (v >> 23) & 15u, (v >> 27) & 15u) / 15.0 : 1.0; }
uint evenPart(uint index) { return choiceAt(index); } 

float2 spotFor(uint index, uint slot)
{
    gSeed = hash32(index * 0x9e3779b1u + slot * 0x3c6ef372u + 0x51075107u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    return rnd2();
}
uint lampTurns(Pixel s)
{
    return s.person && s.z < 14.0 ? min(picks * 2u, 4u) : min(picks, slots());
}


int2 besideOf(uint2 id, uint i)
{
    uint h_ = hash32(((id.y >> 3) << 16 | (id.x >> 3)) ^ hash32(gTick * 0x9e3779b9u + i * 0x632be5abu)), h2_ = hash32(h_);
    float a = 6.28318530718 * (float(h_ >> 8) * 0x1p-24), r = lerp(2.5, 30.0, float(h2_ >> 8) * 0x1p-24) * float(gFull.y) / 1080.0;
    return int2(id) + int2(round(float2(cos(a), sin(a)) * r));
}




uint chooseWay(uint2 id, uint index, Place o, float top, out float3 way, out float far, out float3 light, out uint others)
{
    others = 0u;
    Pixel s = o.s;
    uint side = gTick & 1u;
    uint4 v = seen_.Load4(pathAt(index, side));
    uint end = seen_.Load(endAt(index, side));
    light = 0.0;
    way = unpackNormal(v.x);
    float3 had = unpack9(v.y) / gCam.exposure;
    float stands = f16tof32(v.z >> 16), own = float(v.w >> 26), lobe;
    far = f16tof32(v.z & 65535u);
    float2 part = counts(s, way, o.one, lobe);
    float sum = own * stands * worth(had, part);
    if (!(sum > 0.0) || !isfinite(sum)) sum = 0.0;
    bool sure = (end & 0x10000u) != 0u;
    int from = -1;
    float3 at[SHARED], n[SHARED];
    float many[SHARED];
    uint i;
    [unroll] for (i = 0; i < SHARED; i++) { at[i] = 0.0; n[i] = 0.0; many[i] = 0.0; }
    [loop] for (i = 0; i < SHARED; i++)
    {
        int2 q = besideOf(id, i);
        if (any(q < 0) || any(q >= int2(gFull))) continue;
        uint j = uint(q.y) * gFull.x + uint(q.x);
        uint4 w = seen_.Load4(pathAt(j, side));
        uint tries = w.w >> 26;
        if (tries == 0u) continue;
        uint2 f = seen_.Load2(OFF_FG + j * 16u);
        float3 p = viewRay(uint2(q)) * asfloat(f.x), m = unpackNormal(f.y);
        
        if (dot(m, s.n) < 0.88 || abs(dot(p - s.p, s.n)) > 0.01 + 0.006 * s.z) continue;
        at[i] = p; n[i] = m; many[i] = float(tries);
        float stand = f16tof32(w.z >> 16), length_ = f16tof32(w.z & 65535u);
        if (!(stand > 0.0)) continue;
        float3 d = unpackNormal(w.x), light_ = unpack9(w.y) / gCam.exposure;
        if (length_ < 5000.0)
        {
            
            float3 to = p + d * length_ - s.p;
            float r2 = dot(to, to);
            stand *= bent(d, length_, to, r2, endFace(seen_.Load(endAt(j, side))));
            if (!(stand > 0.0)) { many[i] = 0.0; continue; }
            d = to * rsqrt(max(r2, 1e-10)); length_ = sqrt(r2);
        }
        float2 c = counts(s, d, o.one, lobe);
        if (!(dot(d, s.g) > 0.0)) continue;
        stand = min(stand, 2.0 * top / max(lum(light_) * c.x, 1e-20));
        float value = many[i] * stand * worth(light_, c);
        if (!(value > 0.0) || !isfinite(value)) continue;
        sum += value;
        if (rnd() * sum < value) { way = d; far = length_; had = light_; part = c; from = int(i); }
    }
    float aim_ = worth(had, part);
    if (!(sum > 0.0) || !(aim_ > 0.0)) return 0u;
    
    bool sky = far > 5000.0;
    float3 end_ = s.p + way * far;
    float mine = max(dot(way, s.n), 0.0), whole_ = own * mine, its = mine;
    float theirs[SHARED];
    [loop] for (i = 0; i < SHARED; i++)
    {
        theirs[i] = 0.0;
        if (!(many[i] > 0.0)) continue;
        float3 to = sky ? way : normalize(end_ - at[i]);
        float c = max(dot(to, n[i]), 0.0);
        whole_ += many[i] * c;
        if (int(i) == from) its = c; else theirs[i] = many[i] * c;
    }
    float stand = sum / aim_ * its / max(whole_, 1e-6);
    if (!(stand > 0.0) || !isfinite(stand)) return 0u;
    light = had * stand;
    [unroll] for (i = 0; i < SHARED; i++) others |= uint(saturate(theirs[i] / max(whole_, 1e-6)) * 255.0 + 0.5) << (8u * i);
    
    bool rests = TRIES(256u) && from < 0 && ((id.x + id.y + gTick) & 1u);
    return CHOICE_WAY | (from >= 0 || (!sure && !rests) ? CHOICE_LOOK : 0u) | (from < 0 ? CHOICE_LOST : 0u);
}

groupshared uint gsNear[8], gsNearN, gsFit;
bool fitted(uint i)
{
    uint n = min(gsNearN, 8u);
    [unroll] for (uint k = 0; k < 8u; k++) if (k < n && gsNear[k] == i && ((gsFit >> k) & 1u)) return true;
    return false;
}

float3 lampBy(Lamp o, float3 d)
{
    float3 c = o.at, a = o.axis;
    if (o.type != 2u) return c;
    float len = 0.5 * f16tof32(o.cone >> 16), dd = dot(d, d), ad = dot(a, d), x = dd - ad * ad;
    return c + a * clamp((ad * dot(c, d) - dd * dot(c, a)) / max(x, 1e-4 * dd), -len, len);
}


bool bulb(uint i, float3 d, float z, float3 n, uint index)
{
    Lamp o = lampOf(i);
    uint2 of = seen_.Load2(OFF_GLASS + 16u), t = seen_.Load2(OFF_GLASS + 256u + PIXELS * 4u + index * 8u);
    float2 near = asfloat(seen_.Load2(OFF_GLASS + 160u));
    float3 l = lampBy(o, d);
    float deep = dot(l, gZ);
    if (deep < 0.1 || deep > 80.0) return false;
    if (z > 0.0)
    {
        float3 in_ = lampNear(o, d * z) - d * z;
        float far2 = dot(in_, in_), behind = -dot(in_, n);
        
        
        if (behind > 0.0 && far2 < 0.0625 && behind * behind > 0.36 * far2) return true;
    }
    if (any(of != gFull)) return false;
    float g = near.x / ((near.y + 1.0) - asfloat(t.y));
    if (!(t.x & 0xffffffu) || !(asfloat(t.y) > 0.0) || !(g > 0.0) || !isfinite(g)) return false;
    float3 to = l - d * g;
    return dot(to, to) < 0.25 && dot(to, oct24(t.x & 0xffffffu)) < 0.0;
}
groupshared uint2 gsPast[4u * SEEN_N];
groupshared uint gsLow[256]; 
groupshared uint gsIn[8];
groupshared float gsNeed[256];
groupshared uint gsSettled[8]; 

void chooseLamps(Pixel s, uint fresh, Mirrors v, uint at, bool front)
{
    float u[4], chosen[4], total = 0.0;
    uint pick[4];
    uint many = min(gsListed, 256u);
    gClose = 1e-4;
    [unroll] for (uint z = 0; z < 4u; z++) { pick[z] = 0xffffffffu; chosen[z] = 0.0; u[z] = 0.0; }
    if (many == 0u) return;
    [unroll] for (uint j = 0; j < 4u; j++) if (j < fresh) u[j] = min((float(j) + rnd()) / float(fresh), 0.99999994);
    for (uint k = 0; k < many; k++)
    {
        uint i = gsList[k];
        float w = weigh(lampOf(i), s, v) * gsNeed[i];
        if (w <= 0.0) continue;
        total += w;
        float q = w / total;
        [unroll] for (uint t = 0; t < 4u; t++)
        {
            if (u[t] < q) { pick[t] = i; chosen[t] = w; u[t] = u[t] / q; }
            else u[t] = (u[t] - q) / max(1.0 - q, 1e-6);
            u[t] = min(u[t], 0.99999994);
        }
    }
    if (total <= 0.0) return;
    [unroll] for (uint m = 0; m < 4u; m++)
        if (m < fresh)
        {
            uint i = pick[m];
            float often = front && i != 0xffffffffu && ((gsSettled[(i >> 5) & 7u] >> (i & 31u)) & 1u) ? SETTLED_ASKS : 1.0;
            world.Store(at + m * 4u, i == 0xffffffffu || (often < 1.0 && rnd() >= often) ? 0u : packLamp(i, total / (chosen[m] * float(fresh) * often)));
        }
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void choose(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    loadLamps();
    if (lane == 0u) { gsZlo = 0x7f7fffffu; gsZhi = 0u; gsListed = 0u; gsNearN = 0u; gsFit = 0u; }
    if (lane < 8u) { gsIn[lane] = 0u; gsSettled[lane] = 0u; }
    GroupMemoryBarrierWithGroupSync();
    uint index = id.y * gFull.x + id.x;
    uint4 g = all(id.xy < gFull) ? seen_.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x);
    bool known = z > 0.0 && z < FAR_FADE;
    if (known) { InterlockedMin(gsZlo, asuint(z)); InterlockedMax(gsZhi, asuint(z)); }
    axes(gCam);
    
    float3 middle = 0.5 * (viewRay(group.xy * 8u + 3u) + viewRay(group.xy * 8u + 4u));
    float broad = length(viewRay(group.xy * 8u) - middle);
    Lamp own[4] = { lampOf(lane), lampOf(lane + 64u), lampOf(lane + 128u), lampOf(lane + 192u) };
    [unroll] for (uint m = 0; m < 4u; m++)
    {
        uint i = lane + 64u * m;
        if (i >= gCount || i >= 255u || own[m].gleam < 0.0) continue;
        float3 l = lampBy(own[m], middle), off = l - middle * (dot(l, middle) / dot(middle, middle));
        float deep = dot(l, gZ), wide = 0.8 + broad * deep;
        if (deep < 0.1 || deep > 80.0 || dot(off, off) > wide * wide) continue;
        uint to;
        InterlockedAdd(gsNearN, 1u, to);
        if (to < 8u) gsNear[to] = i;
    }
    GroupMemoryBarrierWithGroupSync();
    
    
    uint side_ = gTick & 1u, closest = 0u;
    int2 first_ = 0;
    bool knew = false;
    if (gsZhi != 0u && all(seen_.Load3(OFF_SEEN + (side_ ^ 1u) * 16u) == uint3(gTick - 1u, gFull)))
    {
        Camera old = gOld;
        float3 p = middle * asfloat(gsZlo) + gCam.position - old.position;
        axes(old);
        float deep = dot(p, gZ);
        float2 was = (float2(dot(p, gX), -dot(p, gY)) / max(deep, 1e-4) * 0.5 + 0.5) * float2(gFull) / 8.0 - 0.5;
        axes(gCam);
        knew = deep > 0.05 && all(was > -1.0) && all(was < float2(gFull) / 8.0);
        first_ = int2(floor(was));
        closest = (was.x - floor(was.x) >= 0.5 ? 1u : 0u) + (was.y - floor(was.y) >= 0.5 ? 2u : 0u);
    }
    if (lane < 4u * SEEN_N)
    {
        int2 t = first_ + int2((lane / SEEN_N) & 1u, lane / (2u * SEEN_N));
        uint2 e = knew && all(t >= 0) && all(t < int2((gFull + 7u) >> 3)) ? seen_.Load2(seenAt(uint2(t), gFull.x, side_ ^ 1u) + (lane % SEEN_N) * 8u) : uint2(NO_LAMP, 0u);
        gsPast[lane] = e;
        gsLow[e.x & 255u] = 4095u;
    }
    if (gsNearN && all(id.xy < gFull))
    {
        uint shows = 0u, nears = min(gsNearN, 8u);
        float3 d = viewRay(id.xy);
        [loop] for (uint k = 0; k < nears; k++) if (bulb(gsNear[k], d, known ? z : 0.0, known ? unpackNormal(g.y) : 0.0, index)) shows |= 1u << k;
        if (shows) InterlockedOr(gsFit, shows);
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane == 0u)
    {
        uint2 fit = 0xffffffffu;
        [unroll] for (uint k = 0; k < 8u; k++) if ((gsFit >> k) & 1u) fit[k >> 2] ^= (255u ^ gsNear[k]) << ((k & 3u) * 8u);
        world.Store2(fitAt(group.xy, gFull.x), fit);
        uint unused_, many = countbits(gsFit);
        if (many) world.InterlockedAdd(OFF_PATH + 636u, 1u, unused_);
    }
    if (gsZhi != 0u)
    {
        
        float3 lo = 3e38, hi = -3e38;
        [unroll] for (uint c = 0; c < 8u; c++)
        {
            float3 p = viewRay(group.xy * 8u + uint2((c & 1u) * 7u, ((c >> 1) & 1u) * 7u)) * asfloat((c & 4u) ? gsZhi : gsZlo);
            lo = min(lo, p); hi = max(hi, p);
        }
        Lamp own[4] = { lampOf(lane), lampOf(lane + 64u), lampOf(lane + 128u), lampOf(lane + 192u) };
        [unroll] for (uint k = 0; k < 4u; k++)
        {
            uint i = lane + 64u * k;
            if (i >= gCount || own[k].gleam < 0.0 || fitted(i)) continue;
            float3 v = own[k].at - clamp(own[k].at, lo, hi);
            float d = max(length(v) - 0.05 - (own[k].type == 2u ? 0.5 * f16tof32(own[k].cone >> 16) : 0.0), 0.0);
            if (d * d * own[k].reach >= 1.0) continue;
            uint at;
            InterlockedAdd(gsListed, 1u, at);
            gsList[at] = i;
            gsNeed[i] = 1.0;
            InterlockedOr(gsIn[i >> 5], 1u << (i & 31u));
        }
    }
    if ((gsPast[lane].y & 255u) >= 12u) InterlockedMin(gsLow[gsPast[lane].x & 255u], (gsPast[lane].x >> 8) & 4095u);
    GroupMemoryBarrierWithGroupSync();
    if (lane < SEEN_N)
    {
        uint2 e = gsPast[closest * SEEN_N + lane];
        uint number = e.x & 255u, i = number != NO_LAMP ? seen_.Load(OFF_SLOT + number * 4u) : NO_LAMP;
        if (number == NO_LAMP || i >= gCount || !(gsIn[i >> 5] & (1u << (i & 31u)))) e = uint2(NO_LAMP, 0u);
        else
        {
            e.x = (e.x & 0xfffffu) | min(gsLow[number], (e.x >> 8) & 4095u) << 20;
            gsNeed[i] = seenNeed(e);
            if (seenSettled(e)) InterlockedOr(gsSettled[(i >> 5) & 7u], 1u << (i & 31u));
        }
        world.Store2(seenAt(group.xy, gFull.x, side_) + lane * 8u, e);
    }
    GroupMemoryBarrierWithGroupSync();
    if (!known) return;
    Place o = place(id.xy, index, g, z);
    gSeed = hash32(index + 0x1b56c4e9u) ^ hash32(gTick >> 10u);
    gDimension = 0u;
    uint at = lampsAt(index), n = slots();
    [unroll] for (uint k = 0; k < 4u; k++) if (k < n) world.Store2(at + k * 8u, 0u);
    [loop] for (uint side = 0; side < (o.thin > 0.0 ? 2u : 1u); side++)
    {
        Pixel s = o.s;
        if (side == 1u) { s.n = -s.n; s.g = -s.g; }
        chooseLamps(s, lampTurns(s), mirrorsOf(o, s, side == 1u), at + side * n * 4u, side == 0u);
    }
}


bool seenBeside(int2 q, float3 p, float3 way, float far)
{
    uint index = uint(q.y) * gFull.x + uint(q.x);
    uint2 g = seen_.Load2(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    float3 at = viewRay(uint2(q)) * z, n = plane(q, at, z, unpackNormal(g.y));
    Outer outer;
    unpackOuter(seen_.Load(OFF_SUN + index * 4u), outer);
    float3 o = startOf(outer, at, n, -normalize(at), z), to = far > 5000.0 ? way * reach : p + way * far - o;
    float span = max(length(to), 1e-4);
    to /= span;
    gSkip = 0.004;
    bool gets = dot(to, n) > 0.0 && clear(o, to, far > 5000.0 ? reach : max(0.98 * span - 0.03, 0.002));
    gSkip = 0.0;
    return gets;
}

float3 onThisLamp(uint i, float3 p, float2 u)
{
    uint a = OFF_LAMP + i * LAMP_SIZE;
    float3 c = asfloat(world.Load3(a)) + asfloat(seen_.Load3(80)) - gCam.position, axis = asfloat(world.Load3(a + 32));
    uint type = world.Load(a + 28), g = world.Load(a + 64);
    if (type == 3u)
    {
        float3 side = asfloat(world.Load3(a + 80)), up = cross(axis, side);
        return c + side * ((2.0 * u.x - 1.0) * f16tof32(g & 65535u)) + up * ((2.0 * u.y - 1.0) * f16tof32(g >> 16));
    }
    if (type == 2u) c += axis * ((u.x - 0.5) * f16tof32(g >> 16));
    float3 v = c - p;
    float d = length(v);
    float3 t, k; frame(v / max(d, 1e-4), t, k);
    float r = min(max(f16tof32(g), LAMP_LEAST), 0.4 * d) * sqrt(type == 2u ? frac(u.x * 97.0) : u.x), phi = 6.28318530718 * u.y;
    return c + t * (r * cos(phi)) + k * (r * sin(phi));
}



bool inShade(float3 to, float u) { return u >= smoothstep(0.6, 1.0, length(to)); }
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void look(uint3 id : SV_DispatchThreadID)
{
    header();
    if (any(id.xy >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x, at = lampsAt(index), n = slots();
    uint4 g = seen_.Load4(OFF_FG + index * 16u), a1 = world.Load4(at), a2 = world.Load4(at + 16u);
    float z = asfloat(g.x);
    if (!(z > 0.0 && z < FAR_FADE)) return;
    uint4 has = select(uint4(0u, 1u, 2u, 3u) < n, 0xffffffffu, 0u); 
    a1 &= has.xxyy; a2 &= has.zzww;
    uint a[8] = { a1.x, a1.y, a1.z, a1.w, a2.x, a2.y, a2.z, a2.w }, todo = 0u, rays = 0u;
    [unroll] for (uint m = 0; m < 8u; m++) todo |= select(a[m], 1u << m, 0u);
    if (todo == 0u) return;
    float own;
    uint outside_ = seen_.Load(OFF_SUN + index * 4u), stuff = seen_.Load(stuffAt(index)), other = seen_.Load(OFF_DYE + index * 4u);
    float3 p = viewRay(id.xy) * z, back = -normalize(p), facing_ = planeAt(index, own);
    Outer outer;
    unpackOuter(outside_, outer);
    float3 from = startOf(outer, p, facing_, back, z);
    float under = 0.02 + 0.0014 * z, deep = -1.0;
    bool person = outer.person || (THROUGH && isHair(stuff, gTick)), coat = (g.w >> 31) != 0u && !person;
    
    uint film = filmBy(g, stuff, other);
    bool two = !person && !(coat && topRough(g, film) < 0.55 && (!(stuff & STUFF_VELVET) || film)) && thinEnough(thinBy(stuff));
    axes(gCam);
    [loop] while (todo)
    {
        uint slot = firstbitlow(todo), v = a[slot], its = v;
        todo &= todo - 1u;
        float3 o = from, gn = facing_, to = onThisLamp(v & 255u, p, spotFor(index, slot));
        bool shade = false;
        if (two && slot >= n)
        {
            if (deep < 0.0) deep = behindThin(p, facing_, under, isPlant(stuff));
            o = startBehind(p, facing_, under, deep, to); gn = -facing_;
            shade = inShade(to - p, float(hash32((index * 8u + slot) * 0x9e3779b1u ^ hash32(gTick)) >> 8) * 0x1p-24);
        }
        to -= o;
        float span = max(length(to), 1e-4);
        float3 d = to / span;
        float far = max(span - gapOf(v & 255u, d), 0.01);
        if (!(dot(d, gn) > 0.0)) its = v | LAMP_HIDDEN;
        else if (!shade)
        {
            rays++;
            gSkip = 0.004;
            bool open = !(!person && dot(gn, facing_) > 0.0 && intoSeen(p, d, gn, far)) && seesLamp(o, d, gn, far, gSkip, !person);
            gSkip = 0.0;
            if (!open) its = v | LAMP_HIDDEN;
            else if (gPane)
            {
                uint3 q = uint3(saturate(panes()) * 15.0 + float(hash32(index * 8u + slot ^ hash32(gTick)) >> 8) * 0x1p-24);
                if (any(q != 15u)) its = packGlazed(v, q);
            }
        }
        if (its != v) world.Store(at + slot * 4u, its);
    }
    uint sum = WaveActiveSum(rays), unused;
    if (WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 8u, sum, unused);
    tellWrong();
}
#define ASK_FIRST 4u 
groupshared uint gsBlocked; 
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void ways(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex)
{
    header();
    if (lane == 0u) gsBlocked = 0u;
    if (gFull.x * gFull.y > PIXELS) return;
    uint index = id.y * gFull.x + id.x, others = 0u, what = 0u, rays = 0u;
    uint4 g = all(id.xy < gFull) ? seen_.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x), far = 0.0;
    float3 p = 0.0, way = 0.0, light = 0.0;
    bool known = z > 0.0 && z < FAR_FADE, asks = false;
    axes(gCam);
    if (known)
    {
        Place o = place(id.xy, index, g, z);
        gSeed = hash32(index + 0x7a3d5e91u) ^ hash32(gTick >> 10u);
        gDimension = 0u;
        if (o.keep) what = chooseWay(id.xy, index, o, CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20), way, far, light, others);
        else known = false;
        p = o.s.p;
        bool open = true;
        [branch] if (what & CHOICE_LOOK)
        {
            float3 from = o.s.from, to = far > 5000.0 ? way * reach : p + way * far - from;
            float span = max(length(to), 1e-4);
            to /= span;
            gSkip = 0.004;
            open = dot(to, o.s.g) > 0.0;
            if (open) { rays++; open = clear(from, to, far > 5000.0 ? reach : max(0.98 * span - 0.03, 0.002)); }
            gSkip = 0.0;
            if (open) what |= CHOICE_OPEN;
        }
        asks = open && (others & 0xfcfcu) != 0u;
    }
    GroupMemoryBarrierWithGroupSync();
    
    
    
    
    
    uint own_ = (id.x & 1u) | (id.y & 1u) << 1;
    bool first = own_ == (hash32(((id.y >> 3) << 16 | (id.x >> 3)) ^ hash32(gTick * 0x9e3779b9u)) & (ASK_FIRST - 1u));
    float less = 0.0;
    [loop] for (uint turn = 0u; turn < 2u; turn++)
    {
        [branch] if (asks && first == (turn == 0u) && (turn == 0u || gsBlocked > 0u))
        {
            [loop] for (uint i = 0u; i < SHARED; i++)
            {
                uint its = (others >> (8u * i)) & 255u;
                if (its < 4u) continue;
                rays++;
                if (!seenBeside(besideOf(id.xy, i), p, way, far)) less += float(its) / 255.0;
            }
            if (less > 0.0) InterlockedOr(gsBlocked, 1u << own_);
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (less > 0.0) light *= 1.0 + (1.0 / max(1.0 - less, 0.05) - 1.0) * (float(ASK_FIRST) / float(countbits(gsBlocked)));
    if (known) world.Store4(choiceAt(index), uint4(packNormal(way), f32tof16(far), pack9(light * gCam.exposure), what));
    uint sum = WaveActiveSum(rays), unused;
    if (WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 8u, sum, unused);
    tellWrong();
}


[RootSignature(RS)]
[numthreads(64, 1, 1)]
void suns(uint slot : SV_DispatchThreadID)
{
    header();
    if (slot >= SUNS) return;
    uint at = sunAt(slot), i;
    uint4 head = world.Load4(at);
    if (!head.x) return;
    uint ago = gTick - head.y;
    uint4 now = world.Load4(at + 48u), known = world.Load4(at + 96u);
    float frames = asfloat(known.w), grown = asfloat(known.y), share_ = asfloat(known.x), came = asfloat(known.z);
    if (ago > SUN_OLD || !sunHigh() || !(frames >= 0.0) || frames > 1e6 || (frames == 0.0 && ago > 2u))
    {
        [unroll] for (i = 0u; i < 8u; i++) world.Store4(at + i * 16u, 0u);
        return;
    }
    if (ago == 0u)
    {
        float part = 1.0 / min(frames + 1.0, 32.0);
        float3 n = unpackNormal(world.Load(at + 28u)), c = float3(now.y & 255u, (now.y >> 8) & 255u, (now.y >> 16) & 255u) / 255.0;
        float4 one = float4(n, asfloat(now.x)), two = float4(c * c, float(now.y >> 24) / 255.0);
        if (frames > 0.0) { one = lerp(asfloat(world.Load4(at + 64u)), one, part); two = lerp(asfloat(world.Load4(at + 80u)), two, part); }
        one.xyz = normalize(one.xyz);
        if (!all(isfinite(one)) || !all(isfinite(two))) { world.Store(at + 4u, gTick - SUN_OLD - 1u); return; }
        world.Store4(at + 64u, asuint(one)); world.Store4(at + 80u, asuint(two));
        frames = min(frames + 1.0, 1000.0);
    }
    float smooth_ = float(head.w & 65535u), all_ = smooth_ + float(head.w >> 16);
    if (all_ > 0.0) share_ = lerp(share_, smooth_ / all_, frames <= 1.0 ? 1.0 : all_ / (all_ + 64.0));
    if (now.z) came = lerp(came, float(now.w) / float(now.z), float(now.z) / (float(now.z) + 256.0));
    else if (frames <= 1.0) came = 1.0;
    grown = saturate(grown + (ago > SUN_LEAVES ? -1.0 / float(SUN_OLD - SUN_LEAVES) : 1.0 / SUN_GROWS));
    world.Store(at + 12u, 0u); world.Store2(at + 56u, 0u);
    world.Store4(at + 96u, asuint(float4(share_, grown, came, frames)));
    if (frames == 0.0 || !(grown > 0.0) || !(share_ > 0.02) || !(dot(asfloat(world.Load3(at + 64u)), asfloat(seen_.Load3(48))) > 0.02)) return;
    uint row;
    world.InterlockedAdd(OFF_SUNS, 1u, row);
    world.Store(OFF_SUNS + 16u + row * 4u, slot);
}



#define SUN_TILE 16u
groupshared uint gsSuns[SUN_ROOM], gsSunN;
[RootSignature(RS)]
[numthreads(SUN_TILE, SUN_TILE, 1)]
void sunsLook(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    uint many = min(world.Load(OFF_SUNS + 4u), SUNS);
    if (!many) return;
    header();
    if (any(group.xy * SUN_TILE >= gFull) || gFull.x * gFull.y > PIXELS) return;
    if (lane == 0u) { gsZlo = 0x7f7fffffu; gsZhi = 0u; gsSunN = 0u; }
    GroupMemoryBarrierWithGroupSync();
    uint index = id.y * gFull.x + id.x;
    uint4 g = all(id.xy < gFull) ? seen_.Load4(OFF_FG + index * 16u) : 0u;
    float z = asfloat(g.x);
    bool known = z > 0.0 && z < FAR_FADE;
    if (known) { InterlockedMin(gsZlo, asuint(z)); InterlockedMax(gsZhi, asuint(z)); }
    GroupMemoryBarrierWithGroupSync();
    float3 sun = asfloat(seen_.Load3(48));
    if (gsZhi != 0u)
    {
        float3 lo = 3e38, hi = -3e38;
        [unroll] for (uint c = 0; c < 8u; c++)
        {
            float3 p = viewRay(group.xy * SUN_TILE + uint2(c & 1u, (c >> 1) & 1u) * (SUN_TILE - 1u)) * asfloat((c & 4u) ? gsZhi : gsZlo);
            lo = min(lo, p); hi = max(hi, p);
        }
        float3 middle = 0.5 * (lo + hi);
        float round_ = 0.5 * length(hi - lo) + 0.02, disc = sunDisc(asfloat(seen_.Load(380)));
        [loop] for (uint k = lane; k < many; k += SUN_TILE * SUN_TILE)
        {
            uint slot = world.Load(OFF_SUNS + 16u + k * 4u) & (SUNS - 1u), at = sunAt(slot);
            float4 plane_ = asfloat(world.Load4(at + 64u));
            float3 m = plane_.xyz, box = (float3(asint(world.Load3(at + 16u))) + 0.5) * SUN_BOX - gCam.position, t, b;
            float high = dot(middle - box, m) - plane_.w, down = dot(sun, m);
            if (!(down > 0.02) || !(high > -round_) || high - round_ > SUN_FAR * down) continue;
            
            float away = max(high, 0.0) / down, rough = asfloat(world.Load(at + 92u));
            float3 its = middle + (sun - 2.0 * down * m) * away - box;
            along(m, t, b);
            float room = round_ * (1.0 + 1.0 / down) + (disc + 12.0 * max(rough * rough, 0.0015)) * (away + round_) / down;
            float2 x = float2(dot(its, t), dot(its, b)), from = (1024.0 - float2(world.Load2(at + 32u))) / 1024.0, to = float2(world.Load2(at + 40u)) / 1024.0;
            from = (from - 0.5) * (2.0 * SUN_BOX) - room; to = (to - 0.5) * (2.0 * SUN_BOX) + room;
            if (any(x < from - 0.15) || any(x > to + 0.15)) continue;
            uint n;
            InterlockedAdd(gsSunN, 1u, n);
            if (n < SUN_ROOM) gsSuns[n] = slot;
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (!all(id.xy < gFull)) return;
    float3 light = 0.0;
    uint asked = 0u;
    if (known && gsSunN)
    {
        gSeed = hash32(index * 0x9e3779b1u + 0x6a09e667u) ^ hash32(gTick >> 10u); gDimension = 0u;
        float3 p = viewRay(id.xy) * z, n = unpackNormal(g.y), s_ = inSun(sun);
        float2 u = rnd2();
        float total = 0.0, its = 0.0;
        Thrown best = (Thrown)0, one;
        [loop] for (uint i = 0u; i < min(gsSunN, SUN_ROOM); i++)
        {
            if (!thrownBy(gsSuns[i], p, n, s_, u, one)) continue;
            float w = lum(one.light);
            total += w;
            if (rnd() * total < w) { best = one; its = w; }
        }
        
        float often = its > 0.0 ? clamp(4.0 * asfloat(world.Load(best.at + 104u)), 0.15, 1.0) : 0.0;
        [branch] if (often > 0.0 && rnd() < often)
        {
            asked = 1u;
            axes(gCam);
            Place o = place(id.xy, index, g, z);
            Pixel s = o.s;
            float3 left = dot(best.d, s.g) > 0.0 && (s.person || !intoSeen(p, best.d, s.g, SEEN_REACH)) ? thrownLeft(best, s.from, s.g, s_, !s.person) : 0.0;
            if (((hash32(index) ^ gTick) & 15u) == 0u)
            {
                uint old;
                world.InterlockedAdd(best.at + 56u, 1u, old);
                if (any(left > 0.0)) world.InterlockedAdd(best.at + 60u, 1u, old);
            }
            light = best.light * left * (total / (its * often) * INV_PI * spread(s, saturate(dot(s.n, best.d)), saturate(dot(normalize(best.d + s.back), s.back))));
            if (!all(isfinite(light))) light = 0.0;
        }
    }
    world.Store(OFF_SUNLIT + index * 4u, pack9(light * gCam.exposure));
    asked = WaveActiveSum(asked);
    uint unused;
    if (asked && WaveIsFirstLane()) world.InterlockedAdd(OFF_CNT + 36u, asked, unused);
    tellWrong();
}





[RootSignature(RS)]
[numthreads(8, 1, 1)]
void ask(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    loadLamps();
    
    uint2 part = group.x == 0u ? uint2(bounces, samples & 255u) : uint2(budget, leftOut);
    uint row = OFF_MET + id.x * 64u;
    float2 from = float2(part.x & 65535u, part.x >> 16) / 65535.0, to = float2(part.y & 65535u, part.y >> 16) / 65535.0;
    uint2 at = min(uint2(lerp(from, to, (float2(lane & 3u, lane >> 2) + 0.5) / float2(4.0, 2.0)) * float2(gFull)), gFull - 1u);
    
    if (TWO_SCENES && (hash32(gTick) >> 2) & 1u)
    {
        float bright = -1.0;
        gSeed = hash32(gTick ^ (id.x + 1u) * 0x9e3779b1u); gDimension = 0u;
        [loop] for (uint k = 0; k < 24u; k++)
        {
            uint2 a = min(uint2(lerp(from, to, (float2(lane & 3u, lane >> 2) + rnd2()) / float2(4.0, 2.0)) * float2(gFull)), gFull - 1u);
            float much = lum(unpack9(seen_.Load(OFF_SHOWN + 96u + (a.y * gFull.x + a.x) * 8u)));
            if (much > bright) { bright = much; at = a; }
        }
    }
    uint index = at.y * gFull.x + at.x, w[16];
    [unroll] for (uint c = 0; c < 16u; c++) w[c] = 0u;
    uint4 g = seen_.Load4(OFF_FG + index * 16u);
    float z = asfloat(g.x);
    w[1] = at.x | at.y << 16;
    if (TWO_SCENES && z > 0.0 && z < FAR_FADE && gFull.x * gFull.y <= PIXELS)
    {
        float3 way = viewRay(at), p = way * z, n = unpackNormal(g.y), back = -normalize(p), s = asfloat(seen_.Load3(48));
        bool sun = seen_.Load(60) != 0u;
        axes(gCam);
        Outer outer;
        unpackOuter(seen_.Load(OFF_SUN + index * 4u), outer);
        float own;
        float3 around = planeAt(index, own), o = startOf(outer, p, around, back, z), d = s;
        float far = reach, skip = sun ? (outer.found && !outer.person ? 0.002 : 0.012 + 0.001 * z) : 0.004;
        uint lamp = NO_LAMP, turn = hash32(gTick) & 3u, all_ = turn == 3u ? 0u : turn;
        bool shines = false, under = false;
        if (turn == 3u) sun = false;
        if (all_)
        {
            float most = -1.0, sum = 0.0, away;
            uint ways = all_ == 1u ? 32u : 8u, none = 0u;
            gSees = all_ == 1u ? LIGHT_SEES : MIRROR_SEES;
            [loop] for (uint k = 0; k < ways; k++)
            {
                gSeed = hash32(index * 0x9e3779b1u + k) ^ hash32(gTick >> 10u); gDimension = 0u;
                float3 to = all_ == 1u ? cosineSample(around, rnd2()) : normalize(reflect(way, n) + 0.05 * (float3(rnd2(), rnd()) - 0.5)), face;
                if (!(dot(to, around) > 0.0)) continue;
                float3 came = follow(o, to, 0.0, all_ == 1u ? 0.12 : 0.0, away, face);
                float much = lum(all_ == 1u ? came : hazed(to, away, came)) * gCam.exposure;
                gSees = all_ == 1u ? LIGHT_SEES : MIRROR_SEES;
                sum += much; none += away > 5000.0 ? 1u : 0u;
                if (much > most) { most = much; d = to; far = away; }
            }
            w[2] = asuint(sum / float(ways));
            w[5] = f32tof16(max(most, 0.0) / max(sum, 1e-20)) | none << 16;
            gSees = LIGHT_SEES;
        }
        else if (!sun)
        {
            float most = 0.0, best = 0.0;
            float3 spot = 0.0;
            uint first = NO_LAMP;
            
            float back_ = 0.02 + 0.0014 * z, deep = back_;
            float3 front = o;
            uint sides = !outer.person && thinEnough(thinAt(index)) ? 2u : 1u;
            if (sides > 1u) deep = behindThin(p, around, back_, isPlant(seen_.Load(stuffAt(index))));
            [loop] for (uint i = 0; i < gCount * sides; i++)
            {
                uint m = i / sides;
                bool other = i % sides != 0u;
                float3 l, facing_ = other ? -around : around, begin = front; float away;
                float much = lum(lampLight(m, p, other ? -n : n, l, away));
                if (much > best) { best = much; first = m | (other ? 256u : 0u); }
                if (!(much > most)) continue;
                
                [loop] for (uint k = 0u; k < 9u; k++)
                {
                    float3 there = k ? onThisLamp(m, p, (float2(uint2(k - 1u, (k - 1u) * 3u) & 7u) + 0.5) / 8.0) : lampNear(m, p);
                    if (other) begin = startBehind(p, around, back_, deep, there);
                    there -= begin;
                    float span = max(length(there), 1e-4);
                    if (!(dot(there, facing_) > 0.0) && other) continue;
                    if ((outer.person || other || !intoSeen(p, there / span, around, span - gapOf(m, there / span))) && seesLamp(begin, there / span, facing_, max(span - gapOf(m, there / span), 0.01), 0.004, !outer.person)) { most = much; lamp = m; spot = there; under = other; o = begin; break; }
                }
            }
            shines = lamp != NO_LAMP;
            if (!shines) { most = best; lamp = first == NO_LAMP ? first : first & 255u; }
            if (lamp != NO_LAMP)
            {
                float3 there = shines ? spot : lampNear(lamp, p) - o;
                d = normalize(there); far = max(length(there) - gapOf(lamp, d), 0.01);
                w[2] = asuint(most * gCam.exposure);
                w[5] = f32tof16(best * gCam.exposure) | first << 16; 
            }
        }
        if (all_ || shines)
        {
            float along = 0.0;
            [loop] for (uint i = 7u; i < 13u && along < far; i++)
            {
                RayDesc b = { o, along, d, min(far + 0.01, reach) };
                QUERY(RAY_FLAG_NONE) q;
                q.TraceRayInline(scene1, RAY_FLAG_NONE, 0xFFu, b);
                WALKS(q, 64u, solid(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics()))
                if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) break;
                along = q.CommittedRayT();
                w[i] = f32tof16(along) | (recordWord(BLOCKER(q), 0) >> 22) << 16 | (q.CommittedTriangleFrontFace() ? 1u << 29 : 0u) | 1u << 30;
                
                b.TMin = max(along - 0.0015, 0.0); b.TMax = along + 0.0015;
                [unroll] for (uint m = 0; m < 3u; m++)
                {
                    QUERY(RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH) of;
                    of.TraceRayInline(scene1, RAY_FLAG_NONE, m == 0u ? MIRROR_SEES : m == 1u ? LIGHT_SEES : LAMP_SEES, b);
                    of.Proceed();
                    if (of.CommittedStatus() == COMMITTED_TRIANGLE_HIT) w[i] |= 1u << (26u + m);
                }
                along += 0.002;
            }
            w[4] = f32tof16(outer.before) | f32tof16(outer.off) << 16;
            
            w[13] = pack9(unpackHalf4(seen_.Load2(OFF_LIGHT + index * 8u)).rgb);
            w[14] = all_ == 2u ? pack9(unpackHalf4(seen_.Load2(OFF_GLOW + index * 8u)).rgb) : seen_.Load(evenPart(index));
            w[15] = seen_.Load(OFF_SHOWN + 96u + index * 8u);
        }
        w[0] = 1u | (sun ? 2u : 0u) | (outer.found ? 4u : 0u) | (outer.person ? 8u : 0u) | (lamp != NO_LAMP ? (lampC(lamp).y & 15u) << 4 : 0u) | lamp << 8 | (under ? 1u << 16 : 0u) | (lamp != NO_LAMP ? min(uint(gapOf(lamp, d) * 100.0), 127u) << 17 | ((lampHeld(lamp) >> 16) & 15u) << 24 : 0u) | (shines ? 3u : all_) << 28;
        w[3] = f32tof16(z) | f32tof16(min(far, 60000.0)) << 16;
        w[6] = packNormal(d);
        
        if (!all_ && !shines)
        {
        uint2 t = seen_.Load2(OFF_GLASS + 256u + PIXELS * 4u + index * 8u);
        float2 near = asfloat(seen_.Load2(OFF_GLASS + 160u));
        float glass = near.x / ((near.y + 1.0) - asfloat(t.y));
        if (all(seen_.Load2(OFF_GLASS + 16u) == gFull) && (t.x & 0xffffffu) && asfloat(t.y) > 0.0 && glass > 0.0) w[4] = f32tof16(min(glass, 60000.0));
        RayDesc e = { float3(0.0, 0.0, 0.0), 0.1, way, max(z - 0.05, 0.11) };
        QUERY(RAY_FLAG_NONE) eye;
        eye.TraceRayInline(scene1, RAY_FLAG_NONE, LAMP_SEES, e);
        WALKS(eye, 64u, solid(r, eye.CandidatePrimitiveIndex(), eye.CandidateTriangleBarycentrics()))
        if (eye.CommittedStatus() == COMMITTED_TRIANGLE_HIT) { w[4] |= f32tof16(eye.CommittedRayT()) << 16; w[5] = BLOCKER(eye) / 116u; }
        }
        if (!all_ && !shines && (sun || lamp != NO_LAMP))
        {
            uint many = 0u;
            float along = skip;
            gSunRays = true;
            if (sun)
            {
                float t0 = building(o, d, skip + 0.2 / max(abs(dot(n, d)), 0.1) + 8.5, far);
                if (t0 >= 0.0) { w[7] = asuint(t0); w[8] = gBlocker / 116u | 0x40000000u; w[9] = recordWord(gBlocker, 0); many = 1u; }
            }
            [loop] for (; many < 3u && along < far; many++)
            {
                RayDesc b = { o, along, d, far };
                QUERY(RAY_FLAG_NONE) q;
                q.TraceRayInline(scene1, RAY_FLAG_NONE, sun ? 0xE5u : LAMP_SEES, b);
                WALKS(q, 64u, sun ? stopsSun(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateTriangleFrontFace(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT())
                                  : stops(r, q.CandidatePrimitiveIndex(), q.CandidateTriangleBarycentrics(), q.CandidateInstanceID(), o + d * q.CandidateTriangleRayT()))
                if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) break;
                w[7u + 3u * many] = asuint(q.CommittedRayT());
                w[8u + 3u * many] = BLOCKER(q) / 116u | (q.CommittedTriangleFrontFace() ? 0x80000000u : 0u);
                w[9u + 3u * many] = recordWord(BLOCKER(q), 0);
                along = q.CommittedRayT() + 0.003;
            }
        }
    }
    [unroll] for (uint k = 0; k < 4u; k++) world.Store4(row + k * 16u, uint4(w[4u * k], w[4u * k + 1u], w[4u * k + 2u], w[4u * k + 3u]));
}




#define LAMP_FACES 0.05
static float3 gFrom, gLampsFrom;
static bool gTells;
void cameFrom(float3 way, float3 n, float3 light) { gFrom += way * (lum(light) / max(dot(way, n), 0.15)); }
groupshared float3 gsCameFrom[16], gsLampsFrom[16];
groupshared uint gsTally[256], gsNew[4]; 





#define SPARKS (samples & 0x8000u) 
static bool gGrained, gGrainTop; 
static bool gSparked;            
static Pixel gStone, gPlain;     
static float3 gOwnSigns, gPlainSigns, gOwnLamps, gPlainLamps;
groupshared float gsLean[64];    
Pixel stoneOf(Pixel m, float3 n)
{
    float nv = dot(n, m.back);
    if (nv < 0.02) { n = normalize(n + m.back * (0.02 - nv)); nv = max(dot(n, m.back), 0.02); }
    m.n = n; m.nv = nv; m.slant = sqrt(m.alpha * m.alpha * (1.0 - nv * nv) + nv * nv);
    return m;
}

void grained(uint lane, Pixel m, float3 g, bool top, bool sparked)
{
    float2 sum = float2(0.0, 1e-6);
    int2 at = int2(lane & 7u, lane >> 3);
    [loop] for (uint k = 0u; k < 25u; k++)
    {
        int2 q = at + int2(k % 5u, k / 5u) - 2;
        float lean = all(q >= 0) && all(q < 8) ? gsLean[q.y * 8 + q.x] : -1.0;
        if (lean >= 0.0) sum += float2(lean, 1.0);
    }
    gGrained = true; gGrainTop = top; gSparked = sparked;
    gStone = stoneOf(m, m.n);
    m.alpha = sqrt(clamp(sum.x / sum.y + m.alpha * m.alpha, 1e-3, 1.0)); m.rough = sqrt(m.alpha);
    gPlain = stoneOf(m, g);
}

float shineOn(Lamp i, Pixel m, float3 l) { return saturate(dot(m.n, l)) * shine(i, m, 2.0 * m.nv * m.n - m.back); }
void lampGives(Lamp i, float3 much, Pixel s, Mirrors v, inout float3 light, inout float3 gleam, inout float3 over)
{
    float3 l; float away, cosine;
    float3 e = lampLight(i, s.p, s.n, gTells || v.free || gGrained ? LAMP_FACES : 0.0, l, away, cosine) * much;
    if (!any(e != 0.0) || !all(isfinite(e))) return;
    if (v.ahead > 0.0) e *= straightOn(v.ahead, dot(l, s.back));
    float3 soft, sharp = inside(i, v.m, v.rm, l, soft);
    if (gTells || v.free || gGrained)
    {
        float faces = max(cosine, LAMP_FACES);
        if (gTells) gLampsFrom += l * (lum(e * soft) * INV_PI / faces);
        
        if ((v.free || gGrained) && dot(s.g, l) > 0.0)
        {
            float3 unused, bare = e / faces;
            if (v.apart || (gGrained && !gGrainTop))
            {
                float3 its = bare * sharp;
                if (gGrained && !gGrainTop) { gOwnLamps += its * shineOn(i, gStone, l); gPlainLamps += its * shineOn(i, gPlain, l); }
                else gleam += its * shineOn(i, v.m, l);
            }
            if (v.free && v.two)
            {
                float3 its = bare * inside(i, v.c, v.rc, l, unused);
                if (gGrained && gGrainTop) { gOwnLamps += its * shineOn(i, gStone, l); gPlainLamps += its * shineOn(i, gPlain, l); }
                else over += its * shineOn(i, v.c, l);
            }
        }
        if (!(cosine > 0.0)) return;
        e *= cosine / faces;
    }
    float3 fell = e * soft * (INV_PI * spread(s, saturate(dot(s.n, l)), saturate(dot(normalize(l + s.back), s.back))));
    light += fell;
    if (s.hair)
    {
        
        
        float band;
        float3 all_ = e / max(cosine, 0.02), own = hairFront(strand(l, s.back, s.runs), s.sure, s.rough, s.dye, saturate(i.size / max(away, 0.05)), band);
        light += all_ * soft * own / s.dye;
        gleam += all_ * sharp * band;
        return;
    }
    if (!v.apart && (!gGrained || gGrainTop)) gleam += e * sharp * shine(i, s, v.rm);
    if (v.two && !v.free)
    {
        float3 unused, clearly = inside(i, v.c, v.rc, l, unused);
        over += e * clearly * (saturate(dot(v.c.n, l)) / max(saturate(dot(s.n, l)), 0.05) * shine(i, v.c, v.rc));
    }
}

void lampsLit(Pixel s, uint at, uint count, Mirrors w, bool front, inout float3 light, inout float3 gleam, inout float3 over)
{
    gClose = 1e-4;
    uint4 those = world.Load4(at);
    
    uint todo = 0u;
    if (front) [unroll] for (uint r = 0u; r < SEEN_N; r++) todo |= gsRecAt[r] < gCount && seenSure(gsRec[r]) > 0.0 ? 1u << r : 0u;
    todo |= ((1u << min(count, 4u)) - 1u) << SEEN_N;
    [loop] while (todo)
    {
        uint n = firstbitlow(todo), i = NO_LAMP;
        todo &= todo - 1u;
        float3 much = 0.0;
        bool known = n < SEEN_N;
        if (known) { i = gsRecAt[n]; much = seenSure(gsRec[n]); }
        else
        {
            uint t = n - SEEN_N, v = select(t & 2u, select(t & 1u, those.w, those.z), select(t & 1u, those.y, those.x));
            if (v == 0u) continue;
            i = v & 255u;
            bool seen = !lampHidden(v);
            much = seen ? lampLeft(v) : 0.0;
            
            if (v & LAMP_GLAZED) seen = rnd() < lum(much);
            if (front)
            {
                InterlockedAdd(gsTally[i], seen ? 65537u : 1u);
                uint k = recordOf(i);
                if (k < SEEN_N) much -= seenSure(gsRec[k]);
            }
            much *= lampWeight(v);
        }
        if (!any(much != 0.0)) continue;
        Lamp lamp = lampWhole(i);
        if (!(known && (lamp.clip & notFor(s.person)))) lampGives(lamp, much, s, w, light, gleam, over);
    }
    light = max(light, 0.0); gleam = max(gleam, 0.0); over = max(over, 0.0);
}


void seenTell(uint k)
{
    uint2 e = gsRec[k];
    uint i = gsRecAt[k];
    if (i >= gCount) { gsRec[k] = uint2(NO_LAMP, 0u); return; }
    uint tally = gsTally[i];
    float rays = float(tally & 65535u), got = float(tally >> 16), mean = seenMean(e), many = float(e.y & 255u), could = f16tof32(e.y >> 16);
    could = lerp(could, rays / (seenNeed(e) * (seenSettled(e) ? SETTLED_ASKS : 1.0)), 0.2);
    
    if (rays >= 3.0 && abs(got / rays - mean) > 0.4) many = min(many, 6.0);
    if (rays > 0.0) mean = (mean * many + got) / (many + rays);
    many = min(many + rays, 160.0);
    gsRec[k] = uint2((e.x & 255u) | uint(saturate(mean) * 4095.0 + 0.5) << 8, uint(many) | f32tof16(could) << 16);
}
float seenWorth(uint k) { return (gsRec[k].x & 255u) == NO_LAMP ? -1.0 : f16tof32(gsRec[k].y >> 16); }

void seenKeep(uint k, uint at)
{
    uint2 e = gsRec[k];
    uint new_ = gsNew[k & 3u];
    if (new_ != 0u)
    {
        uint i = new_ & 255u, tally = gsTally[i], to = k & 3u;
        float rays = float(tally & 65535u), least = seenWorth(to);
        [unroll] for (uint n = 1u; n < 4u; n++) { float worth = seenWorth((k & 3u) + 4u * n); if (worth < least) { least = worth; to = (k & 3u) + 4u * n; } }
        if (to == k && rays * 0.7 > least)
            e = uint2((seen_.Load(OFF_LAMP + i * LAMP_SIZE + 72u) & 255u) | uint(float(tally >> 16) / rays * 4095.0 + 0.5) << 8, min(uint(rays), 160u) | f32tof16(rays) << 16);
    }
    world.Store2(at + k * 8u, e);
}






#define EVEN_LONG 14.0
#define STRAY_LONG 8.0
bool evenFlat(float3 p, float3 at, float3 facing_) { return abs(dot(p - at, facing_)) < 0.01 + 0.004 * length(at); }
bool evenLike(float3 p, float3 n, float3 at, float3 facing_) { return dot(n, facing_) > 0.94 && evenFlat(p, at, facing_); }
groupshared float4 gsFound[64]; 
groupshared float4 gsGiven[64]; 
groupshared float3 gsAt, gsFacing;
groupshared float gsDeep, gsApart[64]; 
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void evenFind(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    uint2 mid = min(group.xy * 8u + 3u, gFull - 1u);
    uint side = gTick & 1u, i;
    if (lane == 0u)
    {
        uint2 g = seen_.Load2(OFF_FG + (mid.y * gFull.x + mid.x) * 16u);
        float z = asfloat(g.x);
        gsDeep = z > 0.0 && z < FAR_FADE ? z : 0.0; gsAt = 0.0; gsFacing = 0.0;
        float own;
        if (gsDeep > 0.0) { gsAt = viewRay(mid) * z; gsFacing = planeAt(mid.y * gFull.x + mid.x, own); }
    }
    gsFound[lane] = 0.0; gsGiven[lane] = 0.0; gsApart[lane] = 0.0;
    GroupMemoryBarrierWithGroupSync();
    if (gsDeep > 0.0 && all(id.xy < gFull))
    {
        uint index = id.y * gFull.x + id.x, own = seen_.Load(OFF_HINTED + index * 4u), given = seen_.Load(evenPart(index));
        float z = asfloat(seen_.Load(OFF_FG + index * 16u));
        if (own && given && z > 0.0 && z < FAR_FADE && evenFlat(viewRay(id.xy) * z, gsAt, gsFacing))
        {
            float3 x = unpack9(own);
            gsFound[lane] = float4(x, 1.0); gsGiven[lane] = float4(unpack9(given), lum(x) * lum(x)); gsApart[lane] = lum(gsGiven[lane].rgb) * lum(gsGiven[lane].rgb);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < 8u) [unroll] for (i = 1u; i < 8u; i++) { gsFound[lane] += gsFound[lane + 8u * i]; gsGiven[lane] += gsGiven[lane + 8u * i]; gsApart[lane] += gsApart[lane + 8u * i]; }
    GroupMemoryBarrierWithGroupSync();
    if (lane != 0u) return;
    float4 found = gsFound[0], given_ = gsGiven[0];
    float apart = gsApart[0];
    [unroll] for (i = 1u; i < 8u; i++) { found += gsFound[i]; given_ += gsGiven[i]; apart += gsApart[i]; }
    uint to = evenAt(group.xy, gFull.x, side), by_ = evenAt(group.xy, gFull.x, 2u);
    float n = found.w;
    if (n < 12.0 || !all(isfinite(found)) || !all(isfinite(given_))) { world.Store4(to, 0u); world.Store2(by_, 0u); return; }
    float3 now = found.rgb / n, have = given_.rgb / n;
    float l = lum(now), chance = sqrt(max(given_.w / n - l * l, 0.0) / n);
    
    Camera old = gOld;
    axes(old);
    float3 moved = gCam.position - old.position, p = gsAt + moved, before = 0.0;
    float deep = dot(p, gZ), all_ = 0.0, frames = 0.0, strays = 0.0;
    float2 was = (float2(dot(p, gX), -dot(p, gY)) / max(deep, 1e-4) * 0.5 + 0.5) * float2(gFull) / 8.0 - 0.5, f = frac(was);
    int2 first = int2(floor(was));
    if (deep > 0.05)
        [unroll] for (i = 0u; i < 4u; i++)
        {
            int2 q = first + int2(i & 1u, i >> 1);
            if (any(q < 0) || any(q >= int2((gFull + 7u) >> 3))) continue;
            uint4 v = seen_.Load4(evenAt(uint2(q), gFull.x, side ^ 1u));
            float many = f16tof32(v.y >> 16), z = asfloat(v.z);
            if (!(many > 0.0) || !(z > 0.0)) continue;
            float2 ndc = (float2(min(uint2(q) * 8u + 3u, gFull - 1u)) + 0.5) / float2(gFull) * 2.0 - 1.0;
            float3 there = (old.z + old.x * ndc.x - old.y * ndc.y) * z - moved;
            if (!evenLike(gsAt, gsFacing, there, unpackNormal(v.w))) continue;
            float w = ((i & 1u) ? f.x : 1.0 - f.x) * ((i >> 1) ? f.y : 1.0 - f.y) + 1e-3;
            before += float3(f16tof32(v.x & 65535u), f16tof32(v.x >> 16), f16tof32(v.y & 65535u)) * w; frames += many * w; all_ += w;
            strays += f16tof32(seen_.Load(evenStray(uint2(q), gFull.x, side ^ 1u))) * w;
        }
    if (all_ > 0.0)
    {
        float as_ = gCam.exposure / (all_ * max(old.exposure, 1e-20));
        before *= as_; strays *= as_; frames /= all_;
        
        
        
        
        float off = abs(lum(before) - l), free = 3.0 * max(chance, strays) + 0.08 * l;
        if (off > free) frames = min(frames, 2.0);
        strays = lerp(strays, min(off, free), 1.0 / STRAY_LONG);
        now = lerp(before, now, 1.0 / (frames + 1.0));
        frames = min(frames + 1.0, EVEN_LONG);
    }
    else frames = 1.0;
    uint3 h = f32tof16(min(now, 65000.0));
    world.Store4(to, uint4(h.x | h.y << 16, h.z | f32tof16(frames) << 16, asuint(gsDeep), packNormal(gsFacing)));
    
    apart = sqrt(max(apart / n - lum(have) * lum(have), 0.0));
    world.Store(evenStray(group.xy, gFull.x, side), f32tof16(min(strays, 60000.0)) | f32tof16(apart < 60000.0 ? apart : 60000.0) << 16);
    
    float3 least = 0.02 * (lum(now) + lum(have)) + 1e-9, by = clamp((now + least) / (have + least), 0.4, 2.5);
    h = f32tof16(lerp(1.0, by, saturate((frames - 1.0) / 4.0)));
    world.Store2(by_, uint2(h.x | h.y << 16, h.z | (frames > 1.0 ? 0x3c000000u : 0u)));
}

groupshared float4 gsBy[9]; 
groupshared float3 gsTile[9]; 
groupshared float3 gsTurned[9];
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void even(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    if (lane < 9u)
    {
        int2 q = int2(group.xy) + int2(lane % 3u, lane / 3u) - 1;
        gsBy[lane] = 0.0; gsTile[lane] = 0.0; gsTurned[lane] = 0.0;
        if (all(q >= 0) && all(q < int2((gFull + 7u) >> 3)))
        {
            uint2 by = seen_.Load2(evenAt(uint2(q), gFull.x, 2u));
            if (by.y >> 16)
            {
                uint2 v = seen_.Load2(evenAt(uint2(q), gFull.x, gTick & 1u) + 8u);
                gsBy[lane] = float4(f16tof32(by.x & 65535u), f16tof32(by.x >> 16), f16tof32(by.y & 65535u), 1.0);
                gsTile[lane] = viewRay(min(uint2(q) * 8u + 3u, gFull - 1u)) * asfloat(v.x); gsTurned[lane] = unpackNormal(v.y);
            }
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (any(id.xy >= gFull) || gsBy[4].w == 0.0) return;
    uint index = id.y * gFull.x + id.x;
    uint3 given = seen_.Load3(evenPart(index));
    if (!given.x || !evenFlat(viewRay(id.xy) * depthAt(int2(id.xy)), gsTile[4], gsTurned[4])) return;
    float3 part = unpack9(given.z) * asfloat(given.y);
    float2 at = (float2(id.xy & 7u) - 3.0) / 8.0;
    int2 step_ = int2(at.x < 0.0 ? -1 : 1, at.y < 0.0 ? -1 : 1);
    at = abs(at);
    float3 by = 0.0; float all_ = 0.0;
    [unroll] for (uint j = 0; j < 4u; j++)
    {
        uint t = uint(4 + ((j & 1u) ? step_.x : 0) + ((j >> 1) ? 3 * step_.y : 0));
        if (gsBy[t].w == 0.0 || (t != 4u && !evenLike(gsTile[t], gsTurned[t], gsTile[4], gsTurned[4]))) continue;
        float w = ((j & 1u) ? at.x : 1.0 - at.x) * ((j >> 1) ? at.y : 1.0 - at.y);
        by += gsBy[t].rgb * w; all_ += w;
    }
    float4 light = unpackHalf4(seen_.Load2(OFF_LIGHT + index * 8u));
    if (light.w > 0.5 || !(all_ > 0.0)) return;
    light.rgb = max(light.rgb + part * (by / all_ - 1.0), 0.0);
    if (all(isfinite(light.rgb))) world.Store2(OFF_LIGHT + index * 8u, packHalf4(light.rgb, light.w));
}





#define GLITTER_N 4u      
#define GLITTER_FAR 10.0  
#define GLITTER_APART 4.0 


struct Asks { uint4 low, high; float4 one, two; float left; bool4 lowLit, highLit; };
Asks asksOf(uint2 pixel)
{
    Asks a;
    uint at = nearbyAt(pixel >> 3) + 32u;
    a.low = world.Load4(at); a.high = world.Load4(at + 16u);
    a.one = float4((a.low >> 12) & 16383u) / 32768.0; a.two = float4((a.high >> 12) & 16383u) / 32768.0;
    a.left = 1.0 - dot(a.one, 1.0) - dot(a.two, 1.0);
    a.lowLit = false; a.highLit = false;
    return a;
}

bool isLit(Asks a, uint4 v)
{
    uint spot = (v.w >> 16) & (SPOTS - 1u);
    return (v.w & GLITTER_MET) && (any(and(a.lowLit, (a.low & (SPOTS - 1u)) == spot)) || any(and(a.highLit, (a.high & (SPOTS - 1u)) == spot)));
}

float asked(Asks a, uint4 v)
{
    if (!(v.w & GLITTER_SPOT)) return 0.0;
    uint spot = (v.w >> 16) & (SPOTS - 1u);
    return (dot(a.one, float4((a.low & (SPOTS - 1u)) == spot)) + dot(a.two, float4((a.high & (SPOTS - 1u)) == spot))) * exp2(float(v.z >> 16) / 1900.0 - 4.0);
}
float3 glitterWay(uint4 v) { return unpackNormal((v.x & 4095u) << 4 | 8u | ((v.x >> 12) & 4095u) << 20 | 0x80000u); }
int2 glitterBeside(uint2 at, uint i, float turned, float off)
{
    float2 way;
    sincos(6.28318530718 * turned + 2.39996323 * float(i + 1u), way.y, way.x);
    return int2(at) + int2(round(way * (off * sqrt((float(i) + 0.5) / float(GLITTER_N)))));
}

int2 glitterFrom(uint2 at, uint i, float turned, float off, uint own)
{
    int2 q = glitterBeside(at, i, turned, off);
    if (!(own & GLITTER_TURN)) return q;
    if (i == 0u && !(own & GLITTER_IS)) q = int2(at);
    return turnsAt(uint2(q)) ? q : int2(q.x ^ 1, q.y);
}
void glitter(uint2 at, uint index, Asks mine, uint4 own, float chance, Lobe lobe, Pixel s, Pixel by, inout float3 light)
{
    float sent = own.w & GLITTER_IS ? 1.0 : 0.0; 
    float turned = float(hash32(index ^ 0x3c6ef372u) >> 8) * 0x1p-24 + float(gTick & 1023u) * 0.6180339887, off = GLITTER_FAR * float(gFull.y) / 720.0;
    uint good = 0u, i, has[GLITTER_N];
    float deep[GLITTER_N];
    [unroll] for (i = 0u; i < GLITTER_N; i++)
    {
        int2 q = glitterFrom(at, i, turned, off, own.w);
        uint which = uint(q.y) * gFull.x + uint(q.x);
        deep[i] = asfloat(seen_.Load(OFF_FG + which * 16u)); has[i] = select(or(any(q < 0), any(q >= int2(gFull))), 0u, seen_.Load(glitterAt(which) + 12u));
    }
    [unroll] for (i = 0u; i < GLITTER_N; i++)
    {
        int2 q = glitterFrom(at, i, turned, off, own.w);
        good |= and(and(deep[i] > 0.0, abs(dot(viewRay(uint2(q)) * deep[i] - s.p, s.g)) <= 0.02 + 0.01 * s.z), (has[i] & GLITTER_IS) != 0u) ? 1u << i : 0u;
    }
    float many = float(countbits(good));
    
    float dist = f16tof32(own.z & 65535u), far = 0.0, counted = 0.0;
    float3 end = glitterWay(own), sum = 0.0, brings = 0.0;
    if (isLit(mine, own)) chance = 0.0;
    if (chance > 0.0)
    {
        brings = unpack9(own.y) * (shadowing(by, end) * lobeChance(lobe, end));
        if (dist <= 5000.0) { end = s.p + end * dist; far = dist * dist; }
        if (!good) sum = brings / chance;
    }
    [loop] while (good)
    {
        i = firstbitlow(good);
        good &= good - 1u;
        int2 q = glitterFrom(at, i, turned, off, own.w);
        float3 from = viewRay(uint2(q)) * depthOf(q), apart = from - s.p;
        uint4 v = seen_.Load4(glitterAt(uint(q.y) * gFull.x + uint(q.x)));
        Asks its = asksOf(uint2(q));
        float3 n = endFace(v.w & 65535u), back = -normalize(from);
        float alpha = max(mirrorSpread(float(v.x >> 24) / 255.0), LOBE_LEAST), a2 = alpha * alpha, nv = max(dot(n, back), 0.02), near_ = GLITTER_APART * GLITTER_APART * dot(apart, apart);
        its.left *= INV_PI * a2 * 0.5 / (nv + sqrt(a2 * (1.0 - nv * nv) + nv * nv));
        
        if (chance > 0.0)
        {
            float theirs = 0.0;
            if (!(far > 0.0) || near_ < far)
            {
                float3 d = end;
                float turn = 1.0;
                if (far > 0.0) { d -= from; float d2 = max(dot(d, d), 1e-8); d *= rsqrt(d2); turn = far / d2; }
                if (dot(d, n) > 0.0)
                {
                    float c = dot(n, normalize(d + back)), e = c * c * (a2 - 1.0) + 1.0;
                    theirs = asked(its, own) + its.left * turn / max(e * e, 1e-12);
                }
            }
            counted += 1.0 / (many * theirs + chance);
        }
        
        float long_ = f16tof32(v.z & 65535u);
        if (!v.y || !(long_ > 0.0) || isLit(mine, v)) continue;
        float3 to = glitterWay(v), d = to;
        if (!(dot(to, n) > 0.0)) continue;
        float turn = 1.0;
        if (long_ <= 5000.0)
        {
            d = from + to * long_ - s.p;
            float d2 = max(dot(d, d), 1e-8);
            if (near_ >= d2 && sent > 0.0) continue; 
            d *= rsqrt(d2); turn = d2 / (long_ * long_);
        }
        if (!(dot(d, by.n) > 0.0)) continue;
        float c = dot(n, normalize(to + back)), e = c * c * (a2 - 1.0) + 1.0, here = lobeChance(lobe, d);
        
        float all1 = many * (asked(its, v) + its.left / max(e * e, 1e-12)) * turn;
        if (sent > 0.0) all1 += asked(mine, v) * turn + mine.left * here; else all1 = max(all1, 0.1 * mine.left * here);
        if (all1 > 0.0) sum += unpack9(v.y) * (shadowing(by, d) * here / all1);
    }
    if (many > 0.0) sum += brings * (counted / many);
    if (all(isfinite(sum))) light = sum / gCam.exposure;
}



















#define FLUX_SURE 12.0 
#define FLUX_FINDS 6.0 
#define FLUX_LONG 12.0 
#define FLUX_LEAST 0.5 
#define FLUX_SPREAD 0.3 
groupshared float4 gsFlux[9u * TILE_SHOWN]; 
groupshared float2 gsFluxFrom;              
groupshared int2 gsFluxFirst;
groupshared float gsFluxAs;                 
groupshared uint gsFluxMet[TILE_SHOWN];     
groupshared uint2 gsFluxIs[TILE_SHOWN];     
groupshared float4 gsFluxTurn[TILE_SHOWN];  
groupshared float3 gsGave[64];              
groupshared uint gsGaveFrom[64];            
groupshared float4 gsFluxGuess[TILE_SHOWN]; 
groupshared float gsFluxAll[TILE_SHOWN];    

float fluxWays(uint v) { return v ? exp2((float(v) - 96.0) / 16.0) : 0.0; }
uint fluxCode(float ways, float chance) { return ways > 0.0 ? uint(clamp(log2(ways) * 16.0 + 96.0 + chance, 1.0, 255.0)) : 0u; }
uint fluxId(uint i) { return shownWhich(gsShown[i]) | ((gsShownIs[i].w >> 24) & 7u) << 12; }

void fluxFirst(uint2 tile, uint lane)
{
    gsFlux[lane] = 0.0; gsGave[lane] = 0.0; gsGaveFrom[lane] = 0u;
    if (lane >= TILE_SHOWN) return;
    gsFlux[64u + lane] = 0.0;
    uint v = seen_.Load(nearbyAt(tile) + 32u + lane * 4u);
    shownLoad(lane, v);
    uint4 head = seen_.Load4(spotAt(shownWhich(v)));
    gsFluxMet[lane] = head.y; gsFluxTurn[lane] = 0.0;
    
    
    uint born = seen_.Load(spotAt(shownWhich(v)) + 60u);
    gsFluxIs[lane] = shownChance(v) > 0.0 ? uint2(fluxId(lane), born >> 15 ? born & 0x7fffu : 0x80000000u) : NO_SPOT;
    [branch] if (head.w & 8u)
    {
        float3 hue = spotHue(seen_.Load(spotAt(shownWhich(v)) + 92u));
        hue.z = saturate(1.0 - hue.x - hue.y);
        gsFluxTurn[lane] = float4(hue * (f16tof32(head.w >> 16) / max(felt(hue), 1e-3)), 1.0);
    }
    gsFluxGuess[lane] = 0.0; gsFluxAll[lane] = 0.0;
    [branch] if (gsFluxIs[lane].x != NO_SPOT)
    {
        float3 hue = spotHue(seen_.Load(spotAt(shownWhich(v)) + 92u));
        float2 all_ = asfloat(seen_.Load2(OFF_POOL + shownWhich(v) * 16u));
        gsFluxAll[lane] = hue.z * gLevel;
        hue.z = saturate(1.0 - hue.x - hue.y);
        
        if (gTick - head.y <= 4u && all_.y >= FLUX_SURE) gsFluxGuess[lane] = float4(hue * (all_.x * gsFluxAll[lane] / max(felt(hue), 1e-3)), clamp(FLUX_FINDS / max(all_.x, 1e-3), FLUX_SURE, 10.0 * FLUX_SURE));
    }
    if (lane != 0u) return;
    uint2 mid = min(tile * 8u + 4u, gFull - 1u);
    float z = depthOf(int2(mid)), deep;
    Camera old;
    float3 moved;
    float2 at;
    gsFluxFrom = -1.0; gsFluxFirst = 0; gsFluxAs = 0.0;
    if (!(z > 0.0) || z >= FAR_FADE || !wasAt(viewRay(mid) * z, old, moved, at, deep)) return;
    
    float2 was = float2(tile) + (at * float2(gFull) - (float2(mid) + 0.5)) / 8.0;
    gsFluxFirst = int2(floor(was - 0.4375));
    gsFluxFrom = was - float2(gsFluxFirst); gsFluxAs = gCam.exposure / old.exposure;
}

void fluxLast(uint lane)
{
    if (lane >= 36u || !(shownShare() > 0.0)) return;
    
    uint also[TILE_SHOWN], j;
    [loop] for (uint a = 0u; a < TILE_SHOWN; a++)
    {
        also[a] = gsFluxIs[a].y;
        [loop] for (j = 0u; j < TILE_SHOWN; j++)
        {
            if (j == a || !(gsFluxIs[j].x == gsFluxIs[a].y || gsFluxIs[j].y == gsFluxIs[a].x)) continue;
            also[a] = gsFluxMet[j] > gsFluxMet[a] ? NO_SPOT : gsFluxIs[j].x;
            if (also[a] == NO_SPOT) break;
        }
    }
    if (lane < TILE_SHOWN && also[lane] == NO_SPOT) { gsFluxGuess[lane] = 0.0; gsFluxAll[lane] = 0.0; }
    if (!(gsFluxFrom.x >= 0.0)) return;
    [unroll] for (uint two = 0u; two < 2u; two++)
    {
        uint k = lane * 2u + two, t = k / TILE_SHOWN;
        int2 q = gsFluxFirst + int2(t % 3u, t / 3u);
        if (any(q < 0) || any(q >= int2((gFull + 7u) >> 3))) continue;
        uint2 v = seen_.Load2(fluxAt(uint2(q), gFull.x, (gTick & 1u) ^ 1u) + (k % TILE_SHOWN) * 8u);
        if (!v.x || (v.x >> 23) != ((gTick - 1u) & 255u) + 1u) continue;
        [loop] for (uint i = 0u; i < TILE_SHOWN; i++)
            if (also[i] != NO_SPOT && (gsFluxIs[i].x == (v.x & 0x7fffu) || also[i] == (v.x & 0x7fffu)))
            {
                
                float4 its = float4(unpack9(v.y) * gsFluxAs, fluxWays((v.x >> 15) & 255u)), turn = gsFluxTurn[i];
                gsFlux[t * TILE_SHOWN + i] = turn.w > 0.0 ? float4(turn.rgb * felt(its.rgb), min(its.w, 1.5 * FLUX_SURE)) : its;
            }
    }
}

float4 fluxThere(uint i, float3 x, float3 y)
{
    float4 sum = 0.0;
    float turns = 0.0;
    [unroll] for (uint t = 0u; t < 9u; t++)
    {
        float4 v = gsFlux[t * TILE_SHOWN + i];
        float w = x[t % 3u] * y[t / 3u];
        turns += w * v.w; sum += float4(v.rgb, 1.0) * (w * v.w);
    }
    return sum.w > 0.0 ? float4(sum.rgb / sum.w, turns) : 0.0;
}
float3 fluxBeside(float x) { return max(1.0 - abs(float3(0.0, 1.0, 2.0) - x), 0.0); }

float4 fluxHere(uint i, float2 at)
{
    uint2 b = uint2(at);
    float2 f = at - float2(b);
    uint k = (b.y * 3u + b.x) * TILE_SHOWN + i;
    float4 v0 = gsFlux[k], v1 = gsFlux[k + TILE_SHOWN], v2 = gsFlux[k + 3u * TILE_SHOWN], v3 = gsFlux[k + 4u * TILE_SHOWN];
    float4 w = float4((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y) * float4(v0.w, v1.w, v2.w, v3.w);
    float all_ = dot(w, 1.0);
    return all_ > 0.0 ? float4((v0.rgb * w.x + v1.rgb * w.y + v2.rgb * w.z + v3.rgb * w.w) / all_, all_) : 0.0;
}

float sends(Pixel m, float a2, float3 l, float wide)
{
    float nl = dot(l, m.n);
    if (!(nl > 0.0)) return 0.0;
    float wider = a2 + 0.125 * min(wide * INV_PI, 1.0), c = dot(m.n, normalize(l + m.back)), e = c * c * (wider - 1.0) + 1.0, o2 = m.alpha * m.alpha;
    float gives = INV_PI * wider / max(e * e, 1e-12) * 0.5 / (m.nv + sqrt(wider + (1.0 - wider) * m.nv * m.nv));
    nl = max(nl, 1e-4);
    return min(gives * wide, 1.0) * smithLeft(nl, sqrt(o2 * (1.0 - nl * nl) + nl * nl), m.nv, m.slant);
}


void glints(uint2 in_, uint lane, Lobe lobe, float3 p, float3 g, uint4 own, float chance, inout Asks mine)
{
    float2 at = gsFluxFrom + (float2(in_) - 3.5) / 8.0;
    float3 brought = unpack9(own.y);
    float a2 = lobe.alpha * lobe.alpha;
    float met_ = 1.0;
    uint above = 0u, from = 0u, lit = 0u, met = own.w & GLITTER_MET ? (own.w >> 16) & (SPOTS - 1u) : 0xffffffffu;
    [loop] for (uint i = 0u; i < TILE_SHOWN; i++)
    {
        float asks = shownChance(gsShown[i]);
        if (!(asks > 0.0)) continue;
        Spot s = shownSpot(i, p);
        float3 v = ballOf(s, s.to);
        float v2 = dot(v, v), d2 = dot(s.to, s.to), k2 = v2 / d2;
        if (!(v2 > SPOT_OUT) || !isfinite(v2) || !(dot(s.to, g) > 0.0)) continue;
        
        float wide = min(6.28318530718 * ballCone(v2) * k2 * sqrt(k2) / (s.i.x * s.i.y * s.i.z), 6.28318530718);
        above |= 1u << i;
        if (shownWhich(gsShown[i]) == met) { from = i + 1u; chance = max(chance, 0.25 * asks / wide); met_ = wide; }
        if (a2 < FLUX_LEAST * INV_PI * wide) continue;
        float4 flux = gsFluxFrom.x >= 0.0 ? fluxHere(i, at) : 0.0, guess = gsFluxGuess[i];
        if (guess.w > 0.0) flux.rgb = lerp(flux.rgb, guess.rgb, 1.0 / (1.0 + sq(flux.w / guess.w)));
        else if (!(flux.w >= FLUX_SURE)) continue;
        lit |= 1u << i;
        float3 l = s.to * rsqrt(d2);
        gOwnSigns += flux.rgb * sends(gStone, a2, l, wide);
        gPlainSigns += flux.rgb * sends(gPlain, gPlain.alpha * gPlain.alpha, l, wide);
    }
    gsGave[lane] = from && chance > 0.0 ? brought / (chance * met_) : 0.0;
    gsGaveFrom[lane] = own.w & GLITTER_IS ? above << 16 | from : 0u; 
    mine.lowLit = (lit & uint4(1u, 2u, 4u, 8u)) != 0u; mine.highLit = (lit & uint4(16u, 32u, 64u, 128u)) != 0u;
    gOwnSigns = all(isfinite(gOwnSigns)) ? gOwnSigns / gCam.exposure : 0.0; gPlainSigns = all(isfinite(gPlainSigns)) ? gPlainSigns / gCam.exposure : 0.0;
}

void fluxTold(uint2 tile, uint i)
{
    float3 gave = 0.0;
    float ways = 0.0;
    [loop] for (uint k = 0u; k < 64u; k++)
    {
        if (gsGaveFrom[k] & 0x10000u << i) ways += 1.0;
        if ((gsGaveFrom[k] & 0xffffu) == i + 1u) gave += gsGave[k];
    }
    float3 x = fluxBeside(gsFluxFrom.x), y = fluxBeside(gsFluxFrom.y);
    float2 d = gsFluxFrom - 1.0;
    x = lerp(x, max(float3(0.5 * sq(0.5 - d.x), 0.75 - d.x * d.x, 0.5 * sq(0.5 + d.x)), 0.0), FLUX_SPREAD); y = lerp(y, max(float3(0.5 * sq(0.5 - d.y), 0.75 - d.y * d.y, 0.5 * sq(0.5 + d.y)), 0.0), FLUX_SPREAD);
    float4 had = gsFluxFrom.x >= 0.0 ? fluxThere(i, x, y) : 0.0;
    
    float asks = shownChance(gsShown[i]), new_ = ways * asks, turns = had.w * (1.0 - 0.5 / clamp(0.5 / max(asfloat(seen_.Load(992)), 1e-3), 2.0, FLUX_LONG));
    if (gTick - gsFluxMet[i] > 4u) turns = min(turns, new_);
    [branch] if (new_ > 0.0 && gsFluxAll[i] > 0.0)
    {
        uint dice = hash32((tile.x << 16 | tile.y) ^ hash32(gTick * 16u + i)), old;
        float2 its = min(float2(felt(gave) / gsFluxAll[i], ways) * asks, 64.0) * 4096.0 + float2(dice & 65535u, dice >> 16) / 65536.0;
        world.InterlockedAdd(OFF_POOL + shownWhich(gsShown[i]) * 16u + 8u, uint(its.x), old);
        world.InterlockedAdd(OFF_POOL + shownWhich(gsShown[i]) * 16u + 12u, uint(its.y), old);
    }
    float3 now = (had.rgb * turns + gave * asks) / max(turns + new_, 1e-9);
    turns += new_;
    bool good = asks > 0.0 && turns > 0.0 && all(isfinite(now));
    world.Store2(fluxAt(tile, gFull.x, gTick & 1u) + i * 8u, good ? uint2(fluxId(i) | fluxCode(turns, float(hash32((tile.x << 16 | tile.y) ^ hash32(gTick * 8u + i)) >> 8) * 0x1p-24) << 15 | ((gTick & 255u) + 1u) << 23, pack9(now)) : 0u);
}
[RootSignature(RS)]
[numthreads(8, 8, 1)]
void mix(uint3 id : SV_DispatchThreadID, uint lane : SV_GroupIndex, uint3 group : SV_GroupID)
{
    header();
    if (any(group.xy * 8u >= gFull) || gFull.x * gFull.y > PIXELS) return;
    if (lane < 4u) gsSum[lane] = 0u;
    loadLamps();
    gFrom = 0.0; gLampsFrom = 0.0; gTells = ((id.x + 2u * id.y + gTick) & 3u) == 0u;
    if (lane == 0u) { gsMirrored = 0u; gsPeople = 0u; }
    if (lane < 4u) gsNew[lane] = 0u;
    if (lane < SEEN_N)
    {
        gsRec[lane] = seen_.Load2(seenAt(group.xy, gFull.x, gTick & 1u) + lane * 8u);
        uint number = gsRec[lane].x & 255u;
        gsRecAt[lane] = number != NO_LAMP ? min(seen_.Load(OFF_SLOT + number * 4u), 0xffffu) : 0xffffu;
    }
    [unroll] for (uint blank = 0; blank < 4u; blank++) gsTally[lane + 64u * blank] = 0u;
    fluxFirst(group.xy, lane);
    uint index = id.y * gFull.x + id.x, side = gTick & 1u, own = select(all(id.xy < gFull), index, 0u), glitters = seen_.Load(glitterAt(own) + 12u);
    float drawn, lean = max(dot(endFace(glitters & 65535u), planeAt(own, drawn)), 0.4);
    gsLean[lane] = all(id.xy < gFull) && (glitters & (GLITTER_IS | GLITTER_TURN)) ? 1.0 / (lean * lean) - 1.0 : -1.0;
    GroupMemoryBarrierWithGroupSync();
    if (GLINTS) fluxLast(lane);
    GroupMemoryBarrierWithGroupSync();
    if (all(group.xy == 0u) && lane == 0u) world.Store3(OFF_SEEN + 16u * (gTick & 1u), uint3(gTick, gFull));
    
    uint at = choiceAt(own);
    uint4 g = seen_.Load4(OFF_FG + own * 16u), c = world.Load4(at);
    uint2 glow_ = seen_.Load2(OFF_GLOW + own * 8u), held_ = seen_.Load2(heldAt(own, side));
    uint thru_ = seen_.Load(OFF_THRU + own * 4u), sunlit_ = seen_.Load(OFF_SUNLIT + own * 4u), suns_ = world.Load(OFF_SUNS + 4u);
    float z = select(all(id.xy < gFull), asfloat(g.x), 0.0), away = 0.0;
    bool known = z > 0.0 && z < FAR_FADE;
    Place o = (Place)0;
    float3 lit = 0, gleam = 0, coat_ = 0, lampLit = 0, lampSpots = 0, lampBack = 0, coatSpots = 0, open = 0, given = 0;
    uint bounced = 0u, all_ = 0u;
    gGrained = false; gGrainTop = false; gSparked = false; gStone = (Pixel)0; gPlain = (Pixel)0;
    gOwnSigns = 0.0; gPlainSigns = 0.0; gOwnLamps = 0.0; gPlainLamps = 0.0;
    float shade_ = 1.0, wide = 1.0, top = CLAMP_MAX * gLevel / max(gCam.exposure, 1e-20);
    if (known)
    {
        o = place(id.xy, index, g, z);
        Pixel s = o.s;
        gSeed = hash32(index + 0x35b1c0e7u) ^ hash32(gTick >> 10u);
        gDimension = 0u;
        float4 mirror = unpackHalf4(glow_);
        away = mirror.w;
        uint n = slots();
        if (o.keep)
        {
            if ((c.w & (CHOICE_LOOK | CHOICE_OPEN)) == CHOICE_LOOK)
            {
                
                
                
                if (c.w & CHOICE_LOST)
                {
                    world.Store(pathAt(index, side) + 12u, 0u);
                    lit = unpackHalf4(held_).rgb / gCam.exposure;
                    gleam = mirror.rgb / gCam.exposure;
                    cameFrom(s.n, s.n, lit);
                }
            }
            else if (c.w & CHOICE_WAY)
            {
                float lobe;
                float2 part = counts(s, unpackNormal(c.x), o.one, lobe);
                float3 had = unpack9(c.z) / gCam.exposure;
                lit = bounded(had * part.x, 2.0 * top);
                cameFrom(unpackNormal(c.x), s.n, lit);
                gleam = bounded(had * part.y, 4.0 * top);
            }
        }
        else
        {
            lit = unpackHalf4(held_).rgb / gCam.exposure;
            cameFrom(s.n, s.n, lit);
        }
        if (!o.keep || !o.one) gleam = mirror.rgb / gCam.exposure;
        coat_ = unpack9(thru_) / gCam.exposure;
        [branch] if (GLITTER && (glitters & (GLITTER_IS | GLITTER_TURN)))
        {
            Pixel by = o.m;
            float3 its = gleam;
            if (o.coatRay) { by = o.c; its = coat_; }
            uint4 own_ = seen_.Load4(glitterAt(index));
            Lobe lobe = lobeOf(by);
            Asks mine = asksOf(id.xy);
            float3 end = glitterWay(own_);
            float chance = own_.y && (own_.z & 65535u) && dot(end, by.n) > 0.0 ? asked(mine, own_) + mine.left * lobeChance(lobe, end) : 0.0;
            
            grained(lane, by, s.g, o.coatRay, SPARKS && !s.person && o.coat == o.coatRay && !o.swapped);
            if (GLINTS && mine.left < 1.0) glints(id.xy & 7u, lane, lobe, s.p, s.g, own_, chance, mine);
            glitter(id.xy, index, mine, own_, chance, lobe, s, by, its);
            if (o.coatRay) coat_ = its; else gleam = its;
            
            if (o.waits) away = f16tof32(seen_.Load(OFF_GLOW + (id.y * gFull.x + (id.x ^ 1u)) * 8u + 4u) >> 16);
        }
        
        if (!s.person && all(isfinite(lit))) all_ = bounced = max(pack9(lit * gCam.exposure), 1u);
        
        uint here = (seen_.Load(endAt(index, side)) >> 17) - 1u;
        float3 back; float face, left_;
        bool cut_ = here != NO_HINT && cutKnown(here, back, face, left_);
        float after = 0.0; 
        [branch] if (cut_)
        {
            
            
            float all1 = lum(back), its = left_ > 0.0 ? min(1.0, left_ / max(all1, 1e-20)) : 0.0;
            float3 for_ = left_ > 0.0 ? back * (its / left_) : 0.0;
            given = for_ * lum(lit); lit += given; after = 1.0 - its;
            if (o.one) gleam += for_ * lum(gleam);
            if (bounced && all(isfinite(lit))) all_ = pack9(lit * gCam.exposure);
        }
        [branch] if (cut_ && after > 0.001)
        {
            
            
            Cut c = cutOf(here);
            float falls = cutFalls(c, s.n), one_ = length(c.lean), lobe;
            back *= after;
            float3 on = back * min(falls / face, 5.0), from_ = one_ > 0.02 ? c.lean / one_ : s.n;
            lit += on; given += on; cameFrom(dot(from_, s.n) > 0.05 ? from_ : s.n, s.n, on);
            
            if (o.one) gleam += lerp(on * whole(s.rough, s.nv), back * (PI * min(falls / cutFaces(c, s.n), 1.0) / max(face, 0.1) * counts(s, from_, true, lobe).y), smoothstep(0.85, 0.97, one_));
        }
        shade_ = opened(int2(id.xy), s.n, wide, open);
        shade_ = pow(max(shade_, 0.02), s.person ? NARROW_SKIN : NARROW);
        float3 ahead = 0.0;
        [loop] for (uint k = 0; k < (o.thin > 0.0 ? 2u : 1u); k++)
        {
            float3 lights = 0, spots = 0;
            if (k == 1u) { s.n = -s.n; gGrained = false; }
            lampsLit(s, lampsAt(index) + k * n * 4u, o.thin > 0.0 ? n : min(2u * n, 4u), mirrorsOf(o, s, k == 1u), k == 0u, lights, spots, coatSpots);
            if (k == 0u && TINTED && suns_) lights += unpack9(sunlit_) / gCam.exposure;
            if (k == 0u) { lampLit = bounded(lights, 8.0 * top); lampSpots = bounded(spots, 32.0 * top); }
            else lampBack = bounded(lights, 8.0 * top);
            if (k == 0u) ahead = gLampsFrom;
        }
        gLampsFrom = ahead; 
        
        gOwnLamps = bounded(max(gOwnLamps, 0.0), 32.0 * top); gPlainLamps = bounded(max(gPlainLamps, 0.0), 32.0 * top);
        float3 signs_ = gSparked ? gPlainSigns : gOwnSigns, lamps_ = gSparked ? gPlainLamps : gOwnLamps;
        if (o.coatRay) { coat_ += signs_; coatSpots += lamps_; } else { gleam += signs_; lampSpots += lamps_; }
        uint part_ = partOf(id.xy);
        if (part_)
        {
            uint shared_ = told32((toldOf(o.coatRay ? coat_ : o.one || s.person ? 0.0 : gleam)).xxxx).x;
            if (WaveIsFirstLane()) world.InterlockedAdd(part_ + 76u, shared_);
            float all1 = toldOf(lit), back1 = toldOf(given);
            uint4 shone = told32(float4(toldOf(lampSpots + (o.coatRay ? coatSpots : 0.0)), all1 - back1, back1, toldOf(lampLit)));
            uint left = told32((all1 * shade_).xxxx).x;
            if (WaveIsFirstLane())
            {
                world.InterlockedAdd(part_ + 28u, shone.x); world.InterlockedAdd(part_ + 44u, shone.y); world.InterlockedAdd(part_ + 48u, shone.z);
                world.InterlockedAdd(part_ + 52u, shone.w); world.InterlockedAdd(part_ + 56u, left);
            }
        }
        if (o.s.person)
        {
            InterlockedAdd(gsMirrored, uint(min(lum(gleam) * gCam.exposure / gLevel, 1000.0) * 256.0));
            InterlockedAdd(gsPeople, 1u);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    
    
    if (gTells)
    {
        gsCameFrom[lane >> 2] = clamp(gFrom * (gCam.exposure / gLevel), -64.0, 64.0);
        gsLampsFrom[lane >> 2] = clamp(gLampsFrom * (gCam.exposure / gLevel), -4096.0, 4096.0);
    }
    float3 signs2_[2] = { gOwnSigns, gPlainSigns }, lamps2_[2] = { gOwnLamps, gPlainLamps };
    if (all(id.xy < gFull)) together(index, o, known, lit, gleam, coat_, away, lampLit, lampSpots, lampBack, coatSpots, open, shade_, wide, top, gSparked, signs2_, lamps2_);
    [unroll] for (uint m = 0; m < 4u; m++)
    {
        uint i = lane + 64u * m;
        if (i < gCount && (gsTally[i] & 65535u) && recordOf(i) == SEEN_N) InterlockedMax(gsNew[i & 3u], (gsTally[i] & 65535u) << 8 | i);
    }
    
    if (all(id.xy < gFull)) { world.Store3(evenPart(index), uint3(bounced, asuint(shade_), all_)); world.Store2(sparksAt(index), gSparks); }
    GroupMemoryBarrierWithGroupSync();
    if (lane < SEEN_N) seenTell(lane);
    if (GLINTS && lane < TILE_SHOWN) fluxTold(group.xy, lane);
    if (lane == 0u)
    {
        weighLevel();
        if (all(group.xy == 0u)) world.Store(OFF_RISE, asuint(seen_.Load(60) ? lum(asfloat(seen_.Load3(64))) * gCam.exposure * INV_PI : 0.0));
        uint tile = OFF_RISE + 16u + (group.y * ((gFull.x + 7u) >> 3) + group.x) * 16u;
        [unroll] for (uint two = 0u; two < 2u; two++)
        {
            float3 now = 0.0;
            [unroll] for (uint k = 0; k < 16u; k++) now += (two ? gsCameFrom[k] : gsLampsFrom[k]) / 16.0;
            float4 was = unpackHalf4(world.Load2(tile + two * 8u));
            if (was.w == 1.0 && all(isfinite(was.rgb))) now = lerp(was.rgb, now, 0.15);
            uint3 h = f32tof16(now); 
            world.Store2(tile + two * 8u, uint2(h.x | h.y << 16, h.z | 0x3c000000u));
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (lane < SEEN_N) seenKeep(lane, seenAt(group.xy, gFull.x, gTick & 1u));
}
