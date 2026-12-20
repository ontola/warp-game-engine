--!strict
-- The camera: slow, cinematic shots of the people at the table. Each shot
-- moves a little over its whole length (a dolly in, an arc, a slide along
-- the felt) and cuts to the next; events decide what comes next: a new
-- hand opens wide, a new street looks at the board, whoever is to act gets
-- a close-up, the winner gets one at the showdown. Plain data in `d` so it
-- lives in `state`.
local room = require("lib/room")
local v = vector.create
local D = {}

local function ease(t: number): number
	t = math.clamp(t, 0, 1)
	return t * t * (3 - 2 * t)
end

local function lerp(a, b, t) return a + (b - a) * t end

-- Start shot `kind` for `seconds` (subject: a seat number, when it has one).
function D.cut(d, kind: string, seconds: number, subject: number?, variant: number?)
	d.kind = kind
	d.t = 0
	d.len = seconds
	d.subject = subject
	d.variant = variant or ((d.count or 0) % 3)
	d.count = (d.count or 0) + 1
	d.cut = true
end

-- Where the shot is now: camera position, what it looks at, field of view.
-- `seats[k]` = {pos (chair, floor), dir (outward from the table), head (or nil)}.
function D.frame(d, seats): (vector, vector, number)
	local t = ease(d.t / math.max(0.1, d.len))
	local kind = d.kind
	local felt = room.FELT_Y
	if kind == "close" or kind == "winner" or kind == "react" then
		local s = seats[d.subject]
		if s then
			local head = s.head or (s.pos + v(0, 1.2, 0))
			local inward = -s.dir
			local side = v(inward.z, 0, -inward.x)
			local lean = if d.variant == 0 then 1 elseif d.variant == 1 then -1 else 0.4
			local dist = lerp(1.25, 0.95, t)
			if kind == "react" then dist = lerp(1.5, 1.35, t) end
			local cam = head + inward * dist + side * lean * lerp(0.42, 0.3, t) + v(0, lerp(-0.06, -0.12, t), 0)
			local fov = if kind == "winner" then lerp(30, 24, t) else 28
			return cam, head + v(0, -0.03, 0), fov
		end
	elseif kind == "shoulder" then
		local s = seats[d.subject]
		if s then
			local head = s.head or (s.pos + v(0, 1.2, 0))
			local inward = -s.dir
			local side = v(inward.z, 0, -inward.x)
			local cam = head - inward * 0.42 + side * lerp(0.3, 0.38, t) + v(0, 0.18, 0)
			local look = v(0, felt + 0.02, 0) + inward * lerp(0.1, 0.25, t)
			return cam, look, 38
		end
	elseif kind == "board" then
		local side = if d.variant == 1 then -1 else 1
		local cam = v(lerp(-0.5, 0.5, t) * side, felt + lerp(0.26, 0.2, t), 0.62)
		return cam, v(lerp(-0.12, 0.12, t) * side, felt, -0.08), 32
	elseif kind == "dealer" then
		local cam = v(lerp(0.9, 0.6, t), 1.55, lerp(1.6, 1.35, t))
		return cam, v(0, 1.05, -room.R - 0.4), 30
	end
	-- Wide: a slow crane round the table.
	local a = math.rad(lerp(-18, 18, t) + (d.variant - 1) * 40)
	local radius = lerp(3.6, 3.3, t)
	local cam = v(math.sin(a) * radius, lerp(2.3, 2.1, t), math.cos(a) * radius)
	return cam, v(0, 0.9, -0.1), 40
end

function D.tick(d, dt: number)
	d.t += dt
end

function D.done(d): boolean
	return d.t >= d.len
end

return D
