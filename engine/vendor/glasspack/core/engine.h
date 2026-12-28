// Live engine sound from gas flow. Cylinders and pipes are integrated, and the sound is what leaves them.
//
//   levels:  engine_measure(memory, rate, spec, count, levels)   slow, once per spec and rate. Store the result.
//   engine:  engine_create(memory, rate, seed, spec, count, levels)
//   sound:   engine_render(engine, out, ...) for each block
//
// The caller owns all memory: engine_size() bytes per engine, aligned to 16. Old contents do not matter, and there
// is nothing to destroy. Engines share nothing that is written, so each may run on its own thread.
#pragma once
#ifdef __cplusplus
extern "C" {
#endif
#define ENGINE_API __attribute__((visibility("default")))
typedef struct Engine Engine;
enum { ENGINE_EXHAUST = 1, ENGINE_INTAKE = 2, ENGINE_BLOCK = 4, ENGINE_AIR = 8, ENGINE_ALL = 15 }; // parts, for mask
enum { ENGINE_OUTSIDE, ENGINE_INSIDE, ENGINE_TUNNEL };                                              // places
enum { ENGINE_LEVELS = 5 }; // gain of exhaust, intake, block and air, then peak torque in N m

// Spec: version, cylinder count, the fields below in order, then one row per cylinder in firing order.
// Each entry: name, unit, lowest, highest, what it does. Tools read these two lists as text.
#define ENGINE_VERSION 2
// clang-format off
#define ENGINE_FIELDS(F) \
F(litres, "L", .2, 12, "Swept volume. More gas per firing: deeper and stronger pulses, more torque.") \
F(boreStroke, "ratio", .7, 1.6, "Bore over stroke. Wide bores leave room for valves and lower piston speed.") \
F(rodRatio, "ratio", 1.3, 2.4, "Rod length over stroke. Slightly changes how gas is pushed out near top centre.") \
F(compression, "ratio", 7, 15, "Compression ratio. Higher gives more torque, cooler exhaust and a harder knock.") \
F(idleRpm, "rpm", 300, 2000, "Warm idle speed.") \
F(redlineRpm, "rpm", 2000, 12000, "Highest normal speed.") \
F(evMm, "mm", 15, 60, "Exhaust valve diameter, each. Larger valves release the blowdown faster: brighter crack.") \
F(evCount, "count", 1, 3, "Exhaust valves per cylinder.") \
F(evLiftMm, "mm", 4, 18, "Exhaust valve lift. Sets how fast the port opens.") \
F(evoDeg, "deg", 90, 180, "Exhaust opens, degrees after firing top centre. Earlier is louder and sharper.") \
F(evcDeg, "deg", 340, 430, "Exhaust closes. Later overlaps the intake: lumpier idle, stronger pipe tuning.") \
F(ivMm, "mm", 15, 65, "Intake valve diameter, each. Larger breathes better at high rpm.") \
F(ivCount, "count", 1, 3, "Intake valves per cylinder.") \
F(ivLiftMm, "mm", 4, 18, "Intake valve lift. Sets the strength of the intake pulse.") \
F(ivoDeg, "deg", 290, 370, "Intake opens. Earlier lets burnt gas into the runner: rougher idle.") \
F(ivcDeg, "deg", 540, 660, "Intake closes. Later moves the torque and the intake note up the rev range.") \
F(burnDeg, "deg", 20, 90, "Burn length at 3000 rpm and full load. Shorter is harder and louder in the block.") \
F(burnMidDeg, "deg", 2, 40, "Crank angle where half the fuel has burnt. Later is hotter and louder at the tip.") \
F(variation, "percent", 0, 12, "Spread of burn strength at full load. It grows at light load. More is rougher.") \
F(headerMm, "mm", 20, 70, "Header pipe bore. Narrow pipes give larger waves and more rasp.") \
F(secondaryAM, "m", .05, 3, "Pipe from the first collector to the join, side A. Sets a low resonance.") \
F(secondaryBM, "m", .05, 3, "Same for side B. A different length gives an uneven, off-beat rumble.") \
F(secondaryMm, "mm", 25, 100, "Bore of that pipe. The step from header to pipe sets how much wave returns.") \
F(join, "0 none, 1 cross pipe, 2 merge", 0, 2, "How the two sides meet. A cross pipe evens out the beat, a merge combines it.") \
F(crossMm, "mm", 0, 100, "Cross pipe bore. Larger mixes the sides more: smoother and higher.") \
F(midM, "m", .1, 4, "Pipe from the join to the first muffler chamber.") \
F(midMm, "mm", 25, 110, "Bore of that pipe.") \
F(boxARatio, "ratio", 1, 20, "First chamber area over pipe area. Larger reflects more: quieter.") \
F(boxAM, "m", .05, 1, "First chamber length. Sound between its half waves is held back.") \
F(boxALoss, "0..1", 0, .95, "Share of high sound absorbed per pass by the packing. More is duller.") \
F(linkM, "m", .05, 3, "Pipe between the chambers.") \
F(boxBRatio, "ratio", 1, 20, "Second chamber area over pipe area.") \
F(boxBM, "m", .05, 1, "Second chamber length.") \
F(boxBLoss, "0..1", 0, .95, "Share of high sound absorbed per pass in the second chamber.") \
F(tailM, "m", .05, 3, "Tail pipe length. Sets the last resonance, the boom.") \
F(tailMm, "mm", 25, 130, "Tail pipe bore. Wider radiates more treble and pushes slower air.") \
F(wallLoss, "1/m", 0, 1, "High sound lost per metre of pipe. More is darker with less ringing.") \
F(steepening, "ratio", 0, 2, "Speed-up of strong waves, 1 is the gas law. Gives rasp that grows with load.") \
F(valveNoise, "ratio", 0, 2, "Turbulence at the exhaust valve as a share of the pressure drop, and where headers meet. Gritty edge on each pulse, breath at idle.") \
F(meetNoise, "ratio", 0, 2, "Share of that turbulence left where headers meet, from about twice idle speed up. Less hiss and a clearer note on a pull.") \
F(tipNoise, "ratio", 0, 4, "Level of the jet noise at the tip, 1 is as loud as space.h expects. Hiss that comes in puffs.") \
F(runnerMm, "mm", 20, 70, "Intake runner bore.") \
F(plenumL, "L", .2, 20, "Plenum volume. Small volumes pass more of each cylinder's pulse.") \
F(throttleMm, "mm", 25, 150, "Throttle bore, or one bore of the same area. Limits air at high rpm.") \
F(bypassMm2, "mm2", 0, 400, "Air leak past the closed throttle. Sets idle charge and overrun sound.") \
F(ductM, "m", .05, 1.5, "Pipe from throttle to airbox.") \
F(ductMm, "mm", 30, 160, "Bore of that pipe.") \
F(airboxL, "L", .5, 30, "Airbox volume. Larger gives a deeper, quieter induction note.") \
F(snorkelM, "m", .05, 1.5, "Inlet pipe of the airbox. With the box volume it sets the induction roar.") \
F(snorkelMm, "mm", 30, 200, "Bore of the inlet pipe. Wider is louder and higher.") \
F(frictionBar, "bar", .1, 2, "Friction at low speed as mean pressure. Sets the charge needed to idle.") \
F(frictionSpeed, "bar per m/s", 0, .2, "Growth of friction with piston speed.") \
F(blockHz, "Hz", 200, 2500, "First bending resonance of the block.") \
F(coverHz, "Hz", 800, 8000, "Resonance of covers and sump.") \
F(valveHit, "ratio", 0, 3, "Loudness of valves landing on their seats. Tick at idle, clatter at speed.") \
F(camRpm, "rpm", 0, 12000, "Speed where a second set of cams takes over under load, 0 for one set only. The note hardens there.") \
F(evo2Deg, "deg", 90, 180, "Second set: exhaust opens.") \
F(evc2Deg, "deg", 340, 430, "Second set: exhaust closes.") \
F(ivo2Deg, "deg", 290, 370, "Second set: intake opens.") \
F(ivc2Deg, "deg", 540, 660, "Second set: intake closes. Later fills better at high revs only.") \
F(evLift2Mm, "mm", 4, 18, "Second set: exhaust valve lift.") \
F(ivLift2Mm, "mm", 4, 18, "Second set: intake valve lift. More lift is a louder intake.") \
F(micSpread, "0..1", 0, 1, "Outside microphones: 0 side by side behind the right corner, 1 one behind each tailpipe. Wider lets the two sides beat.") \
F(afterfire, "ratio", 0, 2, "Backfire when the driver lets go of the gas at high revs. 0 is none, 1 plenty. Less is quieter and rarer. Needs a crackle, see car.h.") \
F(afterfireMs, "ms", 1.5, 12, "How long a large explosion burns. Longer is a tear, shorter a snap.") \
F(afterfireHz, "Hz", 500, 3000, "Brightness of the crack.") \
F(afterfireRing, "ratio", 0, 2, "How strongly the exhaust hums after each explosion. Its mufflers and pipes set the note and how long it lasts.")
#define ENGINE_ROWS(F) \
F(angle, "deg", 0, 719.9, "Firing angle. The spacing sets the beat.") \
F(side, "0 A, 1 B", 0, 1, "Which collector the header joins.") \
F(headerM, "m", .1, 2, "Header length. Unequal lengths split the pulses apart.") \
F(runnerM, "m", .08, 1, "Intake runner length. Sets the intake tuning speed.") \
F(charge, "ratio", .8, 1.2, "Share of charge this cylinder gets. Spread adds slow, half-order roughness.") \
F(place, "-1..1", -1, 1, "Position along the block. Decides which block resonances it rings.")
// clang-format on

ENGINE_API int engine_size(void);
// Runs the engine at full throttle for about a second of its own time, to find how loud each part is and the peak
// torque. memory: engine_size() bytes to work in, free again afterwards. Returns 0 for a bad spec, else 1.
ENGINE_API int engine_measure(void *memory, float rate, const float *spec, int count, float *levels);
// rate is 44100 or 48000, count the number of floats in spec. levels come from engine_measure for the same spec and
// rate. The same seed and inputs give the same samples. Returns 0 for bad input.
ENGINE_API Engine *engine_create(void *memory, float rate, unsigned seed, const float *spec, int count,
                                 const float *levels);
// out: frames x channels floats, interleaved, 1 or 2 channels.
// rpm is the target at the end of the block. The first block starts at its target.
// throttle 0..1. fuel 0 or 1. spark: 1 is normal, 0.5 or less is none, and between them the burn comes
// (1 - spark) x 120 degrees late: less torque, more heat and pressure left for the exhaust. The delay is
// read when the intake closes, everything else by each cylinder at its own moment.
// Returns 0 and leaves out alone when an argument is invalid.
ENGINE_API int engine_render(Engine *, float *out, int frames, int channels, float rpm, float throttle, float spark,
                             float fuel);
// Limiter that keeps the engine firing. share 0..1 is the part of the firings to drop, 0 is off. They are
// spread evenly over the cylinders, never in a fixed pattern. fuel 0..1 is what a dropped cylinder still
// gets: 0 is a clean cut, 1 leaves a full charge that may light in the pipe. Each cylinder decides just before
// its intake, so a change is heard one to one and a half turns later. Holds until the next call.
// spark = 0 in engine_render still cuts every cylinder at once.
ENGINE_API int engine_cut(Engine *, float share, float fuel);
ENGINE_API int engine_place(Engine *, int place, int mask); // where the listener is, and which parts are heard
// For wind, tyres and gear whine. speed in m/s, below 200. gear -1..12, 0 is neutral. shaft: torque through the
// gears as a share of the most, -1..1.
ENGINE_API int engine_road(Engine *, float speed, int gear, float shaft);
// Mean crank torque of the last block, N m. It carries each compression and firing stroke.
ENGINE_API float engine_torque(Engine *);
ENGINE_API float engine_peak(Engine *);  // best full-throttle torque, N m
ENGINE_API float engine_angle(Engine *); // 0..720
ENGINE_API float engine_cam(Engine *);   // share of the cylinders on the second set of cams, 0..1
ENGINE_API float engine_burst(Engine *); // strongest exhaust burst since the last call, about 0..1
// For measurements, as of the last block, zeros before the first. First cylinder: 0 pressure in Pa, 2 its peak in
// bar, 12 burnt gas left in the charge. 1 plenum pressure in Pa. Since the start, in J: 3 fuel burnt, 4 work, 5 out
// through exhaust valves, 6 in through intake valves, 7 lost to walls. 8 fresh gas trapped in kg, 13 charges
// trapped. Side A: 9 gas and 10 wall temperature in K, 14 speed at the tip in m/s. 11 unburnt fuel in the pipes in
// J. 15 throttle plate. 16..20 largest value of exhaust A, exhaust B, intake, block, air. 21 gain of the level control.
ENGINE_API const float *engine_probe(Engine *);
#ifdef __cplusplus
}
#endif
