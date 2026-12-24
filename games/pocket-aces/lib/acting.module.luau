--!strict
-- Public choreography only. Never read a rank, suit, hand strength or the
-- bot RNG here. Replaying a hand with different pockets must look identical.
local room = require("lib/room")
local rules = require("lib/rules")
local v = vector.create
local A = {}

-- A reserved regular, a challenger, a slow reader, a fidget, a listener
-- and a raconteur. Only bots decide when to check their own cards.
local styles = {
	{ pace = 8.7, lean = 0.13, grin = 0.22, tilt = -0.07, delay = 0.16 },
	{ pace = 6.2, lean = 0.19, grin = 0.69, tilt = 0.11, delay = 0.25 },
	{ pace = 10.4, lean = 0.06, grin = 0.36, tilt = 0.06, delay = 0.49 },
	{ pace = 4.9, lean = 0.21, grin = 0.18, tilt = -0.12, delay = 0.08 },
	{ pace = 7.6, lean = 0.12, grin = 0.40, tilt = 0.08, delay = 0.38 },
	{ pace = 9.1, lean = 0.04, grin = 0.85, tilt = -0.09, delay = 0.31 },
}

local function smooth(x)
	x = math.clamp(x, 0, 1)
	return x * x * (3 - 2 * x)
end

function A.bot_peek(stage, k, n, t)
	local s = styles[k]
	local since = t - stage.deal - 0.6 - 0.11 * (n + k) - 2.4 * s.delay
	-- Brief first read, then an occasional reminder on a long street.
	return since >= 0 and since % (8 + s.pace) < 1.15 + s.delay
end

function A.neighbour(k, n)
	return if k > n / 2 then k - 1 else k + 1
end

function A.event(stage, seat, t, action)
	stage.last = seat
	stage.since = t
	-- A separate stream seeded by the public deal time. The wait belongs
	-- to the whole table and survives a new hand or a change of seats.
	if not stage.nextLook then
		stage.rng = 1 + math.floor(t * 60 + 0.5)
		stage.nextLook = t + rules.rand_int(stage, 14, 24)
		stage.nextVariant = rules.rand_int(stage, 1, 6)
	end
	stage.lookAt = nil
	stage.wager = action == "raise" or action == "all-in"
	stage.check = action == "check"
	stage.fold = action == "fold"
end

-- An attack, hold, and release. A blink has a much faster attack than
-- a smile; the little dip after a nod has almost no hold.
local function beat(t, start, attack, hold, release)
	local u = t - start
	return smooth(u / attack) * smooth((attack + hold + release - u) / release)
end

local function follow(x, goal, speed, dt)
	return x + (goal - x) * (1 - math.exp(-speed * dt))
end

-- Alternate a jaw stroke, a sceptical look, a lopsided smile, a double
-- nod, a small shake and a held breath. Repeat visits to a seat differ.
local function thought(stage, own, busy, t)
	if not own then return 0, 0 end
	if not stage.lookAt then
		-- Let the deal, board, or last bet settle. Spend the wait only
		-- when someone actually performs a gesture, once at most per turn.
		local settle = if stage.last == 0 then 4.65 elseif stage.board then 4.9 else 1.35
		if busy or t < stage.nextLook or t - stage.since < settle then return 0, 0 end
		stage.lookAt = t
		stage.variant = stage.nextVariant
		stage.nextVariant = 1 + (stage.variant - 1 + rules.rand_int(stage, 1, 5)) % 6
		stage.nextLook = t + rules.rand_int(stage, 26, 46)
	end
	return stage.variant, t - stage.lookAt
end

