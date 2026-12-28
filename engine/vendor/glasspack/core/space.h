// From the source signals to what two microphones pick up, one frame at a time. Distances in metres, times in
// seconds. Air joins the exhaust here, so the source must not also leave it in the exhaust.
#pragma once
#include "engine.h"
#include "maths.h"
namespace {
struct Space {
    void setup(float rate, float spread); // on zeroed memory. spread: micSpread
    void set(int place, int mask);
    void road(float metresPerSecond, int gear, float torque);
    void frame(const Signals &in, float *left, float *right);
    float level; // gain of the level control

  private:
    static constexpr int History = 4096, Tank = 65536, Lines = 16, Images = 5;
    enum { Tip0, Tip1, Front, Bay, Sources }; // where sound leaves the car

    // Level. See the comment at control().
    static constexpr float Loudness = .135f, Quietest = .012f;
    static constexpr float Listen = .030f, Attack = .040f, Hold = .8f, Release = 12; // last in dB/s of signal
    static constexpr float Fade = .08f;                                             // place change

    struct Low { // one pole lowpass
        float k, y;
        void set(float hz, float rate) {
            float g = tangent(pi * hz / rate);
            k = 2 * g / (1 + g);
            if (k > 1) k = 1;
        }
        float tick(float x) { return y += (x - y) * k; }
        float high(float x) { return x - tick(x); }
    };
    struct Tap {
        int delay;
        float gain;
    };
    template <int N> struct Smear { // allpass, spreads an impulse without colour
        float data[N];
        int at, length;
        float tick(float x) {
            float old = data[at], y = old - .6f * x;
            data[at] = x + .6f * y;
            if (++at >= length) at = 0;
            return y;
        }
    };

    static float ten(float x) { // 10^x for small tables at setup
        float y = 1 + x * (2.302585093f / 4096);
        for (int i = 0; i < 12; ++i) y *= y;
        return y;
    }
    static float slide(float at, float to, float step) {
        return at < to ? (at + step < to ? at + step : to) : (at - step > to ? at - step : to);
    }
    static float wave(float turn) { // nearly a sine, turn 0..1
        float x = 2 * turn - 1, y = -4 * x * (1 - absolute(x));
        return y * (.775f + .225f * absolute(y));
    }
    static float limit(float x) { // exact below the knee, then bends towards .94
        constexpr float knee = .7f, room = .24f;
        float a = absolute(x);
        if (a <= knee) return x;
        float u = (a - knee) / room;
        a = knee + room * u / (1 + u);
        return x < 0 ? -a : a;
    }
    static float safe(float x, float most) { // nothing broken gets into the filters
        return !(absolute(x) < 1e6f) ? 0 : x < -most ? -most : x > most ? most : x;
    }
    float past(int source, int delay) const { return history[source][(now - delay) & (History - 1)]; }
    Tap path(const float *from, const float *to, float reach) const {
        float d = 0;
        for (int i = 0; i < 3; ++i) d += (from[i] - to[i]) * (from[i] - to[i]);
        d = root(d);
        int n = int(d / 343 * sr + .5f);
        return {n < History ? n : History - 1, reach / d};
    }
    float control(float power);
    void tank(float left, float right, float *out);
    float gears();

    float sr, history[Sources][History], store[Tank];
    int now, head;
    Noise noise;

    float want[4], open[4], openStep;            // mask
    float inside, tunnel, toInside, toTunnel, fadeStep; // place
    bool started;

    Tap direct[Sources][2], ground[Sources][2], image[2][Images];
    Low bounce[2], shade[2], haze[2], wall[2], hearing[4], edge[2], thin[2], floorCut[2];
    int offset[Lines + 1];
    float keepOut[Lines], keepTunnel[Lines], damp[Lines], dull[Lines];
    Smear<1024> smear[2][2];

    Low panel[2], firewall, ducting, trim, cabinTop[2];
    Ring boom[3];
    float cabin[1024];
    int seat[2][3];

    float heard, held, listenK, attackK, releaseK;
    int hold, holdFrames;

