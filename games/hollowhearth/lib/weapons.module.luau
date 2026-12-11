-- A Keeper's tools are cut from stacked strips of card. Pick, blade and
-- arrowheads have scored ridges; each staff carries its own folded pennant.
-- Each model points along +x from the grip; show() turns it to the aim.
-- The meshes are made once per player slot in init (making a mesh later
-- would rebuild the renderer) and hidden until they are held.

local PaperFX = require("lib/paper-fx")
local StageArt = require("lib/stage-cutouts")
local v = vector.create
local cos, sin, atan2, pi = math.cos, math.sin, math.atan2, math.pi

local M = {}
M.SLOTS = 4
-- Bigger than life, so they read at play distance.
local S = 1.3

-- Dyed stock and the unprinted kraft backing.
local KRAFT, UMBER = "#bf8b58", "#76513e"
local SLATE, LINEN, OCHRE = "#808b97", "#e4d7b8", "#d2a24c"
local PULP, STRING, FLETCH = "#e1c192", "#e3ceaa", "#c96d57"
M.GEMS = { [110] = "#efc970", [111] = "#bc6b51", [112] = "#df775a", [113] = "#99cdb5", [114] = "#71b4bf" }

for stage, ink in StageArt.inks do M.GEMS[120 + stage] = ink end

-- One box into a part: centre (x, y, z), size (w, h, d), turned by a round z.
local function box(p: any, x: number, y: number, z: number, w: number, h: number, d: number, a: number?)
	local c, s = cos(a or 0), sin(a or 0)
	local function at(lx: number, ly: number, lz: number)
		return v((x + lx * c - ly * s) * S, (y + lx * s + ly * c) * S, (z + lz) * S)
	end
	local hw, hh, hd = w / 2, h / 2, d * 0.26
	local faces = {
		{ v(c, s, 0), { { hw, -hh, -hd }, { hw, hh, -hd }, { hw, hh, hd }, { hw, -hh, hd } } },
		{ v(-c, -s, 0), { { -hw, -hh, hd }, { -hw, hh, hd }, { -hw, hh, -hd }, { -hw, -hh, -hd } } },
		{ v(-s, c, 0), { { -hw, hh, -hd }, { -hw, hh, hd }, { hw, hh, hd }, { hw, hh, -hd } } },
		{ v(s, -c, 0), { { -hw, -hh, hd }, { -hw, -hh, -hd }, { hw, -hh, -hd }, { hw, -hh, hd } } },
		{ v(0, 0, 1), { { -hw, -hh, hd }, { hw, -hh, hd }, { hw, hh, hd }, { -hw, hh, hd } } },
		{ v(0, 0, -1), { { hw, -hh, -hd }, { -hw, -hh, -hd }, { -hw, hh, -hd }, { hw, hh, -hd } } },
	}
	for _, f in faces do
		local b = #p.positions
		for _, q in f[2] do
			table.insert(p.positions, at(q[1], q[2], q[3]))
			table.insert(p.normals, f[1])
		end
		for _, i in { 1, 2, 3, 1, 3, 4 } do table.insert(p.indices, b + i) end
	end
end

