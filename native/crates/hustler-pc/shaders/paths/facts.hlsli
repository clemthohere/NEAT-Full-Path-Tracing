// NEAT by clemthohere - https://github.com/clemthohere/NEAT-Xbox-compatibility-layer
// Copyright (C) 2026 clemthohere. GPL-3.0-or-later, with the attribution term in NOTICE.md (GPLv3 section 7b). Keep this notice.
// What is the same for all pixels of a frame: its cameras, the sun, the sizes, the numbers of the title's tables. A program that reads them out of
// "world" waits for the card's memory, keeps them for each pixel by itself, and asks again behind each word it writes, for that might have been one of
// them: up to three hundred times. As constants they cost it nothing: the card has them at hand for all pixels at once.
// So "tellFacts" (trace.hlsl) copies them into a buffer of their own, when "settings" and "ready" have made them, and all programs behind it that trace
// (those of path.hlsl: FACTS) read them there. They write "facts.Load(...)" with the address in "world", which has to be known when they are compiled.
// For all others "facts" is "world" itself. (Not for words that programs of ours write behind "tellFacts": they would read what was there before.)
#define FACT_SAME 16384u // so many bytes lie where they do in "world"; behind them what lies further back there:
#define FACT_THEIRS FACT_SAME          // 96 of OFF_THEIRS
#define FACT_SHOWN (FACT_THEIRS + 96u) // 96 of OFF_SHOWN (not the last word, a count)
#define FACT_AIR (FACT_SHOWN + 96u)    // 16 each of OFF_AIR,
#define FACT_SUNS (FACT_AIR + 16u)     // OFF_SUNS (not the first word),
#define FACT_SPOTS (FACT_SUNS + 16u)   // OFF_SPOTS (not the first two words)
#define FACT_MIST (FACT_SPOTS + 16u)   // OFF_MIST,
#define FACT_LEAVES (FACT_MIST + 16u)  // OFF_LEAVES ("mix" writes there last: what it said before is what counts)
#define FACT_PURE (FACT_LEAVES + 16u)  // and from 192 on of OFF_PURE;
#define FACT_HEAD (FACT_PURE + 16u)    // and what "header" and "loadLamps" make of it: level, reach, whether the lists are known; the lists; the looks;
                                       // the records' view, its shift, when the lists were noted
#define FACT_CAM (FACT_HEAD + 64u)     // the camera, as "seenFrom" has it, and its "axes"
#define FACT_OLD (FACT_CAM + 112u)     // and the last frame's
#define FACT_LAMPS (FACT_OLD + 112u)   // how many lamps, how many of them bounce; how far they went
#define FACT_ROWS ((FACT_LAMPS + 32u) / 16u)
#ifdef FACTS
cbuffer Facts : register(b1) { uint4 factRows[FACT_ROWS]; };
struct FactsOf
{
    uint of(uint a)
    {
        return a < FACT_ROWS * 16u ? a : a - OFF_THEIRS < 96u ? FACT_THEIRS + (a - OFF_THEIRS) : a - OFF_SHOWN < 96u ? FACT_SHOWN + (a - OFF_SHOWN)
            : a - OFF_AIR < 16u ? FACT_AIR + (a - OFF_AIR) : a - OFF_SUNS < 16u ? FACT_SUNS + (a - OFF_SUNS) : a - OFF_SPOTS < 16u ? FACT_SPOTS + (a - OFF_SPOTS)
            : a - OFF_LEAVES < 16u ? FACT_LEAVES + (a - OFF_LEAVES) : a - OFF_PURE < 256u ? FACT_PURE + (a - OFF_PURE - 192u) : FACT_MIST + (a - OFF_MIST);
    }
    uint Load(uint a) { a = of(a); return factRows[a >> 4][(a >> 2) & 3u]; }
    uint2 Load2(uint a) { return uint2(Load(a), Load(a + 4u)); }
    uint3 Load3(uint a) { return uint3(Load(a), Load(a + 4u), Load(a + 8u)); }
    uint4 Load4(uint a) { return uint4(Load(a), Load(a + 4u), Load(a + 8u), Load(a + 12u)); }
};
static FactsOf facts;
#else
#define facts world
#endif
