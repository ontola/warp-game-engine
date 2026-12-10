--!strict
-- Rider and bike physics in track space (s along the run, d across, y up),
-- plus what happens in a crash: the bike tumbles as a ball, the rider as a
-- ragdoll of fifteen points held together by sticks.

local Rng = require("lib/rng")

local floor, abs, sin, cos, tan, sqrt, exp, max, min = math.floor, math.abs, math.sin, math.cos, math.tan, math.sqrt, math.exp, math.max, math.min
local atan, atan2, pi, huge = math.atan, math.atan2, math.pi, math.huge
local vec = vector.create
local vdot, vmag, vnorm = vector.dot, vector.magnitude, vector.normalize
local ZERO = vec(0, 0, 0)
local UP = vec(0, 1, 0)

local G = 9.81
local RIDER_RADIUS = 0.35
local CRASH_MIN = 1.1 -- A crash lasts at least this long...
local CRASH_MAX = 2.8 -- ...and gives up waiting for you to stop sliding after this.
local INVULNERABLE = 1.3
local GRIP = 18.0 -- Sideways grip on dirt, m/s². Corner faster and you skid.
local RADIUS = 0.45 -- Each bike is two of these circles, front and back.
local HALF_LENGTH = 0.65
local AXLE = 0.6 -- Front axle height above the ground, m.
local WHEEL_REACH = 0.35 -- How far in front of the front axle the tyre reaches.
local BRAKE_LOCK = 0.8 -- Firm trigger pressure locks wheel rotation.
local ROCK_PERCH = 0.12 -- Riding this high on a rock counts as being on top of it.
local ROCK_ROLL_ON = 3.0 -- Land on a rock slower than this and you tip off it, m/s.
local ROCK_STALL = 1.5 -- Below this speed on top of a rock you can't balance, m/s.
local WHEELBASE_M = 2.15
local CORRIDOR = 26.0
local SCALE = 2.2 -- The rider model is drawn this much larger than life.
local COS40 = cos(40 * pi / 180)

-- Chance in crashes (which way you topple, how the bike spins). It never
-- feeds back into where anyone ends up racing differently between machines:
-- one generator, used in a fixed order.
local rng = Rng.new(7)

local function clamp(x: number, lo: number, hi: number): number
	return if x < lo then lo elseif x > hi then hi else x
end
local function lerp(a: number, b: number, t: number): number
	return a + (b - a) * t
end
local function smoothstep(a: number, b: number, x: number): number
	local t = clamp((x - a) / (b - a), 0, 1)
	return t * t * (3 - 2 * t)
end
local function sign(x: number): number
	return if x > 0 then 1 elseif x < 0 then -1 else 0
end
local function move_toward(a: number, b: number, step: number): number
	if abs(b - a) <= step then return b end
	return a + sign(b - a) * step
end
local function wrap_pi(a: number): number
	if a >= -pi and a < pi then return a end
	return (a + pi) % (2 * pi) - pi
end

-- ── Tumble ──────────────────────────────────────────────────────────────────
-- A body thrown in a crash: a ball that falls, bounces, slides with Coulomb
-- friction and spins. Positions are kept relative to where the crash began
-- (`os`, `oy`, `od`), as (s, y, d) vectors.

local function tumble_new(os: number, oy: number, od: number, p: vector, v: vector, radius: number, bounce: number, mu: number): any
	return { os = os, oy = oy, od = od, p = p, v = v, spin = ZERO, radius = radius, bounce = bounce, mu = mu, grounded = false, rest = 0.0, hit = 0.0 }
end

local function push_off_obstacles(t: any, c: any)
	local p = t.p
	local s, d = t.os + p.x, t.od + p.z
	local y = t.oy + p.y
	for _, o in c.obstacles_near(s) do
		local gs, gd = s - o.s, d - o.d
		local reach = o.r + t.radius * 0.7
		local d2 = gs * gs + gd * gd
		if d2 <= reach * reach and y - o.y <= o.h + t.radius then
			local dist = sqrt(d2)
			local nx, nz = gs / max(dist, 0.001), gd / max(dist, 0.001)
			s, d = o.s + nx * reach, o.d + nz * reach
			local v = t.v
			local into = v.x * nx + v.z * nz
			if into < 0.0 then
				t.hit = max(t.hit, -into)
				t.v = vec((v.x - nx * into * 1.35) * 0.8, v.y, (v.z - nz * into * 1.35) * 0.8)
			end
		end
	end
	t.p = vec(s - t.os, p.y, d - t.od)
end

local function tumble_step(t: any, c: any, dt: number)
	t.hit = 0.0
	local v = t.v - vec(0, G * dt, 0)
	local p = t.p
	local s, d = t.os + p.x, t.od + p.z
	-- Water drags hard; you wallow to a stop.
	if c.water_depth(s, d) > 0.25 and t.oy + p.y < c.water_level(s) + t.radius then v *= exp(-3.5 * dt) end
	p += v * dt
	s, d = t.os + p.x, t.od + p.z
	local ground = c.height(s, d) + t.radius - t.oy
	t.grounded = p.y <= ground + 0.02
	if p.y <= ground then
		local gs, gd = c.gradient(s, d)
		local n = vnorm(vec(-gs, 1.0, -gd))
		p = vec(p.x, ground, p.z)
		local vn = vdot(v, n)
		local vt = v - n * vn
		if vn < 0.0 then
			local hit = -vn
			t.hit = hit
			-- The normal impulse also sets how much friction can take off.
			local speed = vmag(vt)
			vt *= max(0.0, speed - t.mu * hit) / max(speed, 0.001)
			vn = if hit > 1.2 then hit * t.bounce else 0.0
			-- Hitting the ground knocks the spin down and turns some of the
			-- slide into rolling end over end.
			local roll = vec(vmag(vt) / t.radius, 0.0, 0.0)
			t.spin = (t.spin + (roll - t.spin) * 0.25) * (if hit > 1.2 then 0.75 else 1.0)
		end
		v = vt + n * vn
		t.spin *= exp(-2.5 * dt)
	end
	t.p = p
	t.v = v
	push_off_obstacles(t, c)
	t.rest = if t.grounded and vmag(t.v) < 0.6 then t.rest + dt else 0.0
end

-- ── Ragdoll ─────────────────────────────────────────────────────────────────