-- Models: a list of {look, {boxes}}; a box is {x, y, z, w, h, d, angle?}.
local MODELS = {
	pick = {
		{ KRAFT, { { 0.18, 0, 0, 0.62, 0.05, 0.05 } } },
		{ SLATE, {} }, -- folded points
	},
	blade = {
		{ UMBER, { { -0.02, 0, 0, 0.16, 0.045, 0.045 } } },
		{ OCHRE, { { 0.07, 0, 0, 0.04, 0.2, 0.06 } } },
		{ LINEN, {} }, -- creased blade
	},
	staff = {
		{ KRAFT, { { 0.25, 0, 0, 1.15, 0.045, 0.045 }, { -0.36, 0, 0, 0.06, 0.06, 0.06 } } },
		{ OCHRE, { { 0.82, 0.06, 0, 0.18, 0.025, 0.025, 0.5 }, { 0.82, -0.06, 0, 0.18, 0.025, 0.025, -0.5 },
			{ 0.82, 0, 0.06, 0.18, 0.025, 0.025 }, { 0.7, 0, 0, 0.05, 0.08, 0.08 } } },
	},
	gun = {
		{ SLATE, { { 0.36, 0.04, 0, 0.62, 0.045, 0.045 }, { 0.66, 0.075, 0, 0.03, 0.025, 0.02 } } },
		{ KRAFT, { { 0.18, 0.0, 0, 0.42, 0.07, 0.05 }, { -0.1, -0.06, 0, 0.26, 0.1, 0.05, -0.45 } } },
		{ OCHRE, { { 0.02, 0.07, 0, 0.06, 0.05, 0.03, 0.4 }, { 0.02, -0.05, 0, 0.08, 0.02, 0.04 }, { 0.5, 0.04, 0, 0.03, 0.06, 0.06 } } },
	},
	bow = {
		{ KRAFT, {} }, -- limbs, filled below
		{ PULP, { { 0, 0, 0, 0.06, 0.12, 0.05 } } },
	},
	arrow = {
		{ PULP, { { 0.0, 0, 0, 0.7, 0.024, 0.024 } } },
		{ SLATE, {} }, -- triangular arrowhead
		{ FLETCH, {} }, -- paper vanes
	},
}
-- The bow: limbs bent back from the grip in an arc, tips curved forward.
do
	local limbs = MODELS.bow[1][2]
	local R, n = 0.62, 7
	for side = -1, 1, 2 do
		for i = 1, n do
			local t0, t1 = (i - 1) / n, i / n
			local a0, a1 = side * t0 * 1.05, side * t1 * 1.05
			local x0, y0 = R * cos(a0) - R, R * sin(a0)
			local x1, y1 = R * cos(a1) - R, R * sin(a1)
			local th = 0.05 - 0.025 * t1
			table.insert(limbs, { (x0 + x1) / 2 + 0.06, (y0 + y1) / 2, 0, th, math.sqrt((x1 - x0) ^ 2 + (y1 - y0) ^ 2) + 0.01, 0.04, atan2(y1 - y0, x1 - x0) - pi / 2 })
		end
	end
end
-- Where the string meets the tips (local), for drawing it.
local TIP = { x = 0.62 * cos(1.05) - 0.62 + 0.06, y = 0.62 * sin(1.05) }

-- Two pressed facets meet at the spine of a point. Both sides are visible as
-- the model turns toward the left or right side of the cave.
local function point(p: any, x: number, y: number, tipX: number, tipY: number, width: number)
	local length = math.sqrt((tipX - x)^2 + (tipY - y)^2)
	local side = v(-(tipY - y) / length, (tipX - x) / length, 0) * width * S
	local base, tip = v(x, y, 0) * S, v(tipX, tipY, 0) * S
	local ridge = base + v(0, 0, width * S * 0.35)
	local stock = v(0, 0, width * S * 0.06)
	for _, pts in { { ridge, tip, base + side }, { ridge, base - side, tip } } do
		local first = #p.positions
		local n = vector.normalize(vector.cross(pts[2] - pts[1], pts[3] - pts[1]))
		for i, j in { 1, 2, 3, 3, 2, 1 } do
			table.insert(p.positions, if i <= 3 then pts[j] else pts[j] - stock)
			table.insert(p.normals, if i <= 3 then n else -n)
			table.insert(p.indices, first + i)
		end
	end
end

local function build(name: string, tag: string?): number
	local parts = {}
	for _, piece in MODELS[name] do
		local ink, boxes = piece[1], piece[2]
		local p = { positions = {}, normals = {}, indices = {}, color = ink, surface = 75, roughness = 1 }
		for _, b in boxes do box(p, b[1], b[2], b[3], b[4], b[5], b[6], b[7]) end
		if name == "pick" and ink == SLATE then
			point(p, 0.47, 0, 0.40, 0.26, 0.053)
			point(p, 0.47, 0, 0.39, -0.24, 0.053)
		elseif name == "blade" and ink == LINEN then
			point(p, 0.07, 0, 0.72, 0.025, 0.062)
		elseif name == "arrow" and ink == SLATE then
			point(p, 0.30, 0, 0.45, 0, 0.049)
		elseif name == "arrow" and ink == FLETCH then
			point(p, -0.30, 0.035, -0.19, 0, 0.045)
			point(p, -0.30, -0.035, -0.19, 0, 0.045)
		end
		table.insert(parts, p)
	end
	local id, err = world.mesh(parts, { pos = v(0, -80, 0), visible = false, tag = tag or "weapon" })
	assert(id, err)
	return id
end

local slots: { any } = {}

