// Noise for what DLSS Ray Reconstruction makes the picture of, in place of the title's interleaved gradient noise
// (frac(52.9829189 * frac(dot(pixel + 5.588238 * frame, float2(0.06711056, 0.00583715))))). That is a grating, which Ray Reconstruction takes for
// detail of the scene and enlarges: a net of small squares, most of all over hair. Here every pixel has a number of its own (PCG's hash:
// Melissa O'Neill's, as in Mark Jarzynski and Marc Olano, "Hash Functions for GPU Rendering", 2020), moved on
// from frame to frame by the golden ratio: no pattern within a frame, and even over a pixel's frames.
// larp-shader's emit/even_noise.rs puts the same into translated programs.
#ifndef RR_NOISE_HLSLI
#define RR_NOISE_HLSLI

// `half_pixel`: twice the pixel's place, so SV_Position * 2 or a dispatch's pixel * 2. `frame`: a number that goes up by one with each frame
// (it may start anywhere, and wrap). In [0, 1).
float rr_noise(uint2 half_pixel, uint frame)
{
    uint key = (half_pixel.x + (half_pixel.y << 16u)) * 747796405u + 2891336453u;
    uint word = ((key >> ((key >> 28u) + 4u)) ^ key) * 277803737u;
    word = ((word >> 22u) ^ word) + frame * 0x9E3779B9u;
    return float(word >> 8u) * (1.0f / 16777216.0f);
}

#endif