local PELVIS, CHEST, HEAD, SHOULDER_L, SHOULDER_R, ELBOW_L, ELBOW_R, HAND_L, HAND_R = 1, 2, 3, 4, 5, 6, 7, 8, 9
local HIP_L, HIP_R, KNEE_L, KNEE_R, FOOT_L, FOOT_R = 10, 11, 12, 13, 14, 15

-- The rest pose in rider model units (x left, y up, z forward), stood on the
-- pedals. The rider's body parts are drawn around the same points.
local POSE = {
	vec(0, 0.92, -0.2), vec(0, 1.3, 0.06), vec(0, 1.5, 0.12),
	vec(0.17, 1.24, 0.05), vec(-0.17, 1.24, 0.05),
	vec(0.33, 1.06, 0.17), vec(-0.33, 1.06, 0.17),
	vec(0.31, 0.96, 0.41), vec(-0.31, 0.96, 0.41),
	vec(0.1, 0.92, -0.2), vec(-0.1, 0.92, -0.2),
	vec(0.16, 0.66, 0.1), vec(-0.16, 0.66, 0.1),
	vec(0.13, 0.4, -0.03), vec(-0.13, 0.4, -0.03),
}
local RADII = { 0.12, 0.13, 0.13, 0.08, 0.08, 0.06, 0.06, 0.05, 0.05, 0.08, 0.08, 0.07, 0.07, 0.07, 0.07 }
-- Torso and head form a rigid frame; arms and legs hang off it.
local STICKS = {
	{ PELVIS, CHEST }, { CHEST, SHOULDER_L }, { CHEST, SHOULDER_R }, { SHOULDER_L, SHOULDER_R },
	{ PELVIS, HIP_L }, { PELVIS, HIP_R }, { HIP_L, HIP_R }, { SHOULDER_L, HIP_L }, { SHOULDER_R, HIP_R },
	{ SHOULDER_L, HIP_R }, { SHOULDER_R, HIP_L }, { PELVIS, SHOULDER_L }, { PELVIS, SHOULDER_R },
	{ CHEST, HIP_L }, { CHEST, HIP_R },
	{ CHEST, HEAD }, { SHOULDER_L, HEAD }, { SHOULDER_R, HEAD },
	{ SHOULDER_L, ELBOW_L }, { ELBOW_L, HAND_L }, { SHOULDER_R, ELBOW_R }, { ELBOW_R, HAND_R },
	{ HIP_L, KNEE_L }, { KNEE_L, FOOT_L }, { HIP_R, KNEE_R }, { KNEE_R, FOOT_R },
}
-- Elbows and knees can't fold flat: hands and feet keep this share of the
-- straight-limb reach.
local FOLD = { { SHOULDER_L, HAND_L }, { SHOULDER_R, HAND_R }, { HIP_L, FOOT_L }, { HIP_R, FOOT_R } }
local ITERATIONS = 8
local SPLAT_SPEED = 3.5 -- A point hitting harder than this bleeds a little.
local NPTS = #POSE

local function rag_update_body(r: any, dt: number)
	local sum, before = ZERO, ZERO
	local pts, prev = r.pts, r.prev
	for i = 1, NPTS do
		sum += pts[i]
		before += prev[i]
	end
	r.p = sum / NPTS
	r.v = (sum - before) / NPTS / dt
	r.grounded = r.touching >= 3
	r.rest = if r.grounded and vmag(r.v) < 0.6 then r.rest + dt else 0.0
end

-- The bike's ground point is the origin; `psi` its heading, `vel` the speed
-- the rider is thrown with and `flip` how fast they pitch over the bars.
local function ragdoll_new(os: number, oy: number, od: number, psi: number, pitch: number, vel: vector, flip: number, scale: number): any
	local r = tumble_new(os, oy, od, ZERO, vel, 0.55, 0.15, 0.75)
	local fwd = vec(cos(psi), 0.0, sin(psi))
	local left = vec(sin(psi), 0.0, -cos(psi))
	local f2 = fwd * cos(pitch) + UP * sin(pitch)
	local u2 = UP * cos(pitch) - fwd * sin(pitch)
	local dt = 1.0 / 120.0
	local pelvis = POSE[PELVIS]
	local pts, prev, rad, len, fold = {}, {}, {}, {}, {}
	for i = 1, NPTS do
		local q = POSE[i]
		local at = (f2 * q.z + u2 * q.y + left * q.x) * scale
		-- Pitching over the bars: the higher up, the faster forward.
		local rel = (q - pelvis) * scale
		local spin = fwd * (rel.y * flip) - UP * (rel.z * flip)
		local jitter = vec(rng.range(-0.6, 0.6), rng.range(-0.3, 0.6), rng.range(-0.6, 0.6))
		pts[i] = at
		prev[i] = at - (vel + spin + jitter) * dt
		rad[i] = RADII[i] * scale
	end
	for k, st in STICKS do
		len[k] = vmag(POSE[st[1]] - POSE[st[2]]) * scale
	end
	for k, f in FOLD do
		fold[k] = vmag(POSE[f[1]] - POSE[f[2]]) * scale * 0.55
	end
	r.pts, r.prev, r.rad, r.len, r.fold = pts, prev, rad, len, fold
	r.splats = {} -- {s, y, d, size}, newest last.
	r.splat_wait = 0.0
	r.touching = 0
	r.ground = table.create(NPTS, 0)
	r.normal = table.create(NPTS, false)
	rag_update_body(r, dt)
	return r
end

local function rag_constrain(r: any)
	local pts, len, fold = r.pts, r.len, r.fold
	for k, st in STICKS do
		local a, b = st[1], st[2]
		local delta = pts[b] - pts[a]
		local dist = max(vmag(delta), 0.0001)
		local fix = delta * (0.5 * (dist - len[k]) / dist)
		pts[a] += fix
		pts[b] -= fix
	end
	for k, f in FOLD do
		local a, b = f[1], f[2]
		local delta = pts[b] - pts[a]
		local dist = max(vmag(delta), 0.0001)
		if dist < fold[k] then
			local fix = delta * (0.5 * (dist - fold[k]) / dist)
			pts[a] += fix
			pts[b] -= fix
		end
	end
end

