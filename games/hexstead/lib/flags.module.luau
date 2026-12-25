--!strict
-- What carries a player's colour and face on the island: a banner at each
-- of their villages, the sail of their own ship, and a tall standard on the
-- beach that rises for whoever is on turn and stands over the winner.
-- Every cloth has a round medallion with the player's Splitscreen Club
-- picture, and under it an emblem (one shape per seat, so colours are never
-- the only difference).
local face = require("kit/face")
local Mk = require("lib/mk")
local Pool = require("lib/pool")
local v = vector.create

local F = {}

local CREAM, GOLD, WOOD = "#f2e6c6", "#c99a3a", "#4a3423"
local AWAY = v(0, -500, 0)
local TAU = math.pi * 2
local DROP = 26 -- metres the standard sinks when the turn passes

-- A player's colour as dyed cloth: a little deeper than on the screen.
local function dye(color: string): string
	return Mk.mix(color, "#200804", 0.36)
end

-- ------------------------------------------------------------ emblems

-- The outline of each seat's emblem: its radius (0..1) at angle a, up = 0.
local EMBLEMS: { (a: number) -> number } = {
	function(a) -- a hex tile
		local k = (a + math.pi / 6) % (math.pi / 3) - math.pi / 6
		return 0.8 * math.cos(math.pi / 6) / math.cos(k)
	end,
	function(a) return 0.62 + 0.3 * math.cos(a * 4) end, -- a clover
	function(a) -- a five-pointed star
		local k = math.abs((a / TAU * 5 + 0.5) % 1 - 0.5) * 2
		return 0.95 - 0.55 * k
	end,
	function(a) return 0.82 / (math.abs(math.cos(a)) + math.abs(math.sin(a)) * 1.35) end, -- a diamond
	function(a) return 0.72 + 0.17 * math.cos(a * 9) end, -- a sun
	function(a) return 0.58 + 0.3 * math.cos(a * 3) end, -- a trefoil
}

-- ------------------------------------------------------------ cloth

-- How a cloth of w x h hangs: its depth and its normal at (x, y).
local function folds(w: number, h: number, full: number)
	local function z(x: number, y: number): number
		local down = -y / h
		local fold = math.sin(x / w * 11 + 0.6) * 0.022 * w * (0.35 + down) + math.sin(down * 5 + x / w * 3) * 0.02 * w
		return fold * (if full > 0 then 0.4 else 1) + full * math.cos(x / w * math.pi * 0.9) * math.sin(math.min(down, 1) * math.pi)
	end
	local function N(x: number, y: number): vector
		local e = 0.01 * w
		return vector.normalize(v(z(x - e, y) - z(x + e, y), z(x, y - e) - z(x, y + e), 2 * e))
	end
	return z, N
end

-- The medallion of a cloth: how far down its middle is, and its radius.
local function medallion(w: number, h: number, tail: number): (number, number)
	return -(h - tail * 0.5) * 0.45, w * 0.35
end

