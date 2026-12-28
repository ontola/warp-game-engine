// Flow through openings, and waves in pipes. Waves are pressure differences from ambient in Pa, flows are kg/s, so
// a pipe of area A and sound speed c resists a wave with c / A, whatever the gas temperature.
#pragma once
#include "maths.h"
namespace {
constexpr float R = 287, P0 = 101325; // gas constant of air, ambient pressure

inline float bore(float mm) { return pi * .25e-6f * mm * mm; } // area in m2
inline float sound(float kelvin) { return root(1.34f * R * kelvin); }

// Flow from a vessel into a pipe end through an opening of effective area `area`, negative when it
// runs back. The flow raises the pressure in the pipe by z per kg/s and lowers the vessel by y per
// kg/s within the step. Both are part of the solution, so a small volume or a wide valve cannot
// make it swing. The curve is the usual ellipse between the choked limit and no flow.
inline float orifice(float vessel, float vesselT, float pipe, float pipeT, float area, float z, float y) {
    constexpr float critical = .53f, span = 1 - critical;
    bool out = vessel > pipe;
    float up = out ? vessel : pipe, down = out ? pipe : vessel;
    if (up < 2000) up = 2000;
    float most = area * up * .6847f / root(R * (out ? vesselT : pipeT));
    float s = (z + y) / up, d = down / up - critical;
    float q = most;
    if (d + s * most > 0) {
        float k = most / span, ks = k * s;
        float e = span * span * (1 + ks * ks) - d * d;
        q = k * (root(e > 0 ? e : 0) - ks * d) / (1 + ks * ks);
        if (q > most) q = most;
        if (q < 0) q = 0;
    }
    return out ? q : -q;
}

// One direction of travel. low is the part of the wave that wall losses spare.
template <int N> struct Line {
    float data[N], low;
    float at(int now, int whole, float fraction) const {
        float a = data[(now - whole) & (N - 1)], b = data[(now - whole - 1) & (N - 1)];
        return a + fraction * (b - a);
    }
    float at(int now, float delay) const { return at(now, int(delay), delay - int(delay)); }
    float lose(float x, float loss, float dark) {
        low += (x - low) * dark;
        return x - loss * (x - low);
    }
    void put(int now, float x) { data[now & (N - 1)] = x; }
};
// In gas whose temperature does not change.
template <int N> struct FixedLine : Line<N> {
    int whole;
    float fraction;
    void tune(float samples) {
        samples = clamp(samples, 2, N - 4);
        whole = int(samples), fraction = samples - whole;
    }
    float get(int now, float loss, float dark) { return this->lose(this->at(now, whole, fraction), loss, dark); }
};
// In gas that heats and cools, so its delay slides towards a goal.
template <int N> struct HotLine : Line<N> {
    float span, goal, held, wave, owed;
    void tune(float samples) {
        goal = clamp(samples, 2, N - 4);
        if (span == 0) span = held = goal;
    }
    float get(int now, float loss, float dark) {
        span += (goal - span) * .0004f;
        return this->lose(this->at(now, span), loss, dark);
    }
    // A strong wave runs faster, so its front catches up with its foot. The delay may not move by
    // more than .8 samples per sample: a front becomes steep but never folds. That limit loses
    // some gas, which is kept in owed and paid back slowly.
    float steepen(int now, float loss, float dark, float sharp) {
        span += (goal - span) * .0004f;
        held = clamp(span / (1 + clamp(sharp * wave, -.35f, 1)), held - .8f, held + .8f);
        held = clamp(held, 1, N - 3);
        wave = this->at(now, held);
        owed += this->at(now, span) - wave;
        float pay = owed * .004f;
        owed -= pay;
        return this->lose(wave + pay, loss, dark);
    }
};
// A pipe with its waves at both ends. a and b arrive at the far and the near end.
template <class Way> struct Pipe {
    Way forth, back;
    float a, b, loss, dark, flow; // flow: resistance to flow c / area
    void tune(float metres, float c, float area, float rate) {
        flow = c / area;
        forth.tune(metres / c * rate);
        back.tune(metres / c * rate);
    }
    void wear(float high, float corner) { loss = high, dark = corner; } // share of high sound lost, and from where
    void read(int now) {
        a = forth.get(now, loss, dark);
        b = back.get(now, loss, dark);
    }
    void read(int now, float sharp) {
        a = forth.steepen(now, loss, dark, sharp);
        b = back.get(now, loss, dark); // returning waves are weak
    }
};
// Step between two pipes. drag: pressure lost to eddies per flow squared. felt: resistance of a
// perforated wall and its packing, as a share of the pipe's own.
template <class P, class N> inline void step(P &p, N &n, int now, float drag, float felt) {
    float push = 2 * (p.a - n.b), z = p.flow + n.flow + felt * (p.flow > n.flow ? p.flow : n.flow);
    // push = z q + drag q |q|
    float q = 2 * push / (z + root(z * z + 4 * drag * absolute(push)));
    p.back.put(now, p.a - p.flow * q);
    n.forth.put(now, n.b + n.flow * q);
}
} // namespace