-- Ground and obstacles. Friction takes off as much sideways motion as the
-- push out of the ground allows (Coulomb), so a body slides on steep ground
-- and stops on gentle ground.
local function rag_collide(r: any, c: any, dt: number, final: boolean)
	local pts, prev, rad, ground_t, normal_t = r.pts, r.prev, r.rad, r.ground, r.normal
	local os, oy, od = r.os, r.oy, r.od
	local near = c.obstacles_near(os + pts[PELVIS].x)
	-- Only the few obstacles within reach of the body matter.
	local close: { any } = {}
	local ps, pd = os + r.p.x, od + r.p.z
	for _, o in near do
		local gs, gd = ps - o.s, pd - o.d
		local reach = o.r + 3.0
		if gs * gs + gd * gd < reach * reach then table.insert(close, o) end
	end
	if final then r.touching = 0 end
	local mu, bounce = r.mu, r.bounce
	for i = 1, NPTS do
		local q = pts[i]
		local ground = ground_t[i] + rad[i]
		if q.y < ground then
			local n = normal_t[i]
			if not n then
				local gs, gd = c.gradient(os + q.x, od + q.z)
				n = vnorm(vec(-gs, 1.0, -gd))
				normal_t[i] = n
			end
			local push = (ground - q.y) * n.y
			local moved = q - prev[i]
			local into = -vdot(moved, n)
			q += n * push
			local slide = moved + n * into
			local sl = vmag(slide)
			local keep = max(0.0, sl - mu * (push + max(0.0, into))) / max(sl, 0.0001)
			-- Bounce a little of the impact back; the rest is soaked up.
			prev[i] = q - slide * keep - n * (max(0.0, into) * bounce)
			if final then
				r.touching += 1
				local speed = max(0.0, into) / dt
				r.hit = max(r.hit, speed)
				if speed > SPLAT_SPEED and r.splat_wait <= 0.0 and #r.splats < 8 then
					table.insert(r.splats, { s = os + q.x, y = oy + ground - rad[i], d = od + q.z, size = clamp(speed / 9.0, 0.35, 1.0) })
					r.splat_wait = 0.15
				end
			end
		end
		for _, o in close do
			local gs, gd = os + q.x - o.s, od + q.z - o.d
			local reach = o.r + rad[i]
			local d2 = gs * gs + gd * gd
			if d2 <= reach * reach and q.y - ground_t[i] <= o.h + rad[i] then
				local dist = max(sqrt(d2), 0.0001)
				local nx, nz = gs / dist, gd / dist
				q = vec(o.s + nx * reach - os, q.y, o.d + nz * reach - od)
				if final then
					local speed = -((q.x - prev[i].x) * nx + (q.z - prev[i].z) * nz) / dt
					r.hit = max(r.hit, speed)
				end
			end
		end
		pts[i] = q
	end
end

local function ragdoll_step(r: any, c: any, dt: number)
	r.hit = 0.0
	r.splat_wait = max(0.0, r.splat_wait - dt)
	local pts, prev = r.pts, r.prev
	local os, oy, od = r.os, r.oy, r.od
	local gravity = vec(0.0, -G * dt * dt, 0.0)
	local wet = c.water_depth(os + pts[PELVIS].x, od + pts[PELVIS].z) > 0.25
	local damp = if wet then 0.95 else 0.998
	for i = 1, NPTS do
		local cur = pts[i]
		local vel = (cur - prev[i]) * damp
		prev[i] = cur
		pts[i] = cur + vel + gravity
	end
	-- Sampling the mountain is the costly part, so do it once per point per step.
	local ground_t, normal_t = r.ground, r.normal
	for i = 1, NPTS do
		ground_t[i] = c.height(os + pts[i].x, od + pts[i].z) - oy
		normal_t[i] = false
	end
	for k = 1, ITERATIONS do
		rag_constrain(r)
		if k == ITERATIONS / 2 or k == ITERATIONS then rag_collide(r, c, dt, k == ITERATIONS) end
	end
	rag_update_body(r, dt)
end

-- ── Bike ────────────────────────────────────────────────────────────────────

local function bike_new(): any
	return {
		s = 0.0, d = 0.0, y = 0.0,
		v = 0.0, -- Speed along the heading (horizontal), m/s.
		vy = 0.0,
		psi = 0.0, -- Heading relative to the track direction.
		pitch = 0.0, -- Bike pitch, radians, nose up positive.
		lean = 0.0, -- Visual lean into turns.
		grounded = true,
		crashed = false,
		crash_t = 0.0, -- Time since the crash began.
		rider_body = nil, -- In a crash: the rider, thrown clear.
		bike_body = nil, -- In a crash: the bike, skidding on its own.
		invulnerable = 0.0,
		hard_landing = false, -- This step's landing was rough.
		landed = false, -- This step touched down after air time.
		launched = false, -- This step left the ground.
		hopped = false, -- This step's launch was a hop.
		recovered = false, -- This step the rider got back on.
		air_time = 0.0,
		wobble = 0.0,
		shove_s = 0.0, shove_d = 0.0, -- Sideways drift from a hit by another rider, m/s.
		bumped = 0.0, -- Cooldown after a rider hit, so one contact costs once.
		knocked = 0.0, -- This step's hit from another rider, m/s (for sound).
		scrape = 0.0, -- Speed lost against an obstacle this step, m/s (for sound).
		crashes = 0,
		skid = 0.0, -- How hard the tyres are sliding this step, 0..1.
		skid_time = 0.0,
		brake_locked = false,
		placement_id = 0, -- Separates contact trails across respawns.
		crash_reason = "",
		yaw = 0.0, -- Bike twisted away from the direction of travel (in the air).
		severity = 0.0, -- How bad the last landing was; above 1 is a crash.
		impact = 0.0, -- Speed into the ground at the last landing, m/s.
		pinned = 0.0, -- How long we've been stuck against rocks or trees.
		touching = false, -- Leaning on an obstacle this step.
		steer_angle = 0.0, -- Handlebar angle, radians, right positive.
		pedaling = 0.0, -- How hard the rider is pedalling, for the legs.
		surface = 0, -- What the tyres are on (Course surface).
		wet = false,
		stuck_s = 0.0, stuck_d = 0.0, stuck_t = 0.0,
	}
end