-- A cloth of w x h hanging from (0, 0, 0), front to +z, with a pointed foot
-- (`tail` metres), a cream border and the medallion. `belly` blows it out
-- like a sail. Drawn on both sides.
function F.cloth(m, at: vector, w: number, h: number, tail: number, color: string, seat: number, belly: number?)
	local z, N = folds(w, h, belly or 0)
	local function P(x: number, y: number, lift: number): vector return at + v(x, y, z(x, y) + lift) end
	-- One quad of the cloth, front and back, with the folds' own normals.
	local function patch(x1: number, y1: number, x2: number, y2: number, x3: number, y3: number, x4: number, y4: number, c: string, lift: number, finish: number)
		for side = 1, -1, -2 do
			local a, b, d, e = P(x1, y1, lift * side), P(x2, y2, lift * side), P(x3, y3, lift * side), P(x4, y4, lift * side)
			local na, nb, nd, ne = N(x1, y1) * side, N(x2, y2) * side, N(x3, y3) * side, N(x4, y4) * side
			if side > 0 then
				m:smooth(a, b, d, e, na, nb, nd, ne, c, finish)
			else
				m:smooth(a, e, d, b, na, ne, nd, nb, c, finish)
			end
		end
	end
	local function foot(x: number): number return -h + tail * math.abs(x) / (w / 2) end
	local function sheet(half: number, top: number, inset: number, c: string, lift: number)
		local nx, ny = 8, 6
		for i = 0, nx - 1 do
			local x1, x2 = (i / nx * 2 - 1) * half, ((i + 1) / nx * 2 - 1) * half
			local f1, f2 = foot(x1) + inset, foot(x2) + inset
			for j = 0, ny - 1 do
				local u1, u2 = j / ny, (j + 1) / ny
				patch(x1, top + (f1 - top) * u2, x2, top + (f2 - top) * u2, x2, top + (f2 - top) * u1, x1, top + (f1 - top) * u1, c, lift, Mk.CLOTH)
			end
		end
	end
	sheet(w / 2, 0, 0, CREAM, 0.004 * w)
	sheet(w * 0.445, -0.04 * w, 0.07 * w, dye(color), 0.014 * w)
	-- The medallion: a gold rim and a cream field behind the picture.
	local cy, r = medallion(w, h, tail)
	local function ring(shape: (a: number) -> number, r1: number, r2: number, c: string, lift: number, finish: number, n: number, steps: number)
		for k = 0, n - 1 do
			local a1, a2 = k / n * TAU, (k + 1) / n * TAU
			local s1, s2 = shape(a1), shape(a2)
			local x1, y1, x2, y2 = math.sin(a1), math.cos(a1), math.sin(a2), math.cos(a2)
			-- A wide disc takes two steps from the middle, to follow the folds.
			for q = 0, steps - 1 do
				local i, o = r1 + (r2 - r1) * q / steps, r1 + (r2 - r1) * (q + 1) / steps
				if i > 0 then
					patch(x1 * i * s1, cy + y1 * i * s1, x2 * i * s2, cy + y2 * i * s2, x2 * o * s2, cy + y2 * o * s2, x1 * o * s1, cy + y1 * o * s1, c, lift, finish)
				else
					patch(0, cy, 0, cy, x2 * o * s2, cy + y2 * o * s2, x1 * o * s1, cy + y1 * o * s1, c, lift, finish)
				end
			end
		end
	end
	local function round(_: number): number return 1 end
	ring(round, r * 0.9, r, GOLD, 0.034 * w, Mk.GLOSSY, 24, 1)
	ring(round, 0, r * 0.92, CREAM, 0.028 * w, Mk.CLOTH, 24, 2)
	-- The seat's emblem in the foot of the cloth.
	cy = (cy - r - h) / 2 + 0.01 * w
	ring(EMBLEMS[(seat - 1) % #EMBLEMS + 1], 0, w * 0.105, CREAM, 0.03 * w, Mk.CLOTH, 36, 1)
end

-- ------------------------------------------------------------ pictures

-- The player's picture lies on the medallion as a mesh of its own, front
-- and back, bent like the cloth. Seat i shows picture slot i; the standard
-- has a slot for itself.
local GRID = 6
local STANDARD_SLOT = 7

local function picture(at: vector, w: number, h: number, tail: number, belly: number): buffer
	local z, N = folds(w, h, belly)
	local cy, r = medallion(w, h, tail)
	local size = r * 1.86
	local one = (GRID + 1) * (GRID + 1) * 32
	local out = buffer.create(one * 2)
	for k, side in { 1, -1 } do
		local data = face.data(function(u: number, q: number): (vector, vector)
			local x, y = (u - 0.5) * size * side, cy + (0.5 - q) * size
			return at + v(x, y, z(x, y) + 0.05 * w * side), N(x, y) * side
		end, GRID, GRID)
		buffer.copy(out, (k - 1) * one, data)
	end
	return out
end

local function picture_indices(): { number }
	local flat = face.disc(1, 1) -- the kit's own order of a quad's corners
	local out = {}
	for side = 0, 1 do
		for j = 0, GRID - 1 do
			for i = 0, GRID - 1 do
				local a = side * (GRID + 1) * (GRID + 1) + j * (GRID + 1) + i + 1
				local corner = { a, a + 1, a + GRID + 1, a + GRID + 2 }
				for _, k in flat.indices do table.insert(out, corner[k]) end
			end
		end
	end
	return out
end

-- Slot `slot`'s picture on cloth `id`, which is drawn at `size`.
local function pin(id: number, slot: number, kind: string, data: buffer, size: number): number
	local pic = Pool.mesh(`face{slot}{kind}`, data, { face = slot, roughness = 0.85, radius = 40, indices = picture_indices }, { tag = "face" })
	world.set_parent(pic, id)
	-- A child does not take its parent's size.
	world.set(pic, { pos = v(0, 0, 0), size = size })
	return pic
end

-- Whose picture a seat shows: a person's own, or a robot in the seat's colour.
local function who(p, bot: boolean): any
	return if p.bot or bot or p.id <= 0 then p.color else p.id
end

-- Put everyone's picture in their slot (`left`: seats a bot took over).
function F.faces(isl, left)
	for i, p in isl.g.players do players.show_face(i, who(p, left[tostring(p.id)] == true)) end
	isl.left = left
end

-- A village's banner: pole, width and height of the cloth.
local POLE, WIDTH, HEIGHT = 10.5, 3.8, 5
local banner_picture, sail_picture

-- A banner on a pole: the cloth hangs in front of it from a crossbar.
function F.banner(pole: number, w: number, h: number, color: string, seat: number)
	local m = Mk.new()
	local thick = w * 0.035
	m:cylinder(v(0, 0, 0), thick * 1.3, thick, pole, 7, WOOD, Mk.WOOD)
	m:ball(v(0, pole, 0), thick * 2.4, 1.2, GOLD, seat, Mk.GLOSSY)
	local y = pole - w * 0.12
	m:box(v(0, y, thick * 2), v(w * 1.12, thick * 1.5, thick * 1.5), 0, WOOD, Mk.WOOD)
	for s = -1, 1, 2 do m:ball(v(s * w * 0.57, y - thick * 0.6, thick * 2), thick * 1.4, 1, GOLD, seat + s, Mk.GLOSSY) end
	local at = v(0, y, thick * 3 + w * 0.04)
	F.cloth(m, at, w, h, w * 0.3, color, seat)
	banner_picture = banner_picture or picture(at, w, h, w * 0.3, 0)
	return m
end

-- ------------------------------------------------------------ the island's

-- Everything in a seat's colours is drawn once per island, as packed
-- vertices: `isl.colours[seat]` = { banner, sail }. One closure per step.
function F.steps(isl): { () -> () }
	isl.colours = {}
	local out = {}
	for i, p in isl.g.players do
		isl.colours[i] = {}
		table.insert(out, function() isl.colours[i].banner = F.banner(POLE, WIDTH, HEIGHT, p.color, i):pack_mesh() end)
		table.insert(out, function()
			local m = Mk.new()
			m:box(v(0, 0, -0.1), v(8.6, 0.25, 0.25), 0, WOOD, Mk.WOOD)
			F.cloth(m, v(0, 0, 0.1), 7.8, 8.4, 0.5, p.color, i, 1.3)
			sail_picture = sail_picture or picture(v(0, 0, 0.1), 7.8, 8.4, 0.5, 1.3)
			isl.colours[i].sail = m:pack_mesh()
		end)
	end
	return out
end

-- The banner of a village: it stands at `at` in the village and rises with
-- it. A town's is taller.
function F.village(isl, piece, seat: number, at: vector, town: boolean)
	local id = Mk.show(isl.colours[seat].banner, { solid = false, tag = "flag" }, false, "banner")
	world.set_parent(id, piece.id)
	local size = if town then 1.35 else 1
	world.set(id, { pos = at, size = size })
	piece.flag = { id = id, size = size, picture = pin(id, seat, "banner", banner_picture, size), at = piece.at + at, phase = (at.x * 3.1 + piece.at.x) % TAU }
end

-- A ship's sail, with its picture: { sail, picture }.
function F.sail(isl, seat: number): (number, number)
	local id = Mk.show(isl.colours[seat].sail, { solid = false, tag = "flag" }, false, "sail")
	return id, pin(id, seat, "sail", sail_picture, 1)
end

function F.unhang(piece)
	Pool.remove(piece.flag.picture)
	Pool.remove(piece.flag.id)
	piece.flag = nil
end

-- The standard stands on the beach beside the dice, for the seat on turn.
local STANDARD = 2.3 -- times a village's banner
local standard: any = nil

-- Meshes for a whole game: a banner for each of the 27 villages at most, and
-- pictures for all of a seat's villages and its ship.
function F.reserve(isl, seats: number, villages: number)
	local data = isl.colours[1].banner
	standard = { id = Mk.show(data, { pos = AWAY, size = STANDARD, solid = false, tag = "standard" }, false, "banner"), seat = 0, up = 0, at = AWAY }
	Pool.reserve(Mk.key(data, false, "banner"), 28)
	pin(standard.id, STANDARD_SLOT, "banner", banner_picture, STANDARD)
	for i = 1, seats do
		for kind, n in { banner = villages, sail = 1 } do
			local d = if kind == "banner" then banner_picture else sail_picture
			-- One made and given back, so the pool knows the kind.
			if not isl.g.players[i] or kind == "banner" then Pool.remove(pin(standard.id, i, kind, d, 1)) end
			Pool.reserve(`face{i}{kind}`, n)
		end
	end
end

-- The world was cleared, the standard with it.
function F.reset() standard = nil end

-- A new island: nobody's standard is up yet.
function F.lower()
	if standard then standard.seat, standard.up = 0, 0 end
end

-- Where the pictures on the banners are: { at, radius } in metres, so the
-- overlay can leave them free.
function F.pictures(isl): { { at: vector, r: number } }
	local cy, r = medallion(WIDTH, HEIGHT, WIDTH * 0.3)
	local up = POLE - WIDTH * 0.12 + cy
	local out = {}
	for _, p in isl.pieces do
		if p.flag then table.insert(out, { at = p.flag.at + v(0, up * p.flag.size, 0), r = r * p.flag.size }) end
	end
	if standard and standard.up == 1 then table.insert(out, { at = standard.at + v(0, up * STANDARD, 0), r = r * STANDARD }) end
	return out
end

-- ------------------------------------------------------------ tick

-- Banners hang loose on their poles and swing round to the camera, so the
-- people on the couch always see whose they are.
local function facing(at: vector, eye: vector, t: number, phase: number): vector
	local yaw = math.atan2(eye.x - at.x, eye.z - at.z)
	return v(math.sin(t * 1.7 + phase) * 0.035, yaw + math.sin(t * 0.8 + phase) * 0.16, math.sin(t * 1.1 + phase * 2) * 0.02)
end

-- `seat` is on turn (0: nobody); `crown` is where the winner's standard
-- goes instead of the beach.
function F.tick(isl, dt: number, t: number, eye: vector, seat: number, crown: vector?)
	for _, p in isl.pieces do
		if p.flag then world.set(p.flag.id, { rot = facing(p.flag.at, eye, t, p.flag.phase) }) end
	end
	-- The old standard sinks into the sand before the next one rises.
	local s = standard
	local spot = crown or isl.at + v(isl.t.spit.x - 13, 0.6, isl.t.spit.z - 6)
	if s.seat ~= seat or s.at ~= spot then
		s.up = math.max(0, s.up - dt / 0.45)
		if s.up == 0 then
			s.seat, s.at = seat, spot
			if seat > 0 then
				Pool.redraw(s.id, isl.colours[seat].banner)
				local p = isl.g.players[seat]
				players.show_face(STANDARD_SLOT, who(p, (isl.left or {})[tostring(p.id)] == true))
			end
		end
	elseif seat > 0 then
		s.up = math.min(1, s.up + dt / 0.9)
	end
	local rise = 1 - (1 - s.up) ^ 3
	world.set(s.id, { pos = if s.up > 0 then s.at - v(0, DROP * (1 - rise), 0) else AWAY, rot = facing(s.at, eye, t, 1) })
end

return F
