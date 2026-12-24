# Donut Patrol: climb onto anything, ride on cars, 24 December 2026

Cloud container, lavapipe software Vulkan (no GPU), release build. Seed
1948. Joep asked for everything that can be climbed in reality to be
climbable, and for cars to be stood on while they drive, sliding off at
some point.

## What changed

- Vaulting took only `city` boxes and benches. It now takes any solid box
  except lifts; cars have their own path. Narrow things (wheelie bins,
  café tables, 0.6 to 0.7 m wide) were refused because the hands had to
  land 0.35 m inside each end of a face; on a narrow face they now aim
  anywhere across its middle. When a shallow object has no room behind it
  (the chairs round a café table) the vault lands on top if it is at
  least 0.44 m deep.
- `car_deck.module.luau`: the rider stands on the baked coachwork sections
  (top, width and roof width every 26 cm along the body), not the car's
  bounding box, which is roof height from bumper to bumper. Off the roof's
  edge the skin falls 2.2 m per metre, so a slide ends over a door, the
  bonnet or the boot.
- Friction model: the legs try to match the car's acceleration and the
  stick's walk (1.5 m/s, 2.6 running) with a 9/s stance gain. The soles
  push at most 0.62 g on level metal (cos of the slope less on glass),
  against the panel's downhill pull and the wind, 0.0048 v² m/s² (air
  density, 0.6 m² drag area, 75 kg). Beyond that the rider slides.
- Flung off faster than 4.5 m/s over the road, the rider goes ragdoll.
- `humans.set{floor = velocity}`: the gait and the motion response
  subtract the floor's velocity, or a rider on a parked-then-moving car
  runs on the spot at the car's speed.
- `balance` pose: arms out to the sides, elbows bent, chest over the
  feet, knees giving with `t`.

## Measured (tests/parkour.rs)

`ride_a_car_roof_until_hard_braking_throws_the_rider_off`: a vault from
the side lands on the Comet's roof skin 1.31 m above `car.pos`. A second
seat drives off at 0.6 throttle: after 4.5 s the car is 33.3 m on at
16.6 m/s (60 km/h) and the rider is still at the middle of the roof
(z -0.21 m). Full braking then slides them over the bonnet and they go
down. At full throttle from standstill the Comet pulls 7.4 m/s², more
than 0.62 g: the rider slides backwards off the boot within 2 s, which is
right for that launch.

## Mistakes on the way

- The first version added the car's motion twice (once through the spot
  under the soles and once through the rider's own velocity): the rider
  drifted backwards 2.6 m during a gentle launch with no slip.
- A parked sedan moved away for the test kept its old contact box in
  `impacts` (parked cars are not synced), which pinned the rider in mid
  air at its old bumper.
- Renders showed the rider floating with the knees tucked. The body was at
  the right height (`humans.joint`); the vault onto a car never cleared
  `inAir` and the landing timer only counted down off the car, so the
  reactive motion kept the jump tuck.

Pictures: project file `humans-animation/auto-surfen.jpg`.

## Climbing on instead of hurdling (follow-up)

Joep: the climb onto the car looked strange and the legs went far too
high. The car used the fence vault, which tucks both knees to the chest.
It now has its own `mount` pose (`humans/climb.rs`): walk up to the edge,
both palms down on it, the leading knee up and that foot set on top, push
up over it, and the trailing foot steps up beside it. Onto something
chest high, such as a roof from the side, the arms lift the body first so
the knee comes up later and less far. `deck.find` now prefers the lower
step (bonnet or boot) over the roof. `support.y` carries the ground height
under the feet so the trailing foot stays on the street until it pushes
off. The balance crouch no longer sinks the feet into the roof: the body
is lifted until the lower ankle is back at its standing height.