local function place(b: any, c: any, s: number, d: number, v: number?)
	b.placement_id += 1
	b.s, b.d = s, d
	b.stuck_s, b.stuck_d, b.stuck_t = s, d, 0.0
	b.pinned = 0.0
	b.shove_s, b.shove_d = 0.0, 0.0
	b.bumped = 0.0
	b.v = v or 0.0
	b.psi = 0.0
	b.yaw = 0.0
	b.y = c.height(s, d)
	local gs = c.gradient(s, d)
	b.vy = b.v * gs
	b.grounded = true
	b.crashed = false
	b.rider_body = nil
	b.bike_body = nil
	b.brake_locked = false
	b.skid = 0.0
	b.wobble = 0.0
end

-- Steering goes through the front wheel, like a real bike: turn the bars by
-- an angle and the bike follows an arc of radius wheelbase / tan(angle), so
-- the turn rate grows with speed and a bike at a standstill can't spin on
-- the spot. Full lock is wide at walking pace and narrows as you go faster.
local function steer_lock(v: number): number
	return lerp(0.9, 0.4, clamp(v / 12.0, 0.0, 1.0))
end

-- How fast full lock turns the bike at speed `v`, rad/s.
local function turn_rate(v: number): number
	return v * tan(steer_lock(v)) / WHEELBASE_M
end

-- World metres to distance along the centreline, off to one side of a bend.
local function path_scale(c: any, s: number, d: number): number
	return 1.0 / max(0.3, 1.0 + c.curvature(s) * d)
end

-- Rounded stones below axle height form part of the riding surface. The tyre
-- radius rounds their shoulder; each axle samples it on its own. Gravity,
-- pedalling and the normal ground contact solve the climb.
local function rock_lift(c: any, s: number, d: number, rocks: { any }, ground: number): number
	local lift = 0.0
	for _, o in rocks do
		local reach = o.r + WHEEL_REACH
		local gs, gd = s - o.s, d - o.d
		local q2 = (gs * gs + gd * gd) / (reach * reach)
		if q2 < 1.0 then
			-- A smooth rounded crown, tangent to the ground at its edge.
			local crown = (o.h + o.y - ground) * (1.0 - q2) * (1.0 - q2)
			if crown > lift then lift = crown end
		end
	end
	return lift
end

-- The low rocks within a wheel's reach of the bike.
local scratch: { any } = {}
local NO_ROCKS: { any } = {}
local function rocks_by(c: any, s: number, d: number): { any }
	local low = c.low_rocks_near(s)
	if #low == 0 then return NO_ROCKS end
	table.clear(scratch)
	for _, o in low do
		local gs, gd = s - o.s, d - o.d
		local reach = o.r + WHEEL_REACH + HALF_LENGTH + 0.2
		if gs * gs + gd * gd < reach * reach then table.insert(scratch, o) end
	end
	return scratch
end

local function riding_height(b: any, c: any, s: number, d: number, rocks: { any }): number
	local ground = c.height(s, d)
	if #rocks == 0 then return ground end
	local ax, ay = cos(b.psi) * HALF_LENGTH, sin(b.psi) * HALF_LENGTH
	local front = rock_lift(c, s + ax, d + ay, rocks, ground)
	local rear = rock_lift(c, s - ax, d - ay, rocks, ground)
	return ground + (front + rear) * 0.5
end

local function riding_gradient(b: any, c: any, rocks: { any }): (number, number)
	local e = 0.08
	return (riding_height(b, c, b.s + e, b.d, rocks) - riding_height(b, c, b.s - e, b.d, rocks)) / (2.0 * e),
		(riding_height(b, c, b.s, b.d + e, rocks) - riding_height(b, c, b.s, b.d - e, rocks)) / (2.0 * e)
end

-- How bad a touchdown is; above the course's crash limit you go down. What
-- puts you down is the angle, not the bump: legs soak up the impact (only a
-- truly huge one, ~16 m/s into the slope, is too much), but the bike has to
-- meet the ground the way it's pointing. Nose first more than ~35° off the
-- slope and the front wheel digs in and pitches you over; back wheel first
-- is fine up to ~57°; land crooked and the tyres slide sideways, and past
-- ~5 m/s of that they let go. Short hops off bumps you didn't see coming are
-- mostly forgiven.
local function landing_severity(impact: number, pitch_error: number, yaw: number, speed: number, air_time: number?): number
	local hit = max(0.0, impact) / 16.0
	local nose = if pitch_error < 0.0 then -pitch_error / 0.6 else pitch_error / 1.0
	local crooked = speed * sin(min(abs(yaw), pi * 0.5)) / 5.0
	local hop = lerp(0.5, 1.0, smoothstep(0.25, 0.6, air_time or 1.0))
	return max(hit, max(nose, crooked) * hop)
end

-- Rider and bike part ways. What happens next is physics: each is thrown
-- with the speed it had, the rider over the bars if the bike stopped dead.
-- `push` is added to both (s, up, d), m/s.
local function crash(b: any, reason: string, push: vector?)
	b.brake_locked = false
	b.skid = 0.0
	b.crash_reason = reason
	b.crashed = true
	b.crash_t = 0.0
	b.crashes += 1
	local vel = vec(b.v * cos(b.psi), b.vy, b.v * sin(b.psi))
	local flat = vec(vel.x, 0.0, vel.z)
	local rider_vel, bike_vel = vel, vel
	if reason == "obstacle" or reason == "face" then
		-- The bike stops; you don't. Over the bars and up.
		rider_vel = vel * 0.95 + UP * (1.5 + vmag(flat) * 0.2)
		bike_vel = flat * -0.12 + UP * 1.0
	elseif reason == "landing" then
		rider_vel = vel * 0.9 + UP * 0.8
		bike_vel = vel * 0.75 + UP * 0.5
	elseif reason == "washout" then
		-- The wheels slide out sideways and you go down on your hip.
		local side = vec(-sin(b.psi), 0.0, cos(b.psi)) * sign(if abs(b.lean) > 0.01 then b.lean else 1.0)
		rider_vel = flat * 0.9 + side * 1.5
		bike_vel = flat * 0.8 - side * 1.0
	elseif reason == "stuck" then
		-- Stopped dead: you just tip over to one side.
		local side = vec(-sin(b.psi), 0.0, cos(b.psi)) * (if rng.chance(0.5) then 1.0 else -1.0)
		rider_vel = side * 1.3 + UP * 0.4
		bike_vel = side * -0.4
	elseif reason == "splash" then
		rider_vel = vel * 0.4 + UP * 1.0
		bike_vel = vel * 0.3
	else
		rider_vel = vel * 0.85 + UP * 1.2
		bike_vel = vel * 0.7
	end
	if push then
		rider_vel += push
		bike_vel += push * 0.8
	end
	-- The rider goes limp: a ragdoll, flipping over the bars faster the
	-- harder the bike stopped.
	local flip = vmag(flat - vec(bike_vel.x, 0.0, bike_vel.z)) * 0.35
	b.rider_body = ragdoll_new(b.s, b.y, b.d, b.psi, b.pitch, rider_vel, flip, SCALE)
	b.bike_body = tumble_new(b.s, b.y, b.d, vec(0, 0.45, 0), bike_vel, 0.45, 0.35, 0.55)
	b.bike_body.spin = vec(rng.range(-3.0, 3.0), rng.range(-4.0, 4.0) + b.yaw * 3.0, rng.range(-6.0, 6.0))
	b.grounded = true
	b.vy = 0.0
	b.yaw = 0.0