-- Only public cues enter here. The eye target jumps between fixations.
-- The neck follows longer glances, not every shift from eye to eye.
function A.play(stage, actor, k, seats, turn, looking, push, folded, winner, t, dt)
	local s = styles[k]
	local p = stage.people[k]
	if not p then
		p = { yaw = 0, pitch = 0, eye = 0, down = 0, lift = 0, smile = 0, brow = 0 }
		stage.people[k] = p
	end
	local own = k == turn
	local last = k == stage.last
	local elapsed = t - stage.since - s.delay
	local sign = if s.tilt > 0 then 1 else -1
	local which, u = thought(stage, own, looking or push > 0 or p.lift > 0, t)
	local consider = beat(u, 0, 0.36, 1.18, 0.60)
	local doubt = if which == 2 then consider else 0
	local amused = if which == 3 then consider else 0
	local nod = if which == 4 then beat(u, 0.2, 0.15, 0.04, 0.23) + 0.51 * beat(u, 0.64, 0.13, 0, 0.19) else 0
	local shake = if which == 5 then beat(u, 0.27, 0.2, 0.51, 0.43) * math.sin((u - 0.27) * 8.6) else 0
	local hold = if which == 6 then consider else 0

	-- Eyes lead the hand. Curl the cards up only once the fingers arrive.
	-- A second tap can reverse the gesture anywhere along the same path.
	p.read = math.clamp((p.read or 0) + dt * (if looking then 2.85 else -3.4), 0, 1)
	local peek = smooth(p.read / 0.56)
	local touch = smooth(p.read / 0.59)
	p.lift = smooth((p.read - 0.51) / 0.49)
	-- A bet, a peek or the end of the turn releases the hand. Never
	-- restart halfway through a stroke if the phone closes immediately.
	if looking or push > 0 then p.busy = t end
	local free = not p.busy or t - p.busy > u
	local rub = which == 1 and free
	local chin = if rub then beat(u, 0.24, 0.64, 1.46, 0.64) else 0
	p.chin = math.max(chin, (p.chin or 0) - dt * (if push > 0 then 6 else 3.2))
	if rub then
		p.stroke = -0.75 + 1.60 * beat(u, 0.88, 0.38, 0.07, 0.34) + 1.1 * beat(u, 1.69, 0.24, 0.09, 0.31)
	end

	local a = seats[k]
	local function angle_to(point)
		local delta = point - a.chair
		return math.clamp(math.atan2(-vector.dot(delta, a.side), -vector.dot(delta, a.dir)), -1.35, 1.35)
	end
	local target = if own then stage.last else turn
	if target == k or not seats[target] then target = A.neighbour(k, #seats) end
	local other = seats[target]
	local face = angle_to(other.chair)
	local pot = angle_to(v(0, 0, 0.08))
	local chips = angle_to(other.bet)
	-- React to money crossing the line, then look back at the bettor.
	-- Watchers take their cues at different times. Never look at a rank.
	local seen = turn > 0 and stage.last > 0 and not last
	local stake = if seen and stage.wager then beat(elapsed, 0.05, 0.10, 0.37, 0.12) else 0
	local board = if stage.board then beat(elapsed, 0.12, 0.13, 1.9, 0.29) else 0
	local surprise = if seen and stage.wager and own then 0.16 * beat(elapsed, 0.24, 0.15, 0.25, 0.55) else 0
	local acknowledge = if seen and stage.check and own then 0.35 * beat(elapsed, 0.26, 0.16, 0.02, 0.29) else 0
	local settle = if last and stage.fold then beat(elapsed, 0.03, 0.48, 0.41, 0.65) else 0
	local phase = (t + k * 1.77) % (s.pace + 6)
	local pause = beat(phase, 1.3, 0.14, 0.63 + s.delay, 0.14)
	-- The wager already drew our gaze to the chips. Stay with the
	-- bettor through the reaction instead of checking the pot twice.
	local inspect = if own and not stage.wager then beat(u, 0.16, 0.10, 0.46, 0.10) else 0
	local read = if turn == 0 then 0.38 + pause * 0.5
		elseif own then 0.21 + 0.79 * math.max(0.55 * beat(elapsed, 0.63, 0.11, 0.96, 0.2),
			beat(u, 0.81, 0.10, 1.62, 0.12), pause)
		else 0.58 + 0.42 * beat(elapsed, 0.52, 0.15, 0.81, 0.34) - 0.44 * pause
	read *= (1 - math.max(board, inspect, settle, push))
	local aim = pot + (face - pot) * read
	local down = 0.018 + (0.44 - 0.018) * (1 - read)
	aim += (chips - aim) * stake
	down += (0.29 - down) * stake
	-- Fix on the two eyes with uneven holds, briefly dart to the hands.
	local fix = (t * (0.62 + s.delay) + k * 0.73) % 3.7
	local shift = if fix < 1.05 then -0.021 elseif fix < 1.46 then 0.029 elseif fix < 2.81 then 0.008 else -0.031
	local scan = 0.55 * beat(phase, 3.02, 0.06, 0.27, 0.08) * read
	local sideLook = (chips - aim) * scan
	local reserve = 1 - peek
	local faceAim = aim * (1 - p.chin * 0.54)
	aim = faceAim * reserve + 0.22 * peek
	down = down * reserve + 0.79 * peek
	local headYaw = aim * 0.82 + 0.071 * shake * reserve
	local headPitch = down * 0.66 + (0.093 * nod + 0.073 * acknowledge + 0.048 * p.chin - 0.052 * surprise) * reserve
	p.yaw = follow(p.yaw, headYaw, 6.3, dt)
	p.pitch = follow(p.pitch, headPitch, 7.8, dt)
	p.eye = follow(p.eye, aim + (sideLook + shift + (face - faceAim) * p.chin * 0.37) * reserve, 36, dt)
	p.down = follow(p.down, down + 0.215 * scan * reserve, 33, dt)

	local relief = if winner then beat(elapsed, 0.08, 0.55, 3.95, 1.5) else 0
	local friendly = if last and stage.check then 0.22 * beat(elapsed, 0.13, 0.28, 0.35, 0.49) else 0
	local grin = 0.07 * s.grin + 0.82 * relief + s.grin * (0.48 * amused + 0.46 * friendly)
	local arch = sign * (0.86 * surprise + 0.82 * doubt - 0.40 * amused + 0.19 * p.chin)
	p.smile = follow(p.smile, grin * reserve, 5, dt)
	p.brow = follow(p.brow, arch * reserve, 11, dt)
	p.lids = 0.25 * doubt + 0.17 * p.chin + 0.10 * hold + 0.11 * settle
	p.smirk = sign * (0.87 * amused + 0.38 * friendly + 0.26 * relief) * reserve
	p.tension = math.max(0.55 * hold, 0.24 * doubt, 0.32 * settle)
	local lean = s.lean + 0.021 * math.sin(t * 0.81 + k) + 0.09 * peek + 0.077 * p.chin
		- 0.045 * surprise - 0.039 * hold - (if folded then 0.10 else 0)
	local tilt = s.tilt * (0.27 + p.smile + 0.78 * doubt - 0.32 * surprise)
	-- To the music: a light nod for whoever only waits. The one who thinks,
	-- bets, reads cards or takes a chin rub sits still. No card decides it.
	local m = music.groove()
	local idle = if own or looking or push > 0 or p.lift > 0 or p.chin > 0.05 then 0 else 1
	p.dance = follow(p.dance or 0, idle, 2.5, dt)
	local sway = m.amount * p.dance * (0.55 + 0.45 * s.grin)
	local dip = (1 - m.phase) * (1 - m.phase) * sway
	tilt += 0.03 * sway * math.cos((m.beats + k) * math.pi)
	lean += 0.012 * dip
	humans.at_table(actor, t + k * 7.3, room.SEAT_H, {
		head = v(p.yaw, p.pitch + 0.05 * dip, tilt),
		eyes = v(math.clamp(p.eye - p.yaw, -0.29, 0.29), p.down - p.pitch, 0),
		lean = lean, smile = p.smile, brow = p.brow, lids = p.lids, smirk = p.smirk, tension = p.tension,
		reach = touch, pinch = p.lift, push = push, chin = p.chin, stroke = p.stroke or 0,
		curve = if math.abs(a.dir.x) > 0.01 then 1 else 0,
	})
end

return A
