// Numbers, functions and small filters that both halves use.
#pragma once
namespace {
constexpr float pi = 3.14159265f;

inline float absolute(float x) { return __builtin_fabsf(x); }
inline float clamp(float x, float lo, float hi) { return x < lo ? lo : x > hi ? hi : x; }
inline float root(float x) { return __builtin_sqrtf(x); }

// Own exp, log, sine and tangent, so that every build gives the same samples.
union Bits {
    float f;
    int i;
};
inline float expo(float x) {
    x = clamp(x * 1.44269504f, -120, 120);
    int n = int(x + 128) - 128;
    float u = (x - n) * .693147181f;
    Bits b;
    b.i = (n + 127) << 23;
    return b.f * (1 + u * (1 + u * (.5f + u * (1 / 6.f + u * (1 / 24.f + u * (1 / 120.f + u / 720))))));
}
inline float loge(float x) {
    Bits b;
    b.f = x;
    int n = ((b.i >> 23) & 255) - 127;
    b.i = (b.i & 0x7fffff) | 0x3f800000;
    if (b.f > 1.41421356f)
        b.f *= .5f, n++;
    float u = (b.f - 1) / (b.f + 1), s = u * u;
    return n * .693147181f + 2 * u * (1 + s * (1 / 3.f + s * (.2f + s * (1 / 7.f + s / 9))));
}
inline float sine(float x) { // -pi..pi
    if (x > pi / 2) x = pi - x;
    if (x < -pi / 2) x = -pi - x;
    float s = x * x;
    return x * (1 - s * (1 / 6.f - s * (1 / 120.f - s * (1 / 5040.f - s / 362880))));
}
inline float tangent(float x) { // 0 to just under pi/2, for filter setup
    float t = x * .125f, s = t * t;
    t *= 1 + s * (1 / 3.f + s * (2 / 15.f + s * (17 / 315.f)));
    for (int i = 0; i < 3; i++) t = 2 * t / (1 - t * t);
    return t;
}

struct Noise { // -1..1
    unsigned seed;
    float operator()() {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        return float(int(seed)) * (1 / 2147483648.f);
    }
};
struct Ring { // resonance, unity at its centre
    float g, d, inv, v, p;
    void set(float tan, float q) { // tan: tangent of pi x frequency / rate
        g = tan;
        d = 1 / q;
        inv = 1 / (1 + g * (d + g));
    }
    float tick(float x) {
        float a = (v + g * (x - p)) * inv, b = p + g * a;
        v = 2 * a - v;
        p = 2 * b - p;
        return a * d;
    }
};
// What the engine hands to the listener. Each has RMS near 1 at full load and 70% of redline.
struct Signals {
    float exhaust[2], intake, block, air;
};
} // namespace