end

-- The nearest place around (s, d) with no rock or tree within reach, inside
-- the valley. With `ahead`, also looks a little further down the slope.
local STEPS_HERE, STEPS_AHEAD = { 0.0 }, { 0.0, 1.5, 3.0 }
local STEPS_FAR = { 0.0, 2.0, 4.0, 6.0, 8.0, 10.0, 13.0, 16.0, 20.0, 25.0 }
local OFFSETS = { 0.0, -1.5, 1.5, -3.0, 3.0, -4.5, 4.5 }
local OFFSETS_FAR = { 0.0, -1.5, 1.5, -3.0, 3.0, -4.5, 4.5, -7.0, 7.0, -10.0, 10.0, -13.0, 13.0 }
local function clear_spot(c: any, s: number, d: number, ahead: boolean): (number, number)
	local el, er = c.edges(s)
	local here = clamp(d, el + 1.0, er - 1.0)
	-- Out of a lake or a gorge, look much further: the far bank or the far side.
	local far = c.water_depth(s, d) > 0.2 or c.in_chasm(s, d)
	local steps = if far then STEPS_FAR elseif ahead then STEPS_AHEAD else STEPS_HERE
	local offsets = if far then OFFSETS_FAR else OFFSETS
	for _, ds in steps do
		local ps = s + ds
		local near = c.obstacles_near(ps)
		for _, dd in offsets do
			local pd = clamp(here + dd, el + 1.0, er - 1.0)
			local clear = c.water_depth(ps, pd) < 0.1 and not c.in_chasm(ps, pd)
			if clear then
				for _, o in near do
					local gs, gd = o.s - ps, o.d - pd
					local reach = o.r + 1.0
					if gs * gs + gd * gd < reach * reach then
						clear = false
						break
					end
				end
			end
			if clear then return ps, pd end
		end
	end
	return s, here
end

local function step_crashed(b: any, c: any, dt: number)
	b.crash_t += dt
	local rb, bb = b.rider_body, b.bike_body
	ragdoll_step(rb, c, dt)
	tumble_step(bb, c, dt)
	-- The bike is what's left on the course: it carries the rider's place in
	-- the race until they're back on it.
	local bp, bv = bb.p, bb.v
	b.s = bb.os + bp.x
	b.d = clamp(bb.od + bp.z, -CORRIDOR - 9.0, CORRIDOR + 9.0)
	bb.p = vec(bp.x, bp.y, b.d - bb.od)
	b.y = bb.oy + bp.y - bb.radius
	b.v = sqrt(bv.x * bv.x + bv.z * bv.z)
	if b.v > 0.3 then b.psi = clamp(atan2(bv.z, max(bv.x, 0.05)), -1.45, 1.45) end
	local still = rb.rest > 0.35 and bb.rest > 0.2
	if b.crash_t < CRASH_MIN or (not still and b.crash_t < CRASH_MAX) then return end
	-- Back on the bike on the trail, level with where you came down (a bit
	-- further on if you were stuck), pointing along it, clear of rocks and trees.
	local at = b.s + (if b.crash_reason == "stuck" then 4.0 else 1.0)
	b.s, b.d = clear_spot(c, at, c.trail_d(at), false)
	b.psi = clamp(atan2(c.trail_d(b.s + 3.0) - c.trail_d(b.s), 3.0), -1.0, 1.0)
	b.v = 4.0
	b.vy = 0.0
	b.y = c.height(b.s, b.d)
	b.crashed = false
	b.grounded = true
	b.pitch = 0.0
	b.yaw = 0.0
	b.invulnerable = INVULNERABLE
	b.rider_body = nil
	b.bike_body = nil
	b.recovered = true
	b.placement_id += 1
end

local function land(b: any, c: any, ground: number, rocks: { any })
	local gs, gd = riding_gradient(b, c, rocks)
	gs *= path_scale(c, b.s, b.d)
	local along = gs * cos(b.psi) + gd * sin(b.psi)
	local slope = atan(along)
	local path = atan2(b.vy, max(b.v, 0.1))
	local speed = sqrt(b.v * b.v + b.vy * b.vy)
	local impact = speed * sin(slope - path)
	b.impact = impact
	b.severity = landing_severity(impact, b.pitch - slope, b.yaw, speed, b.air_time)
	b.y = ground
	b.grounded = true
	b.landed = true
	if b.invulnerable <= 0.0 and b.severity > c.crash_limit then
		crash(b, "landing")
		return
	end
	local on_rock = ground - c.height(b.s, b.d) > ROCK_PERCH
	-- Project the incoming velocity onto the final contact direction. v is
	-- horizontal speed: storing tangent speed here adds energy on every slope.
	local next_psi = wrap_pi(b.psi + b.yaw * 0.3)
	local next_along = gs * cos(next_psi) + gd * sin(next_psi)
	b.v = max(0.0, (b.v * cos(next_psi - b.psi) + b.vy * next_along) / (1.0 + next_along * next_along))
	if b.severity > 0.6 * c.crash_limit then
		-- Rough: you stay on, but it costs speed and you wobble.
		b.hard_landing = true
		b.v *= lerp(0.8, 0.45, clamp((b.severity / c.crash_limit - 0.6) / 0.4, 0.0, 1.0))
		b.wobble = 0.6
	end
	-- Landing crooked turns you a little towards where the bike points.
	b.psi = next_psi
	b.yaw = 0.0
	b.vy = b.v * next_along
	b.pitch = atan(next_along)
	-- Come down on a boulder with no speed left to roll off it and you don't
	-- get to perch there: the bike tips off the rock and you go down at once.
	if on_rock and b.v < ROCK_ROLL_ON and b.invulnerable <= 0.0 then crash(b, "landing") end