-- Make every model for every player slot. Call from init only.
function M.init()
	table.clear(slots)
	for i = 1, M.SLOTS do
		local s = { held = nil }
		for _, name in { "pick", "blade", "staff", "gun", "bow", "arrow" } do s[name] = build(name) end
		s.gems = {}
		for wand = 110, 114 do
			local ink = M.GEMS[wand]
			s.gems[ink] = PaperFX.fold(ink, "#e5c992", "weapon")
		end
		for stage, ink in StageArt.inks do s.gems[ink] = StageArt.cutout(stage, "stage-wand") end
		s.str = { world.spawn("cube", { pos = v(0, -80, 0), size = v(0.012, 0.5, 0.012), color = STRING, surface = 75, roughness = 1, solid = false, visible = false, tag = "weapon" }),
			world.spawn("cube", { pos = v(0, -80, 0), size = v(0.012, 0.5, 0.012), color = STRING, surface = 75, roughness = 1, solid = false, visible = false, tag = "weapon" }) }
		slots[i] = s
	end
end

-- Turn a local point of a model held at (x, y) aiming (ax, ay).
local function frame(ax: number, ay: number)
	local flip = ax < 0
	local a = atan2(ay, if flip then -ax else ax)
	local c, s = cos(a), sin(a)
	return function(lx: number, ly: number): (number, number)
		local wx, wy = (lx * c - ly * s) * S, (lx * s + ly * c) * S
		return if flip then -wx else wx, wy
	end, if flip then v(0, pi, a) else v(0, 0, a)
end

local function hide(s: any)
	for _, name in { "pick", "blade", "staff", "gun", "bow", "arrow" } do world.set(s[name], { visible = false }) end
	if s.lastGem then
		world.set(s.lastGem, { visible = false })
		s.lastGem = nil
	end
	for _, c in s.str do world.set(c, { visible = false }) end
end

-- Show slot i holding `kind` at hand (x, y, z), aimed (ax, ay).
-- opts: gem (colour of a staff's gem), draw (0..1 how far a bow is drawn),
-- arrow (a bow shows an arrow on the string), swing (turn for a strike).
function M.show(i: number, kind: string?, x: number, y: number, z: number, ax: number, ay: number, opts: any?): vector?
	local s = slots[i]
	if not s then return nil end
	if s.held ~= kind then
		hide(s)
		s.held = kind
	end
	if not kind then return nil end
	opts = opts or {}
	local turn = opts.swing or 0
	if turn ~= 0 then
		local c, sn = cos(turn), sin(turn)
		ax, ay = ax * c - ay * sn * (if ax < 0 then -1 else 1), ay * c + ax * sn * (if ax < 0 then -1 else 1)
	end
	local to, rot = frame(ax, ay)
	local id = s[kind]
	world.set(id, { pos = v(x, y, z), rot = rot, visible = true })
	if kind == "staff" then
		local gx, gy = to(0.86, 0)
		local gem = s.gems[opts.gem or M.GEMS[110]]
		if s.lastGem and s.lastGem ~= gem then world.set(s.lastGem, { visible = false }) end
		s.lastGem = gem
		local center = v(x + gx, y + gy, z)
		local size = if opts.stage then v(0.72, 0.72, 0.72) else v(0.25, 0.23, 0.24)
		world.set(gem, { pos = center, rot = rot, size = size, visible = true })
		local nose = PaperFX.fold_nose * size
		return center + v(ax * nose.x, ay * nose.x, if ax < 0 then -nose.z else nose.z)
	elseif kind == "bow" then
		-- The string runs from each tip to the nock, pulled back by draw.
		local draw = opts.draw or 0
		local nx, ny = to(-0.08 - draw * 0.42, 0)
		for k, side in { 1, -1 } do
			local tx, ty = to(TIP.x, TIP.y * side)
			local dx, dy = nx - tx, ny - ty
			local len = math.sqrt(dx * dx + dy * dy)
			world.set(s.str[k], { pos = v(x + (tx + nx) / 2, y + (ty + ny) / 2, z), rot = v(0, 0, atan2(dy, dx) - pi / 2), size = v(0.014, len, 0.014), visible = true })
		end
		if opts.arrow then
			local axx, ayy = to(0.27 - draw * 0.42, 0)
			world.set(s.arrow, { pos = v(x + axx, y + ayy, z), rot = rot, visible = true })
		else
			world.set(s.arrow, { visible = false })
		end
	end
	return nil
end

-- An arrow in flight or stuck somewhere: one spare model per call.
function M.arrow_model(): number
	return build("arrow", "arrow")
end

M.frame = frame
return M
