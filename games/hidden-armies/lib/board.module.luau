--!strict
-- The battlefield: a stone dais with two pools in the court between the
-- armies' castles, ruined colonnades and fire baskets along the sides, firs
-- and a ring of snow peaks around it. The models are made by
-- tools/sculpt/court.py; surface.wgsl draws the stone, water and ground.
local woods = require("lib/woods_data")
local vec = vector.create
local sin, cos, pi = math.sin, math.cos, math.pi

local M = {}

M.TILE = 1.0
M.TOP = 0.36 -- height of a slab's top: where plinths stand
-- Towards the sun: low and from the side, so shadows are long but no
-- castle's shadow lies on the board.
M.SUN = vector.normalize(vec(-0.70, 0.58, 0.44))
M.FAR = 14.0 -- how far each castle's wall stands from the middle

-- Fire baskets: in front of each castle and between the columns.
M.FIRES = {
	vec(-5.7, 0, 5.7), vec(5.7, 0, 5.7), vec(-5.7, 0, -5.7), vec(5.7, 0, -5.7),
	vec(-6.6, 0, 0), vec(6.6, 0, 0), vec(-2.1, 0, -9.6), vec(2.1, 0, -9.6),
}

function M.cell(x: number, y: number): vector
	return vec((x - 3.5) * M.TILE, M.TOP, (3.5 - y) * M.TILE)
end

-- The yaw a team's figures face: team 1 looks towards -Z (up the board).
function M.yaw(team: number): number
	return if team == 1 then 0 else pi
end

local function put(name: string, pos: vector, yaw: number?, size: number?): number
	return world.spawn(name, { pos = pos, rot = vec(0, yaw or 0, 0), size = size or 1, solid = false, tag = "scenery" })
end

-- Grass over the flat land either side of the court, denser away from its
-- broken edge, with wild flowers in drifts.
local function meadow()
	local patches, cut = {}, {}
	for _, s in { -1, 1 } do
		table.insert(patches, { pos = vec(s * 13.6, -0.02, 0), width = 10.6, depth = 27 })
		-- The court's stones run out unevenly.
		for i = 0, 8 do
			local w = 1.3 + 1.2 * math.abs(sin(i * 2.7 + s))
			table.insert(cut, { pos = vec(s * (8.2 + w / 2 - 0.2), 0, -12 + i * 3), width = w, depth = 1.6 + math.abs(sin(i * 4.1 + s)), yaw = sin(i * 3.3) * 0.5 })
		end
	end
	grass.set({ patches = patches, cutouts = cut, seed = 5, growth = 0.36, distance = 50 })
	for i = 1, if game.phone() then 50 else 180 do
		local d = i % 16
		local s = if d % 2 == 0 then 1 else -1
		local b, w = i * 2.399963, 1.6 * math.sqrt((i * 0.754878) % 1)
		local p = vec(s * (10.6 + 6.5 * ((d * 0.618) % 1)) + cos(b) * w, -0.04, -11.5 + 23 * ((d * 0.7548) % 1) + sin(b) * w)
		put(`assets/court/flowers-{(d + (if i % 5 == 0 then 1 else 0)) % 4}.glb`, p, b * 3, 0.46 + 0.2 * math.abs(sin(i * 5.3)))
	end
end

function M.build(seed: number)
	meadow()
	put("assets/court/board.glb", vec(0, 0, 0))
	put("assets/court/ground.glb", vec(0, 0, 0))
	put("assets/court/peaks.glb", vec(0, 0, 0))
	put("assets/court/ruin.glb", vec(0, 0, 0))
	-- A castle's front faces -Z in its model (Blender's +Y).
	put("assets/court/castle_sun.glb", vec(0, 0, M.FAR), 0)
	put("assets/court/castle_moon.glb", vec(0, 0, -M.FAR), pi)
	for _, f in M.FIRES do put("assets/court/brazier.glb", f, f.x) end
	for _, lx in { 2, 5 } do
		local mid = (M.cell(lx, 3) + M.cell(lx, 4)) / 2
		world.spawn("cube", { pos = vec(mid.x, M.TOP - 0.075, mid.z), size = vec(0.84, 0.02, 1.84), color = "#1f6f7c", roughness = 0.05, surface = 3, solid = false, tag = "scenery" })
	end
	-- The woods on the lower slopes of the mountains.
	for i = 1, #woods - 2, if game.phone() then 15 else 6 do
		put(`assets/trees/spruce-low-{i % 4}.gltf`, vec(woods[i], woods[i + 1] - 0.5, woods[i + 2]), i * 1.7, 0.55 + 0.45 * math.abs(sin(i * 3.1)))
	end
	-- Firs outside the court, thicker away from the board.
	local n = 0
	local count = if game.phone() then 40 else 110
	local k = 0
	while n < count and k < 2000 do
		k += 1
		-- A fixed scatter (golden angle), the same in every game.
		local a = k * 2.399963 + sin(k * 12.9898 + seed) * 0.35
		local r = 14 + 40 * ((k % 397) / 397) ^ 1.1
		local x, z = cos(a) * r, sin(a) * r
		local in_court = math.abs(x) < 11.8 and math.abs(z) < 24
		local at_wall = math.abs(x) < 14 and math.abs(z) > 10 and math.abs(z) < 26
		if not in_court and not at_wall then
			n += 1
			local s = 0.42 + 0.30 * math.abs(sin(k * 7.13))
			put(`assets/trees/spruce{if game.phone() then "-low" else ""}-{k % 4}.gltf`, vec(x, -0.25, z), a * 3, s)
		end
	end
end

-- A puff of fire: soft glowing gas that swirls, cools to red and is gone.
function M.fire(at: vector, dir: vector, o: any)
	fx.particles(at, {
		preset = "embers", shape = "soft", count = o.count, radius = o.radius, direction = dir, spread = o.spread, speed = o.speed, life = o.life, size = o.size,
		color = "#ff6414", color_end = "#90140200", glow = o.glow or 9000, additive = 0.9, gravity = -2.2, drag = 1.4, turbulence = 5, bounce = 0, duration = o.duration or 0,
	})
end

-- Fire in the baskets, every tick: tongues, sparks and a wavering light.
function M.burn(t: number, tick: number)
	local list = {}
	for i, f in M.FIRES do
		local at = f + vec(0, 1.52, 0)
		if (tick + i * 3) % 6 == 0 then
			local j = tick * 0.37 + i * 2.1
			fx.flame(at + vec(sin(j) * 0.12, -0.02, cos(j * 1.3) * 0.12), 0.20, 0.36 + 0.14 * sin(j * 2.7), 0.36)
		end
		if (tick + i) % 3 == 0 then M.fire(at, vec(0, 1, 0), { count = 9, radius = 0.17, speed = { 0.8, 1.9 }, life = { 0.28, 0.62 }, size = { 0.20, 0.03 }, spread = 0.22 }) end
		if (tick + i * 11) % 46 == 0 then fx.particles(at + vec(0, 0.2, 0), { preset = "embers", count = 3, speed = { 0.4, 1.2 }, life = { 0.8, 1.6 } }) end
		local w = 0.86 + 0.09 * sin(t * 11 + i * 1.7) + 0.07 * sin(t * 23.3 + i)
		table.insert(list, { pos = at + vec(0, 0.45, 0), color = "#ff9440", intensity = 5200 * w, range = 6.5 })
	end
	return list
end

return M