end

local function collide_obstacles(b: any, c: any)
	if b.invulnerable > 0.0 then return end
	local hx, hy = cos(b.psi), sin(b.psi)
	for _, o in c.obstacles_near(b.s) do
		local ds, dd = o.s - b.s, o.d - b.d
		local r = o.r + RIDER_RADIUS
		local d2 = ds * ds + dd * dd
		-- Low rocks hold the tyres up through riding_height; they are never a wall.
		if d2 <= r * r and not o.low and b.y - o.y - o.h <= 0.0 then
			local above = b.y - o.y - o.h
			local dist = sqrt(d2)
			local tree = o.kind == "tree"
			-- Dropping out of the air onto the top of a big boulder: there's
			-- no riding off that, you crash on it.
			if not tree and not b.grounded and b.vy < 0.0 and above > -0.6 and dist < o.r then
				crash(b, "landing")
				return
			end
			local nx, ny = ds / max(dist, 0.001), dd / max(dist, 0.001)
			-- What throws you over the bars is the front wheel catching:
			-- hitting something taller than the axle nearly head-on, so the
			-- wheel stops dead while you keep going. Clip it at an angle and
			-- you glance off.
			local fx, fy = o.s - (b.s + hx * HALF_LENGTH), o.d - (b.d + hy * HALF_LENGTH)
			local fl = sqrt(fx * fx + fy * fy)
			local toward = if fl > 0.0001 then (hx * fx + hy * fy) / fl else 1.0
			local catches = fl < o.r + WHEEL_REACH and toward > COS40
			-- Trees don't give: ride into a trunk at speed, from any angle or
			-- out of the air, and you go down. Only a slow brush is let off.
			if tree then
				local into = (hx * nx + hy * ny) * b.v
				if into > 2.5 * c.crash_limit or (b.v > 7.0 * c.crash_limit and into > 0.0) then
					crash(b, "obstacle")
					return
				end
			end
			if catches then
				local closing = toward * b.v
				-- A trunk stops the wheel at walking pace; a rounded boulder
				-- the wheel can partly climb, the less the lower it is.
				local limit = (if tree then 2.5 else lerp(7.0, 2.5, clamp((o.h - AXLE) / 1.2, 0.0, 1.0))) * c.crash_limit
				if closing > limit then
					crash(b, "obstacle")
					return
				end
			end
			-- Otherwise you scrape along it. A bike can't be turned by what
			-- it touches, so the heading stays; you're pushed clear and lose
			-- the part of your speed that went into it.
			b.touching = true
			b.touch_kind = o.kind
			b.s -= nx * (r - dist)
			b.d -= ny * (r - dist)
			local into = max(0.0, hx * nx + hy * ny) * b.v
			local lost = min(b.v, into * 1.2)
			b.v -= lost
			b.scrape = max(b.scrape, lost)
			b.wobble = max(b.wobble, 0.3)
		end
	end
end