    float speed, toSpeed, shaft, toShaft, speedK, mesh, axle, turnPhase, pair;
    int gear, toGear;
    Low windLow[2], windHigh[2], tyreLow[2], tyreHigh[2], caseTone;
};

inline void Space::setup(float rate, float spread) {
    sr = rate;
    noise.seed = 0x6d2b79f5u;

    // x is right, y is back, z is up, measured from the rear bumper. Without spread, two microphones
    // .18 m apart behind the right rear corner at 1.1 m, placed so that treble does not cancel in
    // mono. With full spread, one close behind each tailpipe. In between, on the straight line.
    const float close[2][3] = {{1.139f, 2.235f, 1.1f}, {1.281f, 2.125f, 1.1f}};
    const float wide[2][3] = {{-.9f, .7f, .6f}, {.95f, .7f, .6f}};
    float ear[2][3];
    for (int e = 0; e < 2; ++e)
        for (int i = 0; i < 3; ++i) ear[e][i] = close[e][i] + spread * (wide[e][i] - close[e][i]);
    // Metres at which a source has its own level. Close to the pipes it is less, so that a full pull
    // is as loud with spread as without.
    const float reach = 2.5f * (1 - .62f * spread);
    const float at[Sources][3] = {{-.55f, 0, .32f}, {.55f, 0, .32f}, {.25f, -3.7f, .7f}, {0, -3.1f, .55f}};
    for (int s = 0; s < Sources; ++s)
        for (int e = 0; e < 2; ++e) {
            const float under[3] = {at[s][0], at[s][1], -at[s][2]};
            direct[s][e] = path(at[s], ear[e], reach);
            ground[s][e] = path(under, ear[e], reach);
        }
    // Tunnel 10 m wide and 5.6 m high, car off centre: near wall, far wall,
    // ceiling, both upper corners. Each path is as long as its mirror image.
    const float right = 3.6f, leftWall = -6.4f, roof = 5.6f;
    for (int s = 0; s < 2; ++s)
        for (int e = 0; e < 2; ++e) {
            const float x = at[s][0], z = at[s][2], up = 2 * roof - z;
            const float mirror[Images][3] = {{2 * right - x, 0, z}, {2 * leftWall - x, 0, z}, {x, 0, up},
                                             {2 * right - x, 0, up}, {2 * leftWall - x, 0, up}};
            for (int i = 0; i < Images; ++i) {
                Tap t = path(mirror[i], ear[e], reach * (i < 3 ? .82f : .68f));
                if (s == e) image[e][i] = t; // near tip per side; the far tip feeds the tank
            }
        }
    for (int e = 0; e < 2; ++e) {
        bounce[e].set(3800, sr);  // rough asphalt
        shade[e].set(2600, sr);   // front sources come round the body
        haze[e].set(13000, sr);   // air and microphone
        edge[e].set(300, sr);
        wall[e].set(5200, sr);    // concrete
        floorCut[e].set(18, sr);  // no steady offset reaches the limiter
        thin[e].set(70, sr);      // keep the tank out of the lowest octave
        panel[e].set(e ? 900 : 210, sr);
        cabinTop[e].set(5000, sr);
        windLow[e].set(420, sr);
        windHigh[e].set(60, sr);
        tyreLow[e].set(700, sr);
        tyreHigh[e].set(160, sr);
    }
    for (int i = 0; i < 4; ++i) hearing[i].set(130, sr);
    firewall.set(620, sr);
    ducting.set(800, sr);
    trim.set(1500, sr);
    caseTone.set(1800, sr);
    // A 2.4 m by 1.45 m cabin, and the body shell below its first air mode.
    boom[0].set(tangent(pi * 48 / sr), 1.6f);
    boom[1].set(tangent(pi * 72 / sr), 2.6f);
    boom[2].set(tangent(pi * 118 / sr), 2.8f);
    const float delay[2][3] = {{.0021f, .0047f, .0083f}, {.0029f, .0056f, .0071f}};
    for (int e = 0; e < 2; ++e)
        for (int i = 0; i < 3; ++i) seat[e][i] = int(delay[e][i] * sr);

    // Sixteen unequal loops, .75 s in all: enough resonances per hertz that a
    // two second decay has no separate tones. Decay in seconds: low, then 5 kHz.
    const float loop[Lines] = {.0277f, .0296f, .0317f, .0338f, .0361f, .0386f, .0409f, .0437f,
                               .0467f, .0499f, .0533f, .0563f, .0601f, .0637f, .0677f, .0721f};
    float t = tangent(pi * 5000 / sr), c = (1 - t * t) / (1 + t * t);
    for (int i = 0; i < Lines; ++i) {
        int n = int(loop[i] * sr) | 1;
        float s = n / sr;
        offset[i + 1] = offset[i] + n + 1;
        keepOut[i] = ten(-3 * s / .38f);
        keepTunnel[i] = ten(-3 * s / 2.0f);
        float r = ten(-6 * s * (1 / 1.05f - 1 / 2.0f)), a = 1 - r, b = 1 - r * c;
        damp[i] = (b - root(b * b - a * a)) / a;
    }
    const float blur[2][2] = {{.0023f, .0061f}, {.0029f, .0053f}};
    for (int e = 0; e < 2; ++e)
        for (int i = 0; i < 2; ++i) smear[e][i].length = int(blur[e][i] * sr) | 1;

    listenK = 1 / (Listen * sr);
    attackK = 1 / (Attack * sr);
    releaseK = 1 - Release * .2302585f / sr; // ten() is too coarse this close to 1
    holdFrames = int(Hold * sr);
    speedK = 1 / (.03f * sr);
    openStep = 1 / (.03f * sr);
    fadeStep = 1 / (Fade * sr);
    set(ENGINE_OUTSIDE, ENGINE_ALL);
}

inline void Space::set(int place, int mask) {
    toInside = place == ENGINE_INSIDE;
    toTunnel = place == ENGINE_TUNNEL;
    for (int i = 0; i < 4; ++i) want[i] = (mask >> i) & 1;
    if (started) return;
    inside = toInside;
    tunnel = toTunnel;
    for (int i = 0; i < 4; ++i) open[i] = want[i];
}

inline void Space::road(float metresPerSecond, int next, float torque) {
    toSpeed = absolute(metresPerSecond);
    if (toSpeed > 120) toSpeed = 120;
    toShaft = torque < -1 ? -1 : torque > 1 ? 1 : torque;
    toGear = next < 0 ? 1 : next > 7 ? 7 : next;
}

// A slow hand on the recording level. 30 dB between idle and full load
// becomes 13. The gain moves .56 dB per dB of signal.
// Listen 30 ms: longer than the gap between idle pulses of one bank, shorter
//   than a throttle stab.
// Attack 40 ms, on power: a big jump is caught in a few pulses. Slower for less
//   than 3 dB, so one strong burn or a pop hardly moves it.
// Hold .8 s: longer than a limiter cut, a gear change or half a 1 Hz sway, so
//   the gain stands still through all of them and nothing swells afterwards.
// Release 12 dB/s of signal, 7 dB/s of gain: idle comes back up after a lift
//   without a rush.
// One sample counts for at most 16 dB over the held level, so a lone spike
//   cannot turn the sound down. A real jump raises that bound as it goes on.
// It listens before mask and place, so muting a part never lifts the others.
inline float Space::control(float power) {
    float most = 40 * (held + Quietest * Quietest);
    heard += ((power < most ? power : most) - heard) * listenK;
    if (heard > held) {
        float over = heard - held;
        held += over * attackK * (over < held ? over / held : 1);
    }
    if (heard > .85f * held) hold = holdFrames;
    else if (hold) --hold;
    if (!hold) held *= releaseK;
    float fourth = root(root(held + Quietest * Quietest));
    return 1 / (fourth * root(root(root(fourth)))); // power to the 9/32
}

inline void Space::tank(float left, float right, float *out) {
    float v[Lines];
    for (int i = 0; i < Lines; ++i) {
        float x = store[(head + offset[i + 1] - 1) & (Tank - 1)];
        dull[i] = x + (dull[i] - x) * damp[i];
        v[i] = dull[i] * (keepOut[i] + tunnel * (keepTunnel[i] - keepOut[i]));
    }
    out[0] = out[1] = 0;
    for (int i = 0; i < Lines; ++i) out[i & 1] += (i & 2) ? -.7f * v[i] : .7f * v[i];
    // Lossless mix: every loop feeds every other.
    for (int step = 1; step < Lines; step *= 2)
        for (int i = 0; i < Lines; i += 2 * step)
            for (int j = i; j < i + step; ++j) {
                float a = v[j], b = v[j + step];
                v[j] = a + b;
                v[j + step] = a - b;
            }
    head = (head - 1) & (Tank - 1);
    for (int i = 0; i < Lines; ++i)
        store[(head + offset[i]) & (Tank - 1)] = .25f * v[i] + ((i & 1) ? right : left) * ((i & 4) ? -.5f : .5f);
}

// Tooth contact of the final drive and of the engaged pair. Pitch follows road
// speed, level follows torque through the teeth.
inline float Space::gears() {
    static constexpr float teeth[] = {0, 41, 37, 34, 31, 29, 27, 26};
    float wheel = speed * (1 / (2 * pi * .33f)), out = wheel * 3.6f;
    // Let go of the old pair before the new one takes hold.
    bool same = gear == toGear;
    pair = slide(pair, same && gear ? 1 : 0, 1 / (.025f * sr));
    if (!same && pair == 0) gear = toGear;
    auto advance = [](float &phase, float step) {
        phase += step;
        if (phase >= 1) phase -= 1;
        return wave(phase);
    };
    float once = advance(turnPhase, out / sr);
    float load = absolute(shaft), moving = speed < 8 ? speed / 8 : 1;
    float a = advance(axle, wheel * 41 / sr) * (.2f + .8f * load);
    float b = advance(mesh, out * teeth[gear] / sr) * pair * (.1f + .9f * load);
    return moving * caseTone.tick((.6f * a + b) * (1 + .12f * once));
}

inline void Space::frame(const Signals &raw, float *left, float *right) {
    const Signals in = {{safe(raw.exhaust[0], 100), safe(raw.exhaust[1], 100)}, safe(raw.intake, 100),
                        safe(raw.block, 100), safe(raw.air, 100)};
    started = true;
    inside = slide(inside, toInside, fadeStep);
    tunnel = slide(tunnel, toTunnel, fadeStep);
    for (int i = 0; i < 4; ++i) open[i] = slide(open[i], want[i], openStep);
    speed += (toSpeed - speed) * speedK;
    shaft += (toShaft - shaft) * speedK;

    // Judge level mostly above 130 Hz, where both ears and small speakers work.
    float power = 0;
    const float part[4] = {in.exhaust[0], in.exhaust[1], .5f * in.intake, .5f * in.block};
    for (int i = 0; i < 4; ++i) {
        float h = hearing[i].high(part[i]) + .3f * part[i];
        power += h * h;
    }
    level = control(.5f * power);

    // The tiny constant keeps decaying filters out of slow denormal numbers.
    const float quiet = 1e-15f;
    now = (now + 1) & (History - 1);
    for (int i = 0; i < 2; ++i) history[i][now] = safe(level * (open[0] * in.exhaust[i] + .3f * open[3] * in.air), 14) + quiet;
    history[Front][now] = safe(level * open[1] * in.intake, 14) + quiet;
    history[Bay][now] = safe(level * open[2] * in.block, 14) + quiet;

    // Road noise and whine join after the level control, so they stay steady
    // while the engine moves.
    float v = speed / 30, whine = open[2] * gears(), wind[2], tyre[2];
    for (int e = 0; e < 2; ++e) {
        float n = open[3] * noise();
        wind[e] = v * v * windHigh[e].high(windLow[e].tick(n));
        tyre[e] = v * root(v) * tyreHigh[e].high(tyreLow[e].tick(n));
    }

    float mix[2] = {0, 0}, wet[2], feed[2] = {0, 0};
    if (inside < 1) {
        for (int e = 0; e < 2; ++e) {
            float near = 0, off = 0, front = 0;
            for (int s = 0; s < 2; ++s) {
                near += direct[s][e].gain * past(s, direct[s][e].delay);
                off += ground[s][e].gain * past(s, ground[s][e].delay);
            }
            const Tap &i = direct[Front][e], &b = direct[Bay][e];
            front = shade[e].tick(.8f * i.gain * past(Front, i.delay) + .7f * b.gain * past(Bay, b.delay));
            float dry = haze[e].tick(near + .42f * bounce[e].tick(off) + front);
            dry += .6f * edge[e].high(dry); // microphone presence
            float early = 0;
            if (tunnel > 0) {
                for (int k = 0; k < Images; ++k) early += image[e][k].gain * past(e, image[e][k].delay);
                early = wall[e].tick(early);
            }
            mix[e] = .7f * dry + .8f * tunnel * early;
            feed[e] = (1 - inside) * thin[e].high(mix[e]);
        }
    }
    for (int e = 0; e < 2; ++e) feed[e] = smear[e][1].tick(smear[e][0].tick(feed[e] + quiet));
    tank(feed[0], feed[1], wet);
    float sum = 0;
    if (inside > 0) {
        // Panels pass lows and stop highs. The engine bay is closer than the tips.
        float back = .5f * (past(Tip0, 0) + past(Tip1, 0));
        float shell = panel[0].tick(back) + .14f * panel[1].tick(back);
        float ahead = .75f * ducting.tick(history[Front][now]) + .7f * firewall.tick(history[Bay][now]);
        float dullAhead = trim.tick(ahead);
        sum = shell + dullAhead;
        sum += .9f * boom[0].tick(sum) + 1.0f * boom[1].tick(sum) + .5f * boom[2].tick(sum);
    }
    cabin[now & 1023] = sum;
    for (int e = 0; e < 2; ++e) {
        float outside = mix[e] + (.19f + .31f * tunnel) * wet[e] + .15f * tyre[e] + .06f * wind[e] + .012f * whine;
        float room = 0;
        if (inside > 0) {
            for (int k = 0; k < 3; ++k) room += cabin[(now - seat[e][k]) & 1023];
            room = .98f * (sum + .22f * cabinTop[e].tick(room)) + .62f * wind[e] + .56f * tyre[e] + .04f * whine;
        }
        float x = Loudness * (outside + inside * (room - outside));
        mix[e] = limit(floorCut[e].high(x));
    }
    *left = mix[0];
    *right = mix[1];
}
} // namespace
