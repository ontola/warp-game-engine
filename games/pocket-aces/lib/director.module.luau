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
	d.anchor = nil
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
	if kind == "study" and seats[d.subject] then
		-- Hold the lens by the other player's eyeline. Never parent the
		-- camera to a moving head: a small nod should read in the shot.
		local s = seats[d.subject]
		local head = s.head or (s.pos + v(0, 1.2, 0))
		d.anchor = d.anchor or head
		local centre = lerp(d.anchor, head, 0.18)
		local front = -s.dir
		local side = v(front.z, 0, -front.x)
		local other = seats[d.partner]
		local lateral = if other then vector.dot(other.pos - s.pos, side) else 0
		local sign = if math.abs(lateral) < 0.15 then (if d.variant == 0 then -1 else 1)
			elseif lateral > 0 then 1 else -1
		local angle = sign * lerp(0.55, 0.41, t)
		local line = front * math.cos(angle) + side * math.sin(angle)
		local cam = centre + line * lerp(1.23, 1.12, t) + v(0, 0.042, 0)
		-- Leave space on the side they look into, and below the jaw for the hand.
		local target = centre + front * 0.075 + side * sign * 0.104 - v(0, 0.059, 0)
		return cam, target, 22
	elseif kind == "close" or kind == "winner" or kind == "react" then
		local s = seats[d.subject]
		if s then
			local head = s.head or (s.pos + v(0, 1.2, 0))
			local inward = -s.dir
			local side = v(inward.z, 0, -inward.x)
			local lean = if d.variant == 0 then 1 elseif d.variant == 1 then -1 else 0.4
			-- At a bend in the rail, share the frame with a neighbour.
			-- Across the table, favour the active player and leave look room.
			local partner = seats[d.partner]
			if partner and partner ~= s and kind ~= "winner" then
				local other = partner.head or partner.pos + v(0, 1.2, 0)
				local span = other - head
				if vector.magnitude(span) < 2.05 and vector.dot(s.dir, partner.dir) > -0.6 then
					local axis = vector.normalize(v(span.x, 0, span.z))
					local normal = v(axis.z, 0, -axis.x)
					if vector.dot(normal, inward) < 0 then normal = -normal end
					local middle = (head + other) * 0.5
					local cam = middle + normal * lerp(2.22, 2.05, t) + axis * lerp(0.12, 0.34, t)
					return cam + v(0, 0.05, 0), middle - axis * 0.07 - v(0, 0.20, 0), 38
				end
				lean = if vector.dot(span, side) > 0 then -1 else 1
			end
			local cam = head + inward * lerp(1.92, 1.68, t) + side * lean * lerp(0.74, 0.61, t)
			local target = head - side * lean * 0.16
			return cam + v(0, 0.16, 0), v(target.x, felt + 0.26, target.z), 35
		end
	elseif kind == "bet" then
		-- Frame the face and the stack together. Anchor the
		-- camera to the chair so it doesn't bob as the player leans in.
		local s = seats[d.subject]
		if s then
			local inward = -s.dir
			local side = v(inward.z, 0, -inward.x)
			local cam = s.pos + inward * 2.12 + side * lerp(0.85, 0.73, t)
			return cam + v(0, felt + 0.82, 0), s.pos + inward * 0.46 + v(0, felt + 0.16, 0), 38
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
	elseif kind == "chips" then
		-- Stay below the shades, with both rails and the pot in view.
		return v(lerp(-0.15, 0.15, t), 2.46, 1.18), v(0, felt, 0.10), 48
	elseif kind == "board" then
		-- Centre the cards already dealt. Approach from above so the
		-- pips and corner indices stay legible on the actual felt.
		local count = math.clamp(d.variant, 3, 5)
		local mid = (count - 5) * 0.0475
		local slide = lerp(-0.047, 0.047, t)
		local rise = 0.43 + (count - 3) * 0.054
		return v(mid + slide, felt + rise, 0.16), v(mid + slide * 0.24, felt, -0.08), 31
	elseif kind == "dealer" then
		local cam = v(lerp(0.9, 0.6, t), 1.55, lerp(1.6, 1.35, t))
		return cam, v(0, 1.05, -room.R - 0.4), 30
	end
	-- Wide: a slow crane round the table.
	if #seats > 2 then
		-- Keep the foreground players below the betting line as we pan.
		local a = math.rad(lerp(-3.5, 3.5, t) + (d.variant - 1))
		local radius = lerp(2.82, 2.64, t)
		return v(math.sin(a) * radius, lerp(2.73, 2.68, t), math.cos(a) * radius), v(0, 0.85, -0.10), 40
	end
	local a = math.rad(lerp(-12, 12, t) + (d.variant - 1) * 22)
	local radius = lerp(3.05, 2.82, t)
	local cam = v(math.sin(a) * radius, lerp(2.02, 1.87, t), math.cos(a) * radius)
	return cam, v(0, 0.94, -0.16), 39
end

function D.tick(d, dt: number)
	d.t += dt
end

function D.done(d): boolean
	return d.t >= d.len
end

return D