-- `steer` (-1..1, right positive), `pedal` (0..1), `brake` (0..1), `hop`
-- (pressed this step). In the air brake lifts the nose.
local function step(b: any, c: any, steer: number, pedal: number, brake: number, hop: boolean, dt: number)
	b.hard_landing = false
	b.landed = false
	b.launched = false
	b.hopped = false
	b.recovered = false
	b.skid = 0.0
	b.scrape = 0.0
	b.knocked = 0.0
	b.brake_locked = false
	b.invulnerable = max(0.0, b.invulnerable - dt)
	b.wobble = max(0.0, b.wobble - dt)
	b.bumped = max(0.0, b.bumped - dt)
	if b.crashed then
		step_crashed(b, c, dt)
		return
	end
	steer = clamp(steer, -1.0, 1.0)
	pedal = clamp(pedal, 0.0, 1.0)
	brake = clamp(brake, 0.0, 1.0)
	b.pedaling = pedal
	b.brake_locked = brake >= BRAKE_LOCK
	if b.brake_locked then
		pedal = 0.0
		b.pedaling = 0.0
	end
	if b.wobble > 0.0 then
		steer += sin(b.wobble * 23.0) * 0.5
		pedal = 0.0
	end
	local k = c.curvature(b.s)
	local scale = path_scale(c, b.s, b.d)
	local face = 0.0
	local rocks = rocks_by(c, b.s, b.d)
	if b.grounded then
		local gs, gd = riding_gradient(b, c, rocks)
		gs *= scale
		local kind = c.surface(b.s, b.d, sqrt(gs * gs + gd * gd))
		local ground_grip = c.grip_of(kind)
		b.surface = kind
		local wet = ground_grip < 0.58 and c.in_water(b.s, b.d)
		b.wet = wet
		local cp, sp = cos(b.psi), sin(b.psi)
		local along = gs * cp + gd * sp
		local across = -gs * sp + gd * cp
		face = along
		local acc = -G * along / sqrt(1.0 + along * along)
		acc -= 0.12 + (if wet then 6.0 else 0.0)
		acc -= 0.0042 * b.v * b.v
		acc += pedal * 9.0 * clamp((16.0 - b.v) / 6.0, 0.0, 1.0)
		-- Locked rubber slides instead of rolling: strong drag along the bike,
		-- but less grip than a tyre braking just below its traction limit.
		acc -= brake * 18.0 * (0.4 + 0.6 * ground_grip) * (if b.brake_locked then 0.85 else 1.0)
		b.v = max(0.0, b.v + acc * dt)
		local rate = turn_rate(b.v) * (if brake > 0.3 then 1.4 else 1.0)
		-- Grip limits how hard you can turn at speed; braking hard eats into
		-- it. Ask for more and the tyres slide: you scrub speed and run wide.
		local grip = GRIP * ground_grip * (if b.brake_locked then 0.45 else 1.0 - 0.35 * brake) / max(b.v, 1.0)
		local yaw = steer * rate
		if abs(yaw) > grip then
			b.skid = clamp((abs(yaw) - grip) / grip, 0.0, 1.0)
			b.v = max(0.0, b.v - b.skid * 5.0 * dt)
			yaw = sign(yaw) * grip
		end
		if b.brake_locked then b.skid = max(b.skid, clamp(b.v / 2.0, 0.0, 1.0)) end
		b.psi += yaw * dt
		b.steer_angle = lerp(b.steer_angle, steer * steer_lock(b.v), min(1.0, dt * 14.0))
		-- Side slopes pull you down the fall line, so every roll and hollow
		-- needs a bit of counter-steer.
		b.d -= across * 1.4 * dt
		b.pitch = lerp(b.pitch, atan(along), min(1.0, dt * 18.0))
		b.lean = lerp(b.lean, steer * clamp(b.v / 10.0, 0.0, 1.0) * 0.55, min(1.0, dt * 8.0))
	else
		b.air_time += dt
		b.vy -= G * dt
		b.v = max(0.0, b.v - 0.003 * b.v * b.v * dt)
		-- In the air the spinning wheels and the rider keep the bike lined up
		-- with where it's flying. Steering can only nudge it off line a little
		-- (enough to correct a crooked take-off), and it lines up again by
		-- itself.
		b.yaw = move_toward(b.yaw, steer * 0.25, 1.5 * dt)
		-- The bars still turn with the stick, so you can see your input.
		b.steer_angle = lerp(b.steer_angle, steer * steer_lock(b.v), min(1.0, dt * 14.0))
		-- Riders hold the bike nearer level than the arc they fly, ready for
		-- the landing; the nose still drops on a long fall.
		local flight = atan2(b.vy, max(b.v, 0.5)) * 0.55
		b.pitch = lerp(b.pitch, flight, min(1.0, dt * 2.2))
		-- Grabbing the brake in the air lifts the nose for a back-wheel landing.
		b.pitch += brake * 1.6 * dt
		b.lean = lerp(b.lean, steer * 0.3, min(1.0, dt * 4.0))
	end
	-- World heading is theta - psi: when the track turns underneath an
	-- airborne rider, psi increases with theta to preserve their flight line.
	local ds = b.v * cos(b.psi) * scale * dt
	b.s += ds
	b.d += b.v * sin(b.psi) * dt
	b.psi += k * ds
	-- A hit from another rider carries you sideways for a moment, without
	-- turning the bike: the rider's weight moves, the wheels follow.
	if b.shove_s ~= 0.0 or b.shove_d ~= 0.0 then
		b.s += b.shove_s * scale * dt
		b.d += b.shove_d * dt
		local len = sqrt(b.shove_s * b.shove_s + b.shove_d * b.shove_d)
		local keep = max(0.0, len - 6.0 * dt) / len
		b.shove_s *= keep
		b.shove_d *= keep
	end
	if b.s < 0.5 then b.s = 0.5 end
	if b.s > c.total - 1.0 then b.s = c.total - 1.0 end
	-- The stick can point uphill too: keep a full heading.
	b.psi = wrap_pi(b.psi)
	local limit = CORRIDOR + 9.0
	if abs(b.d) > limit then
		b.d = sign(b.d) * limit
		b.psi *= 0.5
		b.v *= 0.97
	end
	rocks = rocks_by(c, b.s, b.d)
	local ground = riding_height(b, c, b.s, b.d, rocks)
	if b.grounded then
		local follow = (ground - b.y) / dt
		local free_y = b.y + (b.vy - G * dt) * dt
		if hop then
			b.vy = max(b.vy, 0.0) * 0.6 + 4.6 + max(b.vy, 0.0) * 0.4
			b.y += b.vy * dt
			b.grounded = false
			b.launched = true
			b.hopped = true
			b.air_time = 0.0
		elseif free_y > ground + 0.01 and follow < b.vy - G * dt then
			-- The ground drops away faster than gravity can follow: airborne.
			b.vy -= G * dt
			b.y = free_y
			b.grounded = false
			b.launched = true
			b.air_time = 0.0
		elseif b.invulnerable <= 0.0 and c.water_depth(b.s, b.d) > 0.5 then
			-- Rode into the deep end.
			crash(b, "splash")
			return
		elseif face > 1.0 and face * b.v > 5.0 * c.crash_limit and b.invulnerable <= 0.0 then
			-- Rode into a bank steeper than 45°: the front wheel stops dead.
			crash(b, "face")
			return
		else
			b.y = ground
			b.vy = follow
		end
	else
		b.y += b.vy * dt
		if b.y <= ground then
			land(b, c, ground, rocks)
			if b.crashed then return end
		end
	end
	b.touching = false
	collide_obstacles(b, c)
	if b.crashed then return end
	if not b.grounded then b.skid = 0.0 end
	b.skid_time = if b.skid > 0.05 then b.skid_time + dt else 0.0
	-- Wedged in a pocket of rocks: hop off and walk the bike out. Same when
	-- you've ground to a halt on a bank without braking.
	local stalled = b.grounded and b.v < 0.8 and brake < 0.1
	-- Stopped on top of a boulder is never a place to wait: tip off it quickly.
	local perched = b.grounded and b.v < ROCK_STALL and #rocks > 0 and riding_height(b, c, b.s, b.d, rocks) - c.height(b.s, b.d) > ROCK_PERCH
	if (b.touching and b.v < 4.5) or stalled or perched then
		b.pinned += dt
	else
		b.pinned = max(0.0, b.pinned - dt * 2.0)
	end
	-- Rocking back and forth in a thicket without getting anywhere counts too.
	local ms, md = b.s - b.stuck_s, b.d - b.stuck_d
	if ms * ms + md * md > 2.25 or (brake > 0.3 and b.v < 0.3) then
		b.stuck_s, b.stuck_d, b.stuck_t = b.s, b.d, 0.0
	else
		b.stuck_t += dt
	end
	if (b.pinned > (if perched then 0.4 elseif b.touching then 1.0 else 2.0) or b.stuck_t > 3.0) and b.invulnerable <= 0.0 then
		-- Truly stuck, or stopped dead: a bike can't stand up by itself, so
		-- you topple over, and get going again on clear ground past whatever
		-- held you.
		b.pinned = 0.0
		b.stuck_t = 0.0
		crash(b, "stuck")
	end
