#include "engine.h"
#include "source.h"
#include "space.h"

struct alignas(16) Engine {
    Source source; // makes the sound
    Space space;   // carries it to the listener
};

// Whatever the memory held before, an engine starts from zeros.
static Engine *clean(void *memory, float rate, const float *spec, int count) {
    if (!memory || !(rate == 44100 || rate == 48000) || !valid(spec, count)) return nullptr;
    __builtin_memset(memory, 0, sizeof(Engine));
    auto e = static_cast<Engine *>(memory);
    e->source.shape(rate, spec);
    return e;
}
static bool share(float x) { return x >= 0 && x <= 1; }

extern "C" {
int engine_size(void) { return sizeof(Engine); }
int engine_measure(void *memory, float rate, const float *spec, int count, float *levels) {
    auto e = levels ? clean(memory, rate, spec, count) : nullptr;
    if (!e) return 0;
    e->source.measure(levels);
    return 1;
}
Engine *engine_create(void *memory, float rate, unsigned seed, const float *spec, int count, const float *levels) {
    if (!levels) return nullptr;
    for (int i = 0; i < ENGINE_LEVELS; i++)
        if (!(levels[i] >= 0 && levels[i] < 1e12f)) return nullptr;
    if (levels[2] == 0) return nullptr; // the source divides by the gain of the block
    auto e = clean(memory, rate, spec, count);
    if (!e) return nullptr;
    e->source.start(seed, levels);
    e->space.setup(rate, e->source.f[micSpread]);
    return e;
}
int engine_render(Engine *e, float *out, int frames, int channels, float rpm, float throttle, float spark, float fuel) {
    if (!e || !out || frames < 1 || channels < 1 || channels > 2 || !(rpm >= 0 && rpm <= 20000) || !share(throttle) ||
        !share(spark) || !share(fuel))
        return 0;
    e->source.begin(rpm, throttle, spark, fuel, frames);
    for (int i = 0; i < frames; i++) {
        Signals s;
        float left, right;
        e->source.frame(s);
        e->space.frame(s, &left, &right);
        if (channels == 2)
            *out++ = left, *out++ = right;
        else
            *out++ = .5f * (left + right);
    }
    e->source.end();
    e->source.probe[21] = e->space.level;
    return 1;
}
int engine_cut(Engine *e, float part, float fuel) {
    if (!e || !share(part) || !share(fuel)) return 0;
    e->source.cut(part, fuel);
    return 1;
}
int engine_place(Engine *e, int place, int mask) {
    if (!e || place < ENGINE_OUTSIDE || place > ENGINE_TUNNEL || mask < 0 || mask > ENGINE_ALL) return 0;
    e->space.set(place, mask);
    return 1;
}
int engine_road(Engine *e, float speed, int gear, float shaft) {
    if (!e || !(speed >= 0 && speed < 200) || !(shaft >= -1 && shaft <= 1) || gear < -1 || gear > 12) return 0;
    e->space.road(speed, gear, shaft);
    return 1;
}
float engine_torque(Engine *e) { return e->source.torque; }
float engine_peak(Engine *e) { return e->source.peak; }
float engine_angle(Engine *e) { return e->source.phase; }
float engine_cam(Engine *e) { return e->source.secondCams(); }
float engine_burst(Engine *e) { return e->source.takeBurst(); }
const float *engine_probe(Engine *e) { return e->source.probe; }
}
