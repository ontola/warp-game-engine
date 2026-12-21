--!strict
-- Public choreography only. Never read a rank, suit, hand strength or the
-- bot RNG here. Replaying a hand with different pockets must look identical.
local room = require("lib/room")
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

local function pulse(t, duration)
	return smooth(t / 0.31) * smooth((duration - t) / 0.39)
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
	stage.wager = action == "All in" or string.sub(action, 1, 5) == "Raise"
	stage.reach = action ~= "Fold"
end

-- Exchange a look with the person who just acted, then look back across
-- the felt. A folded observer remains part of the conversation.
function A.play(stage, actor, k, seats, turn, looking, push, folded, winner, t, dt)
	local s = styles[k]
	local p = stage.people[k]
	if not p then
		p = { yaw = 0, pitch = 0, eye = 0, down = 0, lift = 0, smile = 0, brow = 0 }
		stage.people[k] = p
	end
	local elapsed = t - stage.since - s.delay
	local age = t - stage.deal
	local own = k == turn
	local last = k == stage.last
	local phase = (t + k * 1.77) % s.pace
	local reach = if last and stage.reach then pulse(elapsed + s.delay, 1.0) else 0
	local target = turn
	if own then target = stage.last end
	local opening = own and stage.last == 0
	if opening then target = A.neighbour(k, #seats) end
	if target == k or not seats[target] then
		target = (k - 1 + math.floor(#seats / 2)) % #seats + 1
	end
	local exchange = if own or last then pulse(elapsed - 0.28, 2.57) else 0
	if opening or (turn > 0 and k == A.neighbour(turn, #seats) and stage.last == 0) then
		exchange = math.max(exchange, pulse(age - 5.38 - s.delay, 2.7))
	end
	-- Eyes lead the hand. Curl the cards up only once the fingers arrive.
	-- A second tap can reverse the gesture anywhere along the same path.
	p.read = math.clamp((p.read or 0) + dt * (if looking then 2.85 else -3.4), 0, 1)
	local peek = smooth(p.read / 0.56)
	local touch = smooth(p.read / 0.59)
	p.lift = smooth((p.read - 0.51) / 0.49)
	local a = seats[k]
	local delta = seats[target].chair - a.chair
	local angle = math.atan2(-vector.dot(delta, a.side), -vector.dot(delta, a.dir))
	local glance = if turn == 0 then 0.32 + 0.56 * pulse(phase - 1, 2.6)
		elseif own then 0.28 + 0.72 * exchange else 1 - 0.76 * pulse(phase - 2.2, 1.8)
	local aim = math.clamp(angle * glance * (1 - peek) + 0.22 * peek, -1.42, 1.42)
	local down = (0.025 + 0.32 * (1 - glance) + 0.23 * math.max(push, reach)) * (1 - peek) + 0.79 * peek
	local grin = if winner then 0.96 else s.grin * (0.16 + 0.84 * math.max(exchange, pulse(phase - 2, 1.8)))
	-- A glance from the other player's eyes to their hands and back.
	-- The head holds its line through these short movements.
	local scan = pulse(phase - 1.72, 0.72) * (1 - peek)
	local shift = 0.049 * math.sin(k * 2.1 + t * 1.83) * (1 - peek)
	local arch = (if s.tilt > 0 then 1 else -1) * pulse(elapsed - 0.36, 1.3) * (if stage.wager then 1 else 0.5)
	local function follow(x, goal, speed) return x + (goal - x) * (1 - math.exp(-speed * dt)) end
	-- Eyes lead, neck catches up. The residual is local to the turned head.
	p.eye = follow(p.eye, aim + shift, 26)
	p.down = follow(p.down, down + 0.18 * scan, 24)
	p.yaw = follow(p.yaw, aim * 0.77, 5.4)
	p.pitch = follow(p.pitch, down * 0.66, 6)
	p.smile = follow(p.smile, grin, 4)
	p.brow = follow(p.brow, arch, 8)
	local lean = s.lean + 0.035 * math.sin(t * 0.81 + k) + 0.09 * peek - (if folded then 0.10 else 0)
	if humans.at_table then
		humans.at_table(actor, t + k * 7.3, room.SEAT_H, {
			head = v(p.yaw, p.pitch, s.tilt * (0.28 + p.smile)),
			eyes = v(p.eye - p.yaw, p.down - p.pitch, 0),
			lean = lean, smile = p.smile, brow = p.brow,
			reach = touch, pinch = p.lift, push = push,
			curve = if math.abs(a.dir.x) > 0.01 then 1 else 0,
			lift = if push > 0 then 0 else 0.08 * reach,
		})
	else
		humans.seated(actor, "chat", t + k * 7.3, p.yaw, reach, room.SEAT_H)
	end
end

return A