end

-- A hit from another rider: it knocks you off balance. You lose some speed,
-- the bike lurches to the side you were hit towards and the bars wobble for a
-- moment. A hit alone never puts you down. `hit` is the closing speed, m/s;
-- (`as`, `ad`) the direction you're pushed in.
local function knock(b: any, hit: number, as: number, ad: number)
	if b.crashed or b.invulnerable > 0.0 then return end
	b.bumped = 0.4
	b.knocked = max(b.knocked, hit)
	b.wobble = max(b.wobble, clamp(0.25 + hit * 0.07, 0.25, 0.9))
	b.v *= 1.0 - clamp(hit * 0.035, 0.03, 0.25)
	local side = as * -sin(b.psi) + ad * cos(b.psi)
	b.lean = clamp(b.lean + side * clamp(hit * 0.06, 0.08, 0.45), -0.7, 0.7)
end

-- Two riders touching: each bike is two circles, front and back.
local SIDES = { -1.0, 1.0 }
local function collide(ba: any, bb: any)
	if abs(ba.y - bb.y) > 1.2 then return end
	if abs(ba.s - bb.s) > 3.0 or abs(ba.d - bb.d) > 3.0 then return end
	local cax, cay = cos(ba.psi), sin(ba.psi)
	local cbx, cby = cos(bb.psi), sin(bb.psi)
	local best = huge
	local nx, ny = 0.0, 1.0
	for _, sa in SIDES do
		for _, sb in SIDES do
			local dx = (bb.s + cbx * HALF_LENGTH * sb) - (ba.s + cax * HALF_LENGTH * sa)
			local dy = (bb.d + cby * HALF_LENGTH * sb) - (ba.d + cay * HALF_LENGTH * sa)
			local dist = sqrt(dx * dx + dy * dy)
			if dist < best then
				best = dist
				if dist > 0.001 then
					nx, ny = dx / dist, dy / dist
				else
					nx, ny = 0.0, 1.0
				end
			end
		end
	end
	local overlap = RADIUS * 2.0 - best
	if overlap <= 0.0 then return end
	ba.s -= nx * overlap * 0.5
	ba.d -= ny * overlap * 0.5
	bb.s += nx * overlap * 0.5
	bb.d += ny * overlap * 0.5
	local vax, vay = cax * ba.v + ba.shove_s, cay * ba.v + ba.shove_d
	local vbx, vby = cbx * bb.v + bb.shove_s, cby * bb.v + bb.shove_d
	local closing = (vax - vbx) * nx + (vay - vby) * ny
	-- Bikes that touch always drift apart, so they can't hook into each other
	-- and grind to a halt side by side.
	local pa = max(0.0, 1.2 + (ba.shove_s * nx + ba.shove_d * ny))
	ba.shove_s -= nx * pa
	ba.shove_d -= ny * pa
	local pb = max(0.0, 1.2 - (bb.shove_s * nx + bb.shove_d * ny))
	bb.shove_s += nx * pb
	bb.shove_d += ny * pb
	if closing <= 0.0 then return end
	-- The hit itself goes sideways, into both riders' balance, not into a
	-- head-on stop. It costs once per contact.
	if ba.bumped > 0.0 and bb.bumped > 0.0 then return end
	-- Half of the hit trades speed along each bike's heading (a rear-ender
	-- slows you and speeds them up), the rest becomes sideways drift.
	local impulse = closing * 0.75
	ba.v = max(0.0, ba.v - impulse * 0.5 * (nx * cax + ny * cay))
	bb.v = max(0.0, bb.v + impulse * 0.5 * (nx * cbx + ny * cby))
	ba.shove_s -= nx * impulse * 0.5
	ba.shove_d -= ny * impulse * 0.5
	bb.shove_s += nx * impulse * 0.5
	bb.shove_d += ny * impulse * 0.5
	if closing > 1.0 then
		knock(ba, closing, -nx, -ny)
		knock(bb, closing, nx, ny)
	end
end

-- Hit by something big (a car, a bear): off the bike and thrown along with
-- it. `push` is added to rider and bike (s, up, d), m/s.
local function struck(b: any, push: vector, reason: string)
	if b.crashed or b.invulnerable > 0.0 then return end
	local s, y, d = b.s, b.y, b.d
	crash(b, reason, push)
	-- That hurts: blood where you were hit, and a smear where you were thrown.
	local fl = max(sqrt(push.x * push.x + push.z * push.z), 0.0001)
	table.insert(b.rider_body.splats, { s = s, y = y, d = d, size = 1.0 })
	table.insert(b.rider_body.splats, { s = s + push.x / fl * 1.3, y = y, d = d + push.z / fl * 1.3, size = 0.6 })
end

return {
	new = bike_new,
	place = place,
	step = step,
	crash = crash,
	collide = collide,
	knock = knock,
	struck = struck,
	clear_spot = clear_spot,
	steer_lock = steer_lock,
	turn_rate = turn_rate,
	path_scale = path_scale,
	landing_severity = landing_severity,
	riding_height = riding_height,
	rocks_by = rocks_by,
	POSE = POSE,
	RADII = RADII,
	NPTS = NPTS,
	G = G,
	SCALE = SCALE,
	HALF_LENGTH = HALF_LENGTH,
	RADIUS = RADIUS,
	GRIP = GRIP,
	AXLE = AXLE,
	CRASH_MIN = CRASH_MIN,
	CRASH_MAX = CRASH_MAX,
	INVULNERABLE = INVULNERABLE,
	PELVIS = PELVIS, CHEST = CHEST, HEAD = HEAD, SHOULDER_L = SHOULDER_L, SHOULDER_R = SHOULDER_R,
	ELBOW_L = ELBOW_L, ELBOW_R = ELBOW_R, HAND_L = HAND_L, HAND_R = HAND_R,
	HIP_L = HIP_L, HIP_R = HIP_R, KNEE_L = KNEE_L, KNEE_R = KNEE_R, FOOT_L = FOOT_L, FOOT_R = FOOT_R,
}
