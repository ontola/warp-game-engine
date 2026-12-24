--!strict
-- Turns a Course into what you see: faceted terrain with cliffs, scree and
-- streams, trees, boulders, undergrowth, roads and the start and finish gates.
--
-- The mountain is far too big to hold at once, so it is drawn in chunks of
-- 30 m that travel with the riders. A fixed pool of reshapeable meshes is
-- made once in `init` (world.mesh with `reshape`); a chunk that falls behind
-- the camera is rebuilt as the next one ahead, a little every tick, and its
-- vertices are swapped in with `world.reshape`. Nothing is ever rebuilt in
-- the renderer, so nothing stalls.

local Course = require("lib/course")
local LowPoly = require("lib/lowpoly")
local Rng = require("lib/rng")

local floor, abs, sin, cos, sqrt, max, min, pi = math.floor, math.abs, math.sin, math.cos, math.sqrt, math.max, math.min, math.pi
local vec = vector.create
local cross, dot, normalize, magnitude = vector.cross, vector.dot, vector.normalize, vector.magnitude
local writef32 = buffer.writef32
local TAU = pi * 2
local UP = vec(0, 1, 0)
local hex, lightened, darkened, mix, pack = LowPoly.hex, LowPoly.lightened, LowPoly.darkened, LowPoly.mix, LowPoly.pack

-- Trees are Warp Vegetation: grown trees baked to meshes (assets/trees, see
-- tools/tree_forms.py), six forms per species, placed as entities. Each look
-- names its species and the height it grows to here (metres, before the
-- per-tree spread).
local REAL_TREES: { [string]: { string | number } } = {
	pine = { "pine-a", 10.95, 9.5 }, fir = { "spruce-a", 12.2, 9.0 }, birch = { "birch-a", 9.77, 8.5 },
	oak = { "broadleaf-a", 6.2, 7.0 }, autumn = { "broadleaf-a", 6.2, 7.0 },
	snowfir = { "spruce-a", 12.2, 8.5 }, snowpine = { "pine-a", 10.95, 9.0 },
}
local TREE_FORMS = 6
-- Autumn broadleaves turn gold, orange and red; a few are still green.
local AUTUMN_LEAVES = { "broadleaf-a-gold", "broadleaf-a-gold", "broadleaf-a-orange", "broadleaf-a-orange", "broadleaf-a-red", "broadleaf-a" }
local function tree_model(species: string, form: number): string
	return `assets/trees/{species}-{form}.gltf`
end
-- Rocks, ferns and stumps are scanned Poly Haven models (CC0), baked to a
-- few thousand triangles by tools/scan_props.py.
local ROCK_FORMS, FERN_FORMS = 6, 4
local SCANNED: { string } = {}
for i = 0, ROCK_FORMS - 1 do
	table.insert(SCANNED, `assets/props/rock-{i}.glb`)
	table.insert(SCANNED, `assets/props/sandrock-{i}.glb`)
end
for i = 0, FERN_FORMS - 1 do table.insert(SCANNED, `assets/props/fern-{i}.glb`) end
table.insert(SCANNED, "assets/props/stump-0.glb")
local SAGUARO_FORMS, BARREL_FORMS, FLOWER_FORMS, TUFT_FORMS, SNAG_FORMS = 4, 3, 4, 4, 3
for i = 0, SNAG_FORMS - 1 do
	table.insert(SCANNED, `assets/props/snag-{i}.glb`)
	table.insert(SCANNED, `assets/props/joshua-{i}.glb`)
end
local SWARD_FORMS = 3 -- Squares of meadow grass, with far fewer blades on a phone.
local SWARD_LOD = if game.phone() then "-low" else ""
for i = 0, SWARD_FORMS - 1 do
	table.insert(SCANNED, `assets/props/sward-green{SWARD_LOD}-{i}.glb`)
	table.insert(SCANNED, `assets/props/sward-dry{SWARD_LOD}-{i}.glb`)
end
local BUSH_FORMS = 3 -- Bilberry and young alder at the foot of the trees and along the verge.
for i = 0, BUSH_FORMS - 1 do
	table.insert(SCANNED, `assets/props/bush-green{SWARD_LOD}-{i}.glb`)
	table.insert(SCANNED, `assets/props/bush-russet{SWARD_LOD}-{i}.glb`)
end
for i = 0, FLOWER_FORMS - 1 do table.insert(SCANNED, `assets/props/flowers-{i}.glb`) end
for i = 0, TUFT_FORMS - 1 do table.insert(SCANNED, `assets/props/tuft-{i}.glb`) end
for i = 0, SAGUARO_FORMS - 1 do table.insert(SCANNED, `assets/props/saguaro-{i}.glb`) end
for i = 0, BARREL_FORMS - 1 do table.insert(SCANNED, `assets/props/barrel-{i}.glb`) end

local CHUNK = 30.0
local ROW = 0.5 -- Fine rows so ledges are as sharp on screen as under the wheels.
local NROWS = floor(CHUNK / ROW) + 1
local POOL = 6
local RADIUS = 140.0 -- Every chunk fits in this, around its own origin.
local AHEAD, BEHIND = 80.0, 48.0 -- Metres of mountain kept around the camera.
local PROP_TRIS = 10000
local WATER_TRIS = 1600
local STREAM_ACROSS = { -1.25, -0.8, -0.3, 0.3, 0.8, 1.25 } -- Strands of a stream, metres from its middle.
local LAKE_RINGS = { 0.0, 0.35, 0.65, 0.88, 1.0 }
local EDGE, CORRIDOR, TRACK_HALF, START_LINE = Course.EDGE, Course.CORRIDOR, Course.TRACK_HALF, Course.START_LINE
local GRASS_S, DIRT_S, ROCK_S, SCREE_S, WATER_S, ICE_S, TRAIL_S, ASPHALT_S = Course.GRASS, Course.DIRT, Course.ROCK, Course.SCREE, Course.WATER, Course.ICE, Course.TRAIL, Course.ASPHALT
local WOOD_S, ROOF_S = Course.WOOD, Course.ROOF

-- Surface kinds in surface.wgsl.
local SURFACE_TERRAIN, SURFACE_WATER, SURFACE_PROPS = 1, 2, 3

local PACKED = vec(0.4, 0.32, 0.25)
local TRUNK = vec(0.42, 0.3, 0.22)
local PINES = { vec(0.16, 0.36, 0.25), vec(0.2, 0.42, 0.27), vec(0.13, 0.3, 0.24), vec(0.26, 0.47, 0.27) }
local AUTUMN = { vec(0.88, 0.56, 0.24), vec(0.93, 0.74, 0.3), vec(0.78, 0.36, 0.22) }
local GREENS = { vec(0.3, 0.52, 0.2), vec(0.38, 0.58, 0.22), vec(0.26, 0.46, 0.22) }
local SNOW = vec(0.86, 0.87, 0.9)
local ASPHALT = hex("505963")
local WHITE = vec(1, 1, 1)
local PLANK = vec(0.47, 0.35, 0.24)
local ROOFS = { hex("b8493c"), hex("8f4a3a"), hex("5d6b7a"), hex("a8643c") }
local WALLS = { hex("efe4cf"), hex("e2d3b8"), hex("d9c7a6") }

-- Ground colours per biome: grass, grass_dark, meadow, dirt, dirt_dark, stone,
-- cliff, scree, sand, forest_floor, fern.
local PALETTES: { [string]: { vector } } = {
	alpine = { vec(0.3, 0.38, 0.2), vec(0.24, 0.32, 0.17), vec(0.37, 0.4, 0.21), vec(0.44, 0.37, 0.3), vec(0.36, 0.29, 0.23),
		vec(0.5, 0.49, 0.47), vec(0.42, 0.41, 0.4), vec(0.52, 0.5, 0.47), vec(0.55, 0.5, 0.42), vec(0.3, 0.26, 0.2), vec(0.27, 0.38, 0.18) },
	forest = { vec(0.27, 0.37, 0.18), vec(0.2, 0.29, 0.14), vec(0.33, 0.4, 0.2), vec(0.38, 0.3, 0.23), vec(0.3, 0.23, 0.17),
		vec(0.47, 0.47, 0.45), vec(0.4, 0.4, 0.38), vec(0.5, 0.49, 0.46), vec(0.53, 0.48, 0.4), vec(0.27, 0.22, 0.16), vec(0.24, 0.36, 0.16) },
	autumn = { vec(0.4, 0.4, 0.22), vec(0.33, 0.32, 0.18), vec(0.5, 0.42, 0.22), vec(0.42, 0.32, 0.22), vec(0.33, 0.24, 0.16),
		vec(0.5, 0.48, 0.46), vec(0.42, 0.4, 0.38), vec(0.52, 0.5, 0.46), vec(0.55, 0.5, 0.42), vec(0.44, 0.28, 0.14), vec(0.5, 0.38, 0.16) },
	desert = { vec(0.62, 0.52, 0.38), vec(0.55, 0.44, 0.32), vec(0.68, 0.58, 0.42), vec(0.62, 0.42, 0.28), vec(0.5, 0.32, 0.22),
		vec(0.62, 0.46, 0.36), vec(0.52, 0.32, 0.24), vec(0.64, 0.5, 0.4), vec(0.72, 0.62, 0.46), vec(0.55, 0.4, 0.28), vec(0.45, 0.46, 0.28) },
	snow = { vec(0.82, 0.84, 0.88), vec(0.76, 0.79, 0.85), vec(0.85, 0.86, 0.9), vec(0.62, 0.6, 0.6), vec(0.5, 0.47, 0.46),
		vec(0.52, 0.52, 0.54), vec(0.36, 0.36, 0.38), vec(0.6, 0.6, 0.62), vec(0.8, 0.84, 0.9), vec(0.82, 0.86, 0.92), vec(0.3, 0.38, 0.3) },
}

local function clamp(x: number, lo: number, hi: number): number
	return if x < lo then lo elseif x > hi then hi else x
end

local function smooth01(t: number): number
	t = clamp(t, 0.0, 1.0)
	return t * t * (3.0 - 2.0 * t)
end

-- A steady pseudo-random number for a place, so neighbouring chunks agree.
local function hash(s: number, d: number): number
	local h = sin(s * 12.9898 + d * 78.233) * 43758.5453
	return h - floor(h)
end

local function make_columns(): { number }
	local cols = {}
	local d = -EDGE
	while d < EDGE + 0.01 do
		table.insert(cols, d)
		local ad = abs(d)
		d += if ad < CORRIDOR + 3.0 then 0.8 elseif ad < CORRIDOR + 12.0 then 2.0 else 5.0
	end
	return cols
end

local function new()
	local columns = make_columns()
	local ncols = #columns
	local terrain_bytes = NROWS * ncols * 32

	-- The pool: every slot is one mesh of three parts (ground, water, props).
	local indices = table.create((NROWS - 1) * (ncols - 1) * 6)
	for r = 0, NROWS - 2 do
		for i = 0, ncols - 2 do
			local a0, a1 = r * ncols + i + 1, r * ncols + i + 2
			local b0, b1 = a0 + ncols, a1 + ncols
			-- Counter-clockwise seen from above (rows run down the mountain,
			-- columns to the rider's right), alternating the diagonal.
			if (r + i) % 2 == 0 then
				table.insert(indices, a0) table.insert(indices, a1) table.insert(indices, b1)
				table.insert(indices, a0) table.insert(indices, b1) table.insert(indices, b0)
			else
				table.insert(indices, a0) table.insert(indices, a1) table.insert(indices, b0)
				table.insert(indices, a1) table.insert(indices, b1) table.insert(indices, b0)
			end
		end
	end
	local slots: { any } = {}
	local empty_terrain = buffer.create(terrain_bytes)
	local empty_water = buffer.create(WATER_TRIS * 96)
	local empty_props = buffer.create(PROP_TRIS * 96)
	for i = 1, POOL do
		local id, err = world.mesh({
			{ data = empty_terrain, indices = indices, surface = SURFACE_TERRAIN, roughness = 0.95 },
			{ data = empty_water, surface = SURFACE_WATER, roughness = 0.25 },
			{ data = empty_props, surface = SURFACE_PROPS, roughness = 0.9 },
		}, { reshape = RADIUS, solid = false, visible = false, pos = vec(0, -2000 - i * 10, 0) })
		if not id then error(`mountain: {err}`) end
		slots[i] = { id = id, k = -1, shown = false, trees = {} }
	end
	-- Tree entities not in use, per model, hidden.
	local tree_free: { [string]: { number } } = {}
	local species_list: { string } = table.clone(AUTUMN_LEAVES)
	for _, real in REAL_TREES do table.insert(species_list, real[1] :: string) end
	for _, species in species_list do
		for form = 0, TREE_FORMS - 1 do
			local model = tree_model(species, form)
			if not tree_free[model] then
				world.warm(model)
				tree_free[model] = {}
			end
		end
	end
	for _, model in SCANNED do
		world.warm(model)
		tree_free[model] = {}
	end
	-- Work units (see `work`) to move a pooled tree, or to make a new one.
	local SET_COST, SPAWN_COST = 0.15, 1.5
	local function release_trees(slot: any)
		for _, t in slot.trees do
			world.set(t[2], { visible = false })
			table.insert(tree_free[t[1]], t[2])
		end
		table.clear(slot.trees)
	end

	local terrain = buffer.create(terrain_bytes)
	local props = LowPoly.new(PROP_TRIS)
	local water = LowPoly.new(WATER_TRIS)

	local course: any = nil
	local pal: { vector } = PALETTES.alpine
	local GRASS, GRASS_DARK, MEADOW, DIRT, DIRT_DARK, STONE, CLIFF, SCREE, SAND, FOREST_FLOOR, FERN = pal[1], pal[2], pal[3], pal[4], pal[5], pal[6], pal[7], pal[8], pal[9], pal[10], pal[11]
	local snow, desert = false, false
	local chunk_obs: { [number]: { any } } = {}
	local last_chunk = 0
	local job: any = nil
	local self: any = { slots = slots, chunk = CHUNK, built = 0 }

	-- ── Terrain colour ──────────────────────────────────────────────────────

	local SHADOW = vec(0.1, 0.09, 0.1)
	local ICE = vec(0.7, 0.82, 0.92)
	-- What the ground is made of, beside its colour: weights of rock, soil,
	-- snow and forest litter (grass is the rest) and how worn it is, packed
	-- for surface.wgsl by `pack_ground`. Set by every vertex_color call.
	local mat_rock, mat_soil, mat_snow, mat_litter, mat_wear, mat_crisp = 0.0, 0.0, 0.0, 0.0, 0.0, 0
	local function pack_ground(): number
		if mat_crisp > 0 then return -mat_crisp end
		local function q(x: number): number
			return floor(clamp(x, 0.0, 1.0) * 31.0 + 0.5)
		end
		return q(mat_rock) + q(mat_soil) * 32 + q(mat_snow) * 1024 + q(mat_litter) * 32768 + floor(clamp(mat_wear, 0.0, 1.0) * 15.0 + 0.5) * 1048576
	end
	local function vertex_color(nr: vector, y: number, s: number, d: number): vector
		local c = course
		local n2 = c.noise
		local ny = abs(nr.y)
		local steep = 1.0 - ny
		local slope = sqrt(max(0.0, 1.0 - ny * ny)) / max(ny, 0.05)
		local kind = c.surface(s, d, slope)
		local col: vector
		mat_rock, mat_soil, mat_snow, mat_litter, mat_wear, mat_crisp = 0.0, 0.0, if snow then 1.0 else 0.0, 0.0, 0.0, 0
		if kind == ASPHALT_S then
			mat_crisp = 1
			return ASPHALT
		elseif kind == WOOD_S then
			mat_crisp = 2
			-- One colour for the whole build: the shader lays the planks.
			return PLANK
		elseif kind == ROOF_S then
			mat_crisp = 3
			-- Tiles on top, the barn's wall down the sides.
			if steep > 0.45 then return WALLS[c.seed % #WALLS + 1] end
			return darkened(if snow then mix(ROOFS[c.seed % #ROOFS + 1], SNOW, 0.75) else ROOFS[c.seed % #ROOFS + 1], (floor(s / ROW + 0.5) % 2) * 0.08)
		elseif kind == WATER_S then
			-- The bed and the wet margin: dark soaked earth among stones.
			col = mix(darkened(DIRT_DARK, 0.25), STONE, 0.3)
			mat_soil, mat_rock, mat_snow = 0.55, 0.45, 0.0
		elseif kind == ICE_S then
			col = ICE
			mat_crisp = 4
		elseif kind == SCREE_S then
			col = mix(SCREE, STONE, c.detail(s * 2.0, d * 2.0) * 0.5 + 0.5)
			mat_rock, mat_soil = 0.55, 0.45
			if snow then col, mat_snow = mix(col, SNOW, 0.35), 0.4 end
		elseif kind == DIRT_S then
			col = mix(DIRT, DIRT_DARK, clamp(n2(s * 6.0, d * 6.0) + 0.3, 0.0, 0.6))
			mat_soil = 1.0
			-- Off the ridden line grass creeps over the bare earth in mats.
			if not snow and not desert then
				local creep = clamp(n2(s * 3.1 + 830.0, d * 3.1) * 1.5 + 0.38, 0.0, 0.7) * smooth01((abs(d - c.trail_d(s)) - c.trail_half(s) + 0.5) / 3.0)
				mat_soil = 1.0 - creep
				col = mix(col, GRASS_DARK, creep)
			end
			-- Under snow, dirt is snow with a little earth showing through.
			if snow then col, mat_soil, mat_snow = mix(col, SNOW, 0.8), 0.3, 0.85 end
		elseif kind == TRAIL_S then
			-- Packed dirt, or trodden snow, a shade apart from loose dirt.
			local worn = clamp(n2(s * 5.0 + 90.0, d * 5.0) + 0.5, 0.0, 1.0)
			col = mix(if snow then mix(GRASS_DARK, STONE, 0.35) else mix(PACKED, DIRT, 0.35), DIRT_DARK, worn * 0.25)
			mat_soil, mat_wear = 1.0, 0.6 + worn * 0.4
			if snow then mat_soil, mat_snow = 0.25, 0.75 end
		else
			local patch = n2(s * 0.9 + 400.0, d * 0.9)
			col = mix(GRASS, GRASS_DARK, clamp(patch * 1.6 + 0.4, 0.0, 1.0))
			if patch > 0.38 then col = mix(col, MEADOW, 0.6) end
			-- The desert's open ground is sand and grit, not grass.
			if desert then mat_soil, mat_wear = 1.0, 0.3 end
		end
		-- Steeper ground is darker, so pitches read from straight above.
		col = darkened(col, clamp(steep * 0.6, 0.0, 0.3))
		local el, er = c.edges(s)
		local wall = max(d - er, el - d)
		-- Up the valley sides the ground turns to forest floor, but in drifts
		-- and tongues, never along a line, so the floor and the hills read as
		-- one slope.
		local woods = clamp((wall + n2(s * 1.1 + 5300.0, d * 1.1) * 10.0 - 3.0) / 8.0, 0.0, 1.0)
		if woods > 0.0 then
			local crag = n2(s * 2.5 + 1200.0, d * 2.5)
			local floor_col = mix(GRASS_DARK, FOREST_FLOOR, clamp(n2(s * 1.5, d * 1.5) + 0.5, 0.0, 1.0))
			col = mix(col, darkened(floor_col, clamp(steep * 0.4, 0.0, 0.25)), woods)
			if not snow and not desert then mat_litter = max(mat_litter, woods * (1.0 - mat_soil) * 0.85) end
			if crag > 0.15 and wall > 2.0 then
				local k = clamp((crag - 0.15) * 5.0, 0.0, 1.0)
				col = mix(col, lightened(CLIFF, crag * 0.4), k)
				mat_rock = max(mat_rock, k)
			end
		end
		if steep > 0.35 and wall < 2.0 then
			-- Ledges and cliff faces are bare rock, so they read from far above.
			local k = clamp((steep - 0.35) * 3.0, 0.0, 1.0)
			col = mix(col, CLIFF, k)
			mat_rock = max(mat_rock, k)
		end
		-- Snow slides off steep rock.
		if snow then mat_snow = min(mat_snow, 1.0 - clamp((steep - 0.45) * 2.5, 0.0, 0.8)) end
		-- Gorges fall away into shadow.
		local below = c.base_height(s) - y
		if below > 3.0 then col = mix(col, SHADOW, clamp((below - 3.0) / 7.0, 0.0, 0.85)) end
		return lightened(col, hash(s, d) * 0.07 - 0.03)
	end

	-- ── Props ───────────────────────────────────────────────────────────────

	local rng: any = Rng.new(1)

	local function tree(lp: any, p: vector, look: string)
		local real = REAL_TREES[look]
		if real then
			local grown = (real[3] :: number) / (real[2] :: number) * rng.range(0.8, 1.25)
			local species = real[1] :: string
			if look == "autumn" then species = AUTUMN_LEAVES[rng.int(1, #AUTUMN_LEAVES)] end
			table.insert(job.trees, { tree_model(species, rng.int(0, TREE_FORMS - 1)), p, rng.float() * TAU, grown })
			return
		end
		local scale = rng.range(0.8, 1.35)
		local axis = normalize(vec(rng.range(-1, 1), 0, rng.range(-1, 1) + 0.001))
		local by = normalize(UP + cross(axis, UP) * rng.range(0.0, 0.06))
		local bx = normalize(cross(by, vec(0, 0, 1)))
		local bz = cross(bx, by)
		if look == "pine" or look == "fir" then
			lp.cone(p - vec(0, 0.3, 0), 0.28 * scale, 0.2 * scale, 1.6 * scale, 5, TRUNK, bx, by, bz, 0, nil, false)
			local col = rng.pick(PINES)
			-- Fir: taller and narrower, more tiers.
			local pine = look == "pine"
			local y = 1.0 * scale
			local r = (if pine then 1.7 else 1.25) * scale
			for layer = 0, (if pine then 3 else 5) - 1 do
				lp.cone(p + by * y, r, 0.0, (if pine then 2.6 else 2.0) * scale, 6, lightened(col, layer * 0.035), bx, by, bz, 0.0, rng, false)
				y += (if pine then 1.25 else 1.0) * scale
				r *= if pine then 0.72 else 0.8
			end
		elseif look == "snowfir" or look == "snowpine" then
			-- Conifers with snow lying on every tier.
			local fir = look == "snowfir"
			lp.cone(p - vec(0, 0.3, 0), 0.28 * scale, 0.2 * scale, 1.6 * scale, 5, TRUNK, bx, by, bz, 0, nil, false)
			local col = darkened(rng.pick(PINES), 0.3)
			local y = 1.0 * scale
			local r = (if fir then 1.25 else 1.7) * scale
			local th = (if fir then 2.0 else 2.6) * scale
			for layer = 0, (if fir then 5 else 3) - 1 do
				lp.cone(p + by * y, r, 0.0, th, 6, col, bx, by, bz, 0.0, rng, false)
				-- The snow sits on the upper half of each tier, so the dark
				-- needles only show round the hem.
				lp.cone(p + by * (y + th * 0.3), r * 0.8, 0.0, th * 0.74, 6, darkened(SNOW, layer * 0.015), bx, by, bz, 0.0, rng, false)
				y += (if fir then 1.0 else 1.25) * scale
				r *= if fir then 0.8 else 0.72
			end
		elseif look == "oak" or look == "autumn" then
			lp.cone(p - vec(0, 0.3, 0), 0.32 * scale, 0.22 * scale, 2.4 * scale, 6, TRUNK, bx, by, bz, 0, nil, false)
			local cols = if look == "autumn" then AUTUMN else GREENS
			for _ = 1, 3 do
				local off = vec(rng.range(-0.8, 0.8), rng.range(-0.3, 0.5), rng.range(-0.8, 0.8)) * scale
				lp.blob(p + by * (3.0 * scale) + off, vec(1.3, 1.1, 1.3) * (scale * rng.range(0.8, 1.15)), rng.pick(cols), rng, 3, 7, 0.18)
			end
		elseif look == "birch" then
			lp.cone(p - vec(0, 0.3, 0), 0.16 * scale, 0.1 * scale, 4.2 * scale, 5, vec(0.92, 0.9, 0.86), bx, by, bz, 0, nil, false)
			for k = 0, 2 do
				lp.box(p + by * ((0.6 + k * 1.2) * scale), vec(0.3, 0.06, 0.3) * scale, vec(0.15, 0.14, 0.14), bx, by, bz)
			end
			local leaf = if course.biome ~= "autumn" then vec(0.58, 0.72, 0.3) else vec(0.95, 0.8, 0.28)
			lp.blob(p + by * (3.9 * scale), vec(0.9, 1.5, 0.9) * scale, leaf, rng, 3, 6, 0.2)
		elseif look == "dead" then
			-- A bare silver snag (tools/bake_props.py).
			table.insert(job.trees, { `assets/props/snag-{rng.int(0, SNAG_FORMS - 1)}.glb`, p, rng.float() * TAU, rng.range(0.9, 1.3) })
		elseif look == "cactus" then
			-- Saguaro: a baked ribbed column with arms (tools/bake_props.py).
			table.insert(job.trees, { `assets/props/saguaro-{rng.int(0, SAGUARO_FORMS - 1)}.glb`, p, rng.float() * TAU, rng.range(0.55, 0.8) })
		elseif look == "joshua" then
			table.insert(job.trees, { `assets/props/joshua-{rng.int(0, SNAG_FORMS - 1)}.glb`, p, rng.float() * TAU, rng.range(1.0, 1.4) })
		end
	end

	local function rock(lp: any, p: vector, r: number)
		-- A scanned boulder, turned and tipped a little, bedded in.
		local model = `assets/props/{if desert then "sandrock" else "rock"}-{rng.int(0, ROCK_FORMS - 1)}.glb`
		table.insert(job.trees, { model, p, vec(rng.range(-0.12, 0.12), rng.float() * TAU, rng.range(-0.12, 0.12)), r * rng.range(1.0, 1.2) })
	end

	local L: (s: number, d: number, y: number?) -> vector

	-- A house: walls, a gable roof, a door, a chimney. `yaw` turns it a little
	-- off the street.
	local function house(lp: any, p: vector, s: number, yaw: number, k: number)
		local fx, fz = course.forward(s)
		local ca, sa = cos(yaw), sin(yaw)
		local bz = vec(fx * ca - fz * sa, 0, fx * sa + fz * ca)
		local bx = cross(UP, bz)
		local wall = WALLS[k % #WALLS + 1]
		if desert then wall = hex("d9a877") end
		local roof = if snow then mix(ROOFS[k % #ROOFS + 1], SNOW, 0.8) else ROOFS[k % #ROOFS + 1]
		local w, l, hh, rise = 2.1, 2.3, 2.5, 1.5
		local base = p - vec(0, 0.8, 0)
		lp.box(base + vec(0, (hh + 0.8) * 0.5, 0), vec(w * 2, hh + 0.8, l * 2), wall, bx, UP, bz)
		local top = p + vec(0, hh, 0)
		local e0, e1 = top - bx * (w + 0.3), top + bx * (w + 0.3)
		local r0, r1 = top + vec(0, rise, 0) - bz * (l + 0.3), top + vec(0, rise, 0) + bz * (l + 0.3)
		if desert then
			-- Flat roofed, with a parapet.
			lp.box(top + vec(0, 0.15, 0), vec(w * 2 + 0.3, 0.3, l * 2 + 0.3), darkened(wall, 0.12), bx, UP, bz)
		else
			lp.quad(e0 - bz * (l + 0.3), e0 + bz * (l + 0.3), r1, r0, roof, top - vec(0, 1, 0))
			lp.quad(e1 + bz * (l + 0.3), e1 - bz * (l + 0.3), r0, r1, darkened(roof, 0.1), top - vec(0, 1, 0))
			for side = -1, 1, 2 do
				local g = top + bz * (side * l)
				lp.tri(g - bx * w, g + bx * w, g + vec(0, rise, 0), darkened(wall, 0.06), top)
			end
			lp.box(top + bx * (w * 0.5) + vec(0, rise * 0.75, 0) + bz * 0.6, vec(0.5, 1.3, 0.5), darkened(wall, 0.25), bx, UP, bz)
		end
		-- Door and windows on the street side and the downhill side.
		local dark = hex("4a3b33")
		lp.box(p + bz * (l + 0.03) + vec(0, 0.95, 0), vec(0.8, 1.7, 0.06), dark, bx, UP, bz)
		lp.box(p + bz * (l + 0.03) + bx * 1.25 + vec(0, 1.5, 0), vec(0.6, 0.6, 0.06), hex("8fb6c9"), bx, UP, bz)
		lp.box(p - bx * (w + 0.03) + vec(0, 1.5, 0), vec(0.06, 0.6, 0.7), hex("8fb6c9"), bx, UP, bz)
		lp.box(p + bx * (w + 0.03) + vec(0, 1.5, 0), vec(0.06, 0.6, 0.7), hex("8fb6c9"), bx, UP, bz)
	end

	local function hay(lp: any, p: vector)
		local col = if snow then mix(hex("d9b24c"), SNOW, 0.5) else hex("d9b24c")
		lp.cone(p - vec(0, 0.2, 0), 0.75, 0.75, 1.15, 9, col, nil, nil, nil, 0, nil, true)
		lp.cone(p + vec(0, 0.55, 0), 0.77, 0.77, 0.12, 9, darkened(col, 0.2), nil, nil, nil, 0, nil, false)
	end

	-- A post with a little flag: marks an edge you want to see coming.
	local function flag_post(lp: any, p: vector, col: vector, height: number?)
		local h = height or 1.5
		lp.beam(p - vec(0, 0.3, 0), p + vec(0, h, 0), 0.09, lightened(TRUNK, 0.1))
		lp.tri(p + vec(0, h, 0), p + vec(0, h - 0.45, 0), p + vec(0.6, h - 0.22, 0.15), col, p + vec(0, h, -1))
		lp.tri(p + vec(0, h, 0), p + vec(0, h - 0.45, 0), p + vec(0.6, h - 0.22, 0.15), col, p + vec(0, h, 1))
	end

	-- What the set pieces add to a chunk: arches, flags, fences, rails.
	local FLAG_RED, FLAG_YELLOW = hex("e2503f"), hex("f5cb56")
	local function set_pieces(s0: number, s1: number)
		local lp = props
		local c = course
		local wood = lightened(TRUNK, 0.1)
		local function within(s: number): boolean
			return s >= s0 and s < s1
		end
		for _, sec in c.sections do
			if sec.s > s1 + 2.0 or sec.s + sec.len < s0 - 2.0 then continue end
			local kind = sec.kind
			if kind == "mega" then
				-- An arch over the lip, and flags down the run-in.
				local lip = sec.lips[1]
				if within(lip.s) then
					local left, right = L(lip.s - 1.0, lip.d - lip.w - 1.3), L(lip.s - 1.0, lip.d + lip.w + 1.3)
					local top = max(left.y, right.y) + 6.2
					lp.beam(left - vec(0, 0.5, 0), vec(left.x, top, left.z), 0.4, wood)
					lp.beam(right - vec(0, 0.5, 0), vec(right.x, top, right.z), 0.4, wood)
					local a, b = vec(left.x, top - 0.2, left.z), vec(right.x, top - 0.2, right.z)
					local fx, fz = c.forward(lip.s)
					local fwd = vec(fx, 0, fz)
					for i = 0, 9 do
						local p0, p1 = mix(a, b, i / 10), mix(a, b, (i + 1) / 10)
						local col = if i % 2 == 0 then FLAG_RED else FLAG_YELLOW
						local drop = vec(0, 0.9, 0)
						lp.quad(p0, p1, p1 - drop, p0 - drop, col, (p0 + p1) * 0.5 - drop * 0.5 + fwd)
						lp.quad(p0, p1, p1 - drop, p0 - drop, col, (p0 + p1) * 0.5 - drop * 0.5 - fwd)
					end
				end
				local at = sec.s + 4.0
				while at < lip.s - 3.0 do
					if within(at) then
						for side = -1, 1, 2 do
							flag_post(lp, L(at, lip.d + side * (lip.w + 1.4)), if floor(at / 6.0) % 2 == 0 then FLAG_RED else FLAG_YELLOW)
						end
					end
					at += 6.0
				end
			elseif kind == "ridge" then
				-- Red flags where the ground starts to fall away.
				for _, at in { sec.s + 1.0, sec.s + 5.0 } do
					if within(at) then
						for side = -1, 1, 2 do
							flag_post(lp, L(at, c.ridge_line(sec, at) + side * (sec.hw + 0.5)), FLAG_RED, 1.8)
						end
					end
				end
			elseif kind == "fork" then
				-- At the rib's nose: yellow to the broad side, red to the quick one.
				local at = sec.s + 1.5
				if within(at) then
					flag_post(lp, L(at, sec.div - sec.side * 2.2), FLAG_YELLOW, 2.0)
					flag_post(lp, L(at, sec.div + sec.side * 2.2), FLAG_RED, 2.0)
				end
				-- And either side of the take-off.
				local to = sec.gs - sec.gw * 0.5 - 2.0
				if within(to) then
					for side = -1, 1, 2 do
						flag_post(lp, L(to, sec.rd + side * 3.2), FLAG_RED)
					end
				end
			elseif kind == "traverse" then
				-- A fence along the bench's downhill edge.
				local at = sec.s + 18.0
				local prev: vector? = nil
				while at < sec.s + sec.len - 18.0 do
					local th = c.heading(at)
					local side = if sin(th) > 0.0 then 1.0 else -1.0
					local p = L(at, c.valley_mid(at) + side * 4.1)
					if within(at) then
						lp.beam(p - vec(0, 0.3, 0), p + vec(0, 0.95, 0), 0.11, wood)
						if prev then
							lp.beam(prev + vec(0, 0.8, 0), p + vec(0, 0.8, 0), 0.07, wood)
							lp.beam(prev + vec(0, 0.45, 0), p + vec(0, 0.45, 0), 0.07, wood)
						end
					end
					prev = p
					at += 2.5
				end
			elseif kind == "wood" then
				-- Legs under the log ride, posts behind the wall ride.
				local sk = sec.skinny
				local at = sk.s + 3.0
				while at < sk.s + sk.len do
					if within(at) then
						for side = -1, 1, 2 do
							local p = L(at, sk.d + side * (sk.hw + 0.35))
							lp.beam(p - vec(0, sk.h + 0.4, 0), p + vec(0, 0.05, 0), 0.12, wood)
						end
					end
					at += 3.0
				end
				local wl = sec.wall
				at = wl.s + 2.0
				while at < wl.s + wl.len - 1.0 do
					if within(at) then
						local p = L(at, wl.d + wl.side * (wl.w + 0.75))
						lp.beam(p - vec(0, 0.4, 0), p + vec(0, wl.h * 0.95, 0), 0.14, wood)
					end
					at += 2.5
				end
			elseif kind == "village" then
				-- The barns' downhill walls, with a big door, under the eaves.
				for _, lip in sec.lips do
					if within(lip.s) then
						local rx, rz = c.right(lip.s)
						local fx, fz = c.forward(lip.s)
						local bx, bz = vec(rx, 0, rz), vec(fx, 0, fz)
						local p = L(lip.s + 0.75, lip.d)
						local wall = WALLS[c.seed % #WALLS + 1]
						lp.box(p + vec(0, lip.h * 0.5 - 0.3, 0), vec(lip.w * 2 + 1.6, lip.h + 0.6, 0.3), wall, bx, UP, bz)
						lp.box(p + bz * 0.17 + vec(0, lip.h * 0.4 - 0.3, 0), vec(2.2, lip.h * 0.8, 0.08), hex("6b4a36"), bx, UP, bz)
						-- The eave: a dark board along the lip.
						lp.box(p - bz * 0.1 + vec(0, lip.h + 0.02, 0), vec(lip.w * 2 + 2.0, 0.16, 0.5), darkened(ROOFS[c.seed % #ROOFS + 1], 0.25), bx, UP, bz)
					end
				end
				-- A fence along the street.
				local at = sec.s + 2.0
				local prev: { vector? } = { nil, nil }
				while at < sec.s + sec.len - 2.0 do
					for i, side in { -1.0, 1.0 } do
						local d = sec.sd + side * (c.trail_half(at) + 0.9)
						local blocked = false
						for _, lip in sec.lips do
							if abs(d - lip.d) < lip.w + 2.0 and at > lip.s - lip.run - 2.0 and at < lip.s + 6.0 then blocked = true end
						end
						local p = L(at, d)
						if within(at) and not blocked and floor(at / 3.0 + i) % 5 ~= 0 then
							lp.beam(p - vec(0, 0.3, 0), p + vec(0, 0.8, 0), 0.1, wood)
							local q = prev[i]
							if q then lp.beam(q + vec(0, 0.62, 0), p + vec(0, 0.62, 0), 0.06, wood) end
							prev[i] = p
						else
							prev[i] = nil
						end
					end
					at += 3.0
				end
			elseif kind == "chasm" then
				-- Rails on the plank bridges.
				for _, br in sec.bridges do
					if br.wood then
						local cs = c.chasm_center_s(sec, br.d)
						local half = c.chasm_half(sec, br.d) + 1.0
						if within(cs) then
							for side = -1, 1, 2 do
								local d = br.d + side * (br.w * 0.5 + 0.1)
								local a, b = L(cs - half, d), L(cs + half, d)
								lp.beam(a - vec(0, 0.3, 0), a + vec(0, 0.9, 0), 0.1, wood)
								lp.beam(b - vec(0, 0.3, 0), b + vec(0, 0.9, 0), 0.1, wood)
								lp.beam(a + vec(0, 0.85, 0), b + vec(0, 0.85, 0), 0.07, wood)
							end
						end
					end
				end
			end
		end
	end

	-- A fan of long leaves, the bracken that lines every forest trail.
	local function fern(lp: any, p: vector)
		if job then
			table.insert(job.trees, { `assets/props/fern-{rng.int(0, FERN_FORMS - 1)}.glb`, p, rng.float() * TAU, rng.range(1.1, 1.8) })
			return
		end
		local count = rng.int(5, 8)
		local scale = rng.range(0.7, 1.3)
		for k = 0, count - 1 do
			local a = TAU * k / count + rng.range(-0.3, 0.3)
			local dir = vec(cos(a), 0, sin(a))
			local side = cross(dir, UP) * (0.16 * scale)
			local tip = p + dir * (1.1 * scale) + vec(0, 0.25, 0)
			local mid = p + dir * (0.5 * scale) + vec(0, 0.55 * scale, 0)
			local col = lightened(FERN, rng.range(-0.08, 0.12))
			lp.tri(p, mid + side, mid - side, col)
			lp.tri(mid + side, tip, mid - side, lightened(col, 0.06))
		end
	end

	-- Grass tufts and flower clumps are baked models (tools/bake_props.py),
	-- set down in little groups.
	local function tuft(lp: any, p: vector)
		if job then
			for _ = 1, rng.int(2, 4) do
				local q = p + vec(rng.range(-0.5, 0.5), 0, rng.range(-0.5, 0.5))
				local form = if desert then 3 else rng.int(0, 2)
				table.insert(job.trees, { `assets/props/tuft-{form}.glb`, q, rng.float() * TAU, rng.range(0.9, 1.6) })
			end
			return
		end
		local col = lightened(mix(GRASS, MEADOW, rng.float()), 0.05)
		for _ = 1, 3 do
			local a = rng.float() * TAU
			local dir = vec(cos(a), 0, sin(a))
			local turned = vec(cos(a + 1.4), 0, sin(a + 1.4))
			local back = vec(cos(a + pi / 2), 0, sin(a + pi / 2))
			lp.tri(p + dir * 0.12, p - dir * 0.12, p + turned * 0.1 + vec(0, 0.45, 0), col, p + vec(0, 0.2, 0) - back * 0.3)
		end
	end


	-- ── One chunk, a slice at a time ────────────────────────────────────────

	local function start(k: number, slot: any)
		local s0 = k * CHUNK
		local s1 = min(s0 + CHUNK, course.total - 1.0)
		local mid = s0 + CHUNK * 0.5
		local ox, oz = course.centre(mid)
		local oy = course.base_height(mid)
		props.clear()
		water.clear()
		rng = Rng.new(course.seed * 31 + 5 + k * 7919)
		slot.k = -1
		job = {
			k = k, slot = slot, s0 = s0, s1 = s1, ox = ox, oy = oy, oz = oz,
			stage = "rows", r = 0, i = 1, s = s0, trees = {},
			row = nil, row_y = nil, next_row = nil, next_y = nil,
		}
	end

	-- A point of the mountain in the chunk's own space.
	L = function(s: number, d: number, y: number?): vector
		local x, yy, z = course.world(s, d, y)
		return vec(x - job.ox, yy - job.oy, z - job.oz)
	end

	local function terrain_row(s: number): ({ vector }, { number })
		local c = course
		local pts, ys = table.create(ncols), table.create(ncols)
		local ox, oy, oz = job.ox, job.oy, job.oz
		for i = 1, ncols do
			local d = columns[i]
			local x, y, z
			if abs(d) < CORRIDOR + 3.0 then
				x, y, z = c.world(s, d)
			else
				-- Irregular facets on the valley walls.
				local js = c.detail(s * 3.0, d * 3.0) * 1.4
				local jd = c.detail(d * 3.0 + 50.0, s * 3.0) * 1.8
				x, y, z = c.world(s + js, d + jd)
			end
			pts[i] = vec(x - ox, y - oy, z - oz)
			ys[i] = y
		end
		return pts, ys
	end

	-- Rows are coloured from the mountain's kinds of ground, a vertex at a
	-- time, and then softened: each vertex takes some of its neighbours across
	-- the row and of the row above, so grass runs into dirt and scree over a
	-- metre or two and no border follows the triangles. Built things (asphalt,
	-- planks, roofs) keep their own colour to the edge.
	local SOFTEN = 1 -- 0 off, 1 a little, 2 wide
	local raw: { vector }, crisp: { boolean } = table.create(ncols), table.create(ncols)
	local above: { vector } = table.create(ncols)
	local ground: { number } = table.create(ncols)
	local have_above = false

	local function facet_normal(row: { vector }, nxt: { vector }, i: number): vector
		local j = if i < ncols then i else ncols - 1
		local p0 = row[j]
		local nr = cross(nxt[j] - p0, row[j + 1] - p0)
		local len = magnitude(nr)
		nr = if len > 1e-9 then nr / len else UP
		return if nr.y < 0 then -nr else nr
	end

	local function emit_row(r: number, s: number, row: { vector }, ys: { number }, nxt: { vector })
		local c = course
		if r == 0 then have_above = false end
		for i = 1, ncols do
			local nr = facet_normal(row, nxt, i)
			local d = columns[i]
			local ny = abs(nr.y)
			local kind = c.surface(s, d, sqrt(max(0.0, 1.0 - ny * ny)) / max(ny, 0.05))
			crisp[i] = kind == ASPHALT_S or kind == WOOD_S or kind == ROOF_S
			raw[i] = vertex_color(nr, ys[i], s, d)
			ground[i] = pack_ground()
			-- The first row of a chunk has no row above it in memory: colour
			-- that one from the mountain too, so chunks meet without a seam.
			if SOFTEN > 0 and not have_above then above[i] = vertex_color(nr, ys[i], s - ROW, d) end
		end
		local o = r * ncols * 32
		for i = 1, ncols do
			local col = raw[i]
			if SOFTEN > 0 and not crisp[i] then
				local l, r1 = max(i - 1, 1), min(i + 1, ncols)
				if SOFTEN > 1 then
					local l2, r2 = max(i - 2, 1), min(i + 2, ncols)
					col = (col * 3 + (raw[l] + raw[r1]) * 2 + raw[l2] + raw[r2]) * (0.6 / 9) + (above[i] * 3 + (above[l] + above[r1]) * 2 + above[l2] + above[r2]) * (0.4 / 9)
				else
					col = (col * 2 + raw[l] + raw[r1]) * 0.15 + (above[i] * 2 + above[l] + above[r1]) * 0.1
				end
			end
			-- The slope's own normal at the vertex (the shader rounds the facets
			-- off with it): across its two neighbours, and down to the next row.
			local across = row[min(i + 1, ncols)] - row[max(i - 1, 1)]
			local nr = cross(nxt[i] - row[i], across)
			local len = magnitude(nr)
			nr = if len > 1e-9 then nr / len else UP
			if nr.y < 0 then nr = -nr end
			local p = row[i]
			writef32(terrain, o, p.x)
			writef32(terrain, o + 4, p.y)
			writef32(terrain, o + 8, p.z)
			writef32(terrain, o + 12, nr.x)
			writef32(terrain, o + 16, nr.y)
			writef32(terrain, o + 20, nr.z)
			writef32(terrain, o + 24, pack(col))
			writef32(terrain, o + 28, ground[i])
			o += 32
		end
		for i = 1, ncols do above[i] = raw[i] end
		have_above = true
	end

	local function decorate_row(s: number)
		local lp = props
		local c = course
		for _ = 1, 4 do
			local d = rng.range(-EDGE + 1.0, EDGE - 1.0)
			local ss = s + rng.range(0.0, 4.0)
			local roll = rng.float()
			local kind = c.surface(ss, d, 0.2)
			if not (kind == WATER_S or kind == SCREE_S or kind == TRAIL_S or kind == ASPHALT_S or kind == ICE_S or kind == Course.WOOD) and lp.room() > 600 then
				local p = L(ss, d)
				if snow then
					-- Stones poking out, young spruces, dry grass through the crust.
					if roll < 0.4 then
						table.insert(job.trees, { `assets/props/rock-{rng.int(0, ROCK_FORMS - 1)}.glb`, p - vec(0, 0.1, 0), vec(rng.range(-0.2, 0.2), rng.float() * TAU, rng.range(-0.2, 0.2)), rng.range(0.2, 0.45) })
					elseif roll < 0.7 then
						table.insert(job.trees, { tree_model("spruce-a", rng.int(0, TREE_FORMS - 1)), p, rng.float() * TAU, rng.range(0.1, 0.2) })
					else
						table.insert(job.trees, { "assets/props/tuft-3.glb", p, rng.float() * TAU, rng.range(0.8, 1.2) })
					end
				elseif desert then
					-- Dry ground: barrel cacti, dry grass, pale pebbles.
					if roll < 0.3 then
						table.insert(job.trees, { `assets/props/barrel-{rng.int(0, BARREL_FORMS - 1)}.glb`, p, rng.float() * TAU, rng.range(0.8, 1.3) })
					elseif roll < 0.75 then
						tuft(lp, p)
					else
						lp.blob(p + vec(0, 0.08, 0), vec(0.22, 0.14, 0.2), lightened(STONE, 0.1), rng, 2, 5)
					end
				elseif roll < 0.25 then
					fern(lp, p)
				elseif roll < 0.4 then
					fern(lp, p)
				elseif roll < 0.75 then
					tuft(lp, p)
				else
					table.insert(job.trees, { `assets/props/flowers-{rng.int(0, FLOWER_FORMS - 1)}.glb`, p, rng.float() * TAU, rng.range(1.0, 1.5) })
				end
			end
		end
	end

	-- The meadow itself: squares of grass laid on the slope, wherever the
	-- ground is grass. Thinner up under the trees.
	local SWARD_STEP = if game.phone() then 2.9 else 2.1
	local function sward_row(s: number)
		if snow or desert then return end
		local c = course
		local el, er = c.edges(s)
		local d = max(el - 9.0, -EDGE + 2.0)
		local last = min(er + 9.0, EDGE - 2.0)
		while d < last do
			local ss = s + rng.range(-0.45, 0.45)
			local dd = d + rng.range(-0.45, 0.45)
			d += SWARD_STEP
			local wall = max(dd - er, el - dd)
			if wall > 0.0 and rng.float() < wall / 11.0 then continue end
			local kind = c.surface(ss, dd, 0.2)
			local small = 1.0
			if kind == DIRT_S then
				-- Tussocks where the grass creeps over the earth.
				local creep = c.noise(ss * 3.1 + 830.0, dd * 3.1) * 1.5 + 0.38
				if creep < 0.3 or abs(dd - c.trail_d(ss)) < c.trail_half(ss) + 1.6 then continue end
				small = 0.6 + 0.4 * min(creep, 1.0)
			elseif kind ~= GRASS_S or c.surface(ss, dd - 0.8, 0.2) == TRAIL_S or c.surface(ss, dd + 0.8, 0.2) == TRAIL_S then
				continue
			end
			if c.in_water(ss, dd) or c.in_water(ss - 1.0, dd) or c.in_water(ss + 1.0, dd) then continue end
			local px, pz = L(ss, dd + 0.6) - L(ss, dd - 0.6), L(ss + 0.6, dd) - L(ss - 0.6, dd)
			local up = normalize(cross(px, pz))
			if up.y < 0.0 then up = -up end
			if up.y < 0.72 then continue end
			-- A frame standing on the slope, turned at random about it.
			local a = rng.float() * TAU
			local z = vec(sin(a), 0, cos(a))
			z = normalize(z - up * dot(z, up))
			local x = cross(up, z)
			local turn = vec(math.asin(clamp(-z.y, -1, 1)), math.atan2(z.x, z.z), math.atan2(x.y, up.y))
			local dry = c.noise(ss * 0.9 + 400.0, dd * 0.9) + rng.range(-0.15, 0.15) > (if c.biome == "autumn" then 0.0 else 0.38)
			table.insert(job.trees, { `assets/props/sward-{if dry then "dry" else "green"}{SWARD_LOD}-{rng.int(0, SWARD_FORMS - 1)}.glb`, L(ss, dd), turn, small * rng.range(0.9, 1.25) })
		end
	end

	-- Shrubs in thickets: noise says where a thicket is, thinning at its rim.
	-- Only a look, so they keep clear of the ridden line and stay knee high
	-- beside it.
	local BUSH_TRIES = if game.phone() then 4 else 14
	local function bush_row(s: number)
		if snow or desert then return end
		local c = course
		local el, er = c.edges(s)
		for _ = 1, BUSH_TRIES do
			local ss = s + rng.range(-1.0, 1.0)
			local dd = rng.range(max(el - 7.0, -EDGE + 2.0), min(er + 7.0, EDGE - 2.0))
			local thick = c.noise(ss * 2.2 + 1210.0, dd * 2.2) + rng.range(-0.15, 0.15)
			local away = abs(dd - c.trail_d(ss)) - c.trail_half(ss)
			if thick < 0.02 or away < 1.4 then continue end
			local kind = c.surface(ss, dd, 0.2)
			if (kind ~= GRASS_S and kind ~= DIRT_S) or c.in_water(ss, dd) then continue end
			local gs, gd = c.gradient(ss, dd)
			if gs * gs + gd * gd > 0.8 * 0.8 then continue end
			local size = min(0.8 + thick * 1.3 + rng.range(-0.1, 0.35), 0.6 + away * 0.22)
			local hue = if c.biome == "autumn" and rng.float() < 0.7 then "russet" else "green"
			table.insert(job.trees, { `assets/props/bush-{hue}{SWARD_LOD}-{rng.int(0, BUSH_FORMS - 1)}.glb`, L(ss, dd), rng.float() * TAU, size })
		end
	end

	-- Deliberate patches beside the route make the open slope feel alive
	-- without hiding the riding surface.
	local function verge(s: number)
		local lp = props
		local c = course
		if lp.room() < 400 then return end
		for side = -1, 1, 2 do
			local d = c.trail_d(s) + side * (c.trail_half(s) + rng.range(2.5, 5.0))
			local kind = c.surface(s, d, 0.2)
			if kind == GRASS_S or kind == DIRT_S then
				local gs, gd = c.gradient(s, d)
				if gs * gs + gd * gd <= 0.65 * 0.65 then
					for k = 0, 3 do
						local ss = s + rng.range(-0.9, 0.9)
						local dd = d + rng.range(-0.8, 0.8)
						local p = L(ss, dd)
						if snow then
							table.insert(job.trees, { tree_model("spruce-a", rng.int(0, TREE_FORMS - 1)), p, rng.float() * TAU, rng.range(0.06, 0.12) })
						elseif desert then
							tuft(lp, p)
						elseif k == 0 and c.biome == "forest" then
							fern(lp, p)
						else
							tuft(lp, p)
							-- One kind of flower to a stretch of verge, as they grow.
							table.insert(job.trees, { `assets/props/flowers-{floor(s / 18.0) % FLOWER_FORMS}.glb`, p, rng.float() * TAU, rng.range(1.1, 1.6) })
						end
					end
				end
			end
		end
	end

	local function road_strip(lp: any, road: any, d0: number, d1: number, left: number, right: number, col: vector, lift: number)
		local c0 = course.road_line(road, d0)
		local c1 = course.road_line(road, d1)
		local up = vec(0, lift, 0)
		lp.quad(L(c0 + left, d0) + up, L(c0 + right, d0) + up, L(c1 + right, d1) + up, L(c1 + left, d1) + up, col)
	end

	-- Park parallel to the car road and well away from both trail approaches.
	local PARKING = { -12.0, 12.0, -17.0, 17.0, -22.0, 22.0 }
	local function parking_spot(road: any, side: number): (number?, number?)
		local c = course
		for _, offset in PARKING do
			local d = c.trail_d(road.s) + offset
			local s = c.road_line(road, d) + side * (road.half_width + 2.0)
			if abs(d - c.trail_d(s)) >= c.trail_half(s) + 3.0 and not c.in_water(s, d) then
				local gs, gd = c.gradient(s, d)
				if gs * gs + gd * gd <= 0.45 * 0.45 then
					local clear = true
					for _, o in c.obstacles_near(s) do
						local a, b = o.s - s, o.d - d
						if a * a + b * b < (o.r + 4.5) * (o.r + 4.5) then
							clear = false
							break
						end
					end
					if clear then return s, d end
				end
			end
		end
		return nil, nil
	end

	local function parked_car(lp: any, road: any)
		local c = course
		for side = -1, 1, 2 do
			local s, d = parking_spot(road, side)
			if s and d then
				local body = if floor(road.s) % 2 == 0 then hex("76b9b2") else hex("d78457")
				local glass, rubber = hex("304756"), hex("293038")
				local offset = s - c.road_line(road, d)
				local fwd = normalize(L(c.road_line(road, d + 0.5) + offset, d + 0.5) - L(c.road_line(road, d - 0.5) + offset, d - 0.5))
				local right = normalize(cross(UP, fwd))
				local up = normalize(cross(fwd, right))
				local at = L(s, d)
				local function P(x: number, y: number, z: number): vector
					return at + right * x + up * y + fwd * z
				end
				local function B(x: number, y: number, z: number, sx: number, sy: number, sz: number, col: vector)
					lp.box(P(x, y, z), vec(sx, sy, sz), col, right, up, fwd)
				end
				B(0, 0.7, 0, 1.75, 0.65, 3.5, body)
				B(0, 1.22, 0.2, 1.58, 0.65, 2.1, glass)
				B(0, 1.57, 0.2, 1.68, 0.13, 2.3, hex("eee8d7"))
				for _, x in { -0.83, 0.83 } do
					B(x, 1.23, 0.2, 0.08, 0.66, 0.12, body)
					for _, z in { -1.08, 1.08 } do
						lp.ring(P(x, 0.4, z), 0.3, 0.1, rubber, 8, right, up, fwd)
					end
					B(x * 0.7, 0.8, -1.78, 0.3, 0.18, 0.05, hex("fff1b7"))
					B(x * 0.7, 0.8, 1.78, 0.3, 0.18, 0.05, hex("c94d46"))
				end
				B(0, 0.46, -1.78, 1.77, 0.13, 0.08, hex("c6c7bb"))
				B(0, 0.46, 1.78, 1.77, 0.13, 0.08, hex("c6c7bb"))
				-- Luggage on roof rails makes it read as a trailhead support wagon.
				B(0, 1.73, -0.45, 1.45, 0.07, 0.07, rubber)
				B(0, 1.73, 0.85, 1.45, 0.07, 0.07, rubber)
				B(0, 1.91, 0.2, 1.12, 0.28, 1.35, hex("cdab62"))
				road.parked = { s = s, d = d }
				return
			end
		end
	end

	-- A car road crosses the mountain from side to side: one metre of it.
	local function road_slice(road: any, d: number)
		local lp = props
		local half = road.half_width
		local nxt = min(d + 1.0, road.max_d)
		for lane = 0, 3 do
			road_strip(lp, road, d, nxt, -half + half * 0.5 * lane, -half + half * 0.5 * (lane + 1), ASPHALT, 0.05)
		end
		for side = -1, 1, 2 do
			local edge = side * (half - 0.25)
			road_strip(lp, road, d, nxt, edge - 0.065, edge + 0.065, hex("e9e6cb"), 0.075)
		end
		if floor((d - road.min_d) / 3.0) % 2 == 0 then road_strip(lp, road, d, nxt, -0.075, 0.075, hex("f1ce64"), 0.08) end
		if floor(d - road.min_d) % 8 == 4 then
			for side = -1, 1, 2 do
				local post_s = course.road_line(road, d) + side * (half + 0.7)
				-- Leave both approaches to the bike crossing completely open.
				if abs(d - course.trail_d(post_s)) >= course.trail_half(post_s) + 1.5 then
					local p = L(post_s, d)
					lp.box(p + vec(0, 0.4, 0), vec(0.12, 0.8, 0.12), hex("ede8d8"))
					lp.box(p + vec(0, 0.63, 0), vec(0.135, 0.16, 0.135), hex("303b46"))
				end
			end
		end
	end

	local BUNTING = { vec(0.95, 0.5, 0.3), vec(0.45, 0.7, 0.9), vec(0.98, 0.85, 0.45) }
	local function gate(s: number, finish: boolean)
		local lp = props
		local c = course
		local w = TRACK_HALF + 1.2
		local left, right = L(s, -w), L(s, w)
		local top = max(left.y, right.y) + 4.2
		local wood = lightened(TRUNK, 0.1)
		lp.beam(left - vec(0, 0.5, 0), vec(left.x, top, left.z), 0.35, wood)
		lp.beam(right - vec(0, 0.5, 0), vec(right.x, top, right.z), 0.35, wood)
		local a = vec(left.x, top - 0.2, left.z)
		local b = vec(right.x, top - 0.2, right.z)
		local squares = 16
		local fx, fz = c.forward(s)
		local fwd = vec(fx, 0, fz)
		for i = 0, squares - 1 do
			for j = 0, 1 do
				local p0 = mix(a, b, i / squares) - vec(0, j * 0.5, 0)
				local p1 = mix(a, b, (i + 1) / squares) - vec(0, j * 0.5, 0)
				local col
				if finish then
					col = if (i + j) % 2 == 0 then vec(0.97, 0.97, 0.95) else vec(0.15, 0.16, 0.2)
				else
					col = if j == 0 then vec(0.95, 0.5, 0.3) else vec(0.98, 0.85, 0.45)
				end
				-- Two-sided: the banner is seen from both ends of the run.
				local drop = vec(0, 0.5, 0)
				lp.quad(p0, p1, p1 - drop, p0 - drop, col, (p0 + p1) * 0.5 - vec(0, 0.25, 0) + fwd)
				lp.quad(p0, p1, p1 - drop, p0 - drop, col, (p0 + p1) * 0.5 - vec(0, 0.25, 0) - fwd)
			end
		end
		-- Bunting along the line near the finish.
		if finish then
			for k = 0, 7 do
				local ss = s - 6.0 - k * 5.0
				local rx, rz = c.right(ss)
				local gx, gz = c.forward(ss)
				for side = -1, 1, 2 do
					local p = L(ss, side * (TRACK_HALF + 0.8))
					lp.beam(p, p + vec(0, 1.1, 0), 0.08, wood)
					lp.box(p + vec(0, 1.05, 0), vec(0.6, 0.35, 0.05), BUNTING[k % 3 + 1], vec(rx, 0, rz), UP, vec(-gx, 0, -gz))
				end
			end
		end
	end

	local function waters()
		local c = course
		local s0, s1 = job.s0, job.s1
		-- Streams: a sheet of water sitting in each ditch, rows every half
		-- metre and a few strands across. The shader needs its depth and its
		-- current, a "colour" per corner (see dr_water in surface.wgsl).
		local function wet(depth: number, vx: number, vz: number): vector
			return vec(clamp(depth, 0.0, 2.5) / 2.5, clamp(vx / 12.0 + 0.5, 0.0, 1.0), clamp(vz / 12.0 + 0.5, 0.0, 1.0))
		end
		for _, st in c.streams do
			if st.s >= s0 and st.s < s1 then
				-- The surface at `d`: level over the ditch, never above what
				-- the ditch holds on its lower bank.
				local function level_at(d: number): number
					local mid = c.stream_line(st, d)
					return c.height(mid, d) + 0.42
				end
				local prev, prev_wet = nil, nil
				local d = -CORRIDOR - 6.0
				while d <= CORRIDOR + 6.0 do
					local mid = c.stream_line(st, d)
					local y = level_at(d)
					-- It runs the way the ditch falls, as fast as the drop drives it.
					local fall = (level_at(d - 1.0) - level_at(d + 1.0)) * 0.5
					local speed = min(sqrt(abs(fall)) * 5.0, 5.0) + 0.35
					local x0, _, z0 = c.world(c.stream_line(st, d - 0.5), d - 0.5)
					local x1, _, z1 = c.world(c.stream_line(st, d + 0.5), d + 0.5)
					local run = normalize(vec(x1 - x0, 0, z1 - z0)) * (if fall >= 0.0 then speed else -speed)
					local row, row_wet = {}, {}
					for i, o in STREAM_ACROSS do
						local ground = c.height(mid + o, d)
						-- The outer strands dip under their own bank, so the
						-- waterline is where the ground cuts the sheet.
						local yy = if abs(o) > 1.0 then min(y, ground - 0.05) else y
						local slow = 1.0 - 0.6 * (o / 1.25) ^ 2
						row[i] = L(mid + o, d, yy)
						row_wet[i] = wet(max(yy - ground, 0.0), run.x * slow, run.z * slow)
					end
					if prev then
						water.finish(1)
						for i = 1, #row - 1 do
							water.tri3(prev[i], prev[i + 1], row[i + 1], prev_wet[i], prev_wet[i + 1], row_wet[i + 1])
							water.tri3(prev[i], row[i + 1], row[i], prev_wet[i], row_wet[i + 1], row_wet[i])
						end
					end
					prev, prev_wet = row, row_wet
					-- Stones washed clean along both banks, none in the ridden line.
					for side = -1, 1, 2 do
						if rng.float() < 0.42 and abs(d - c.trail_d(mid)) > c.trail_half(mid) + 0.5 then
							local ss = mid + side * rng.range(0.85, 1.7)
							local size = rng.range(0.1, 0.34)
							table.insert(job.trees, { `assets/props/{if desert then "sandrock" else "rock"}-{rng.int(0, ROCK_FORMS - 1)}.glb`, L(ss, d + rng.range(-0.2, 0.2)) - vec(0, size * 0.25, 0), vec(rng.range(-0.3, 0.3), rng.float() * TAU, rng.range(-0.3, 0.3)), size })
						end
					end
					d += 0.5
				end
			end
		end
		for _, sec in c.sections do
			if sec.kind == "lake" and sec.cs >= s0 and sec.cs < s1 then
				local frozen = sec.frozen
				local level = c.water_level(sec.cs) + (if frozen then 0.03 else 0.0)
				local count = 40
				local centre = L(sec.cs, sec.cd, level)
				local function shore_r(a: number): number
					-- Walk out from the middle to where the shore is.
					local r = 0.0
					while r < 1.6 do
						if c.lake_q(sec, sec.cs + cos(a) * sec.rs * r, sec.cd + sin(a) * sec.rd * r) > 1.18 then break end
						r += 0.05
					end
					return r
				end
				local function shore(a: number): vector
					local r = shore_r(a)
					return L(sec.cs + cos(a) * sec.rs * r, sec.cd + sin(a) * sec.rd * r, level)
				end
				local prev = shore(0)
				for k = 1, count do
					local cur = shore(TAU * k / count)
					if frozen then
						-- Clear ice in the middle, frosted towards the shore
						-- (the shader's ice: dark clear sheet, frost, cracks).
						props.finish(4)
						local deep = lightened(vec(0.55, 0.74, 0.88), rng.range(-0.04, 0.04))
						local frost = vec(0.86, 0.93, 0.98)
						local m0, m1 = mix(centre, prev, 0.55), mix(centre, cur, 0.55)
						props.tri3(centre, m0, m1, deep, deep, deep)
						props.tri3(m0, prev, cur, deep, frost, frost)
						props.tri3(m0, cur, m1, deep, frost, deep)
					else
						-- Rings out from the middle, each corner as deep as the
						-- bed under it.
						water.finish(0)
						local a0, a1 = TAU * (k - 1) / count, TAU * k / count
						local function ring(a: number, edge: vector, t: number): (vector, vector)
							local at = mix(centre, edge, t)
							local reach = magnitude(vec(edge.x - centre.x, 0, edge.z - centre.z)) * t
							local r = shore_r(a) * t
							local depth = if reach < 0.01 then level - c.height(sec.cs, sec.cd) else level - c.height(sec.cs + cos(a) * sec.rs * r, sec.cd + sin(a) * sec.rd * r)
							return at, wet(max(depth, 0.0), 0.0, 0.0)
						end
						for j = 0, 3 do
							local t0, t1 = LAKE_RINGS[j + 1], LAKE_RINGS[j + 2]
							local p00, w00 = ring(a0, prev, t0)
							local p01, w01 = ring(a1, cur, t0)
							local p10, w10 = ring(a0, prev, t1)
							local p11, w11 = ring(a1, cur, t1)
							water.tri3(p00, p10, p11, w00, w10, w11)
							if t0 > 0.0 then water.tri3(p00, p11, p01, w00, w11, w01) end
						end
					end
					prev = cur
				end
				if frozen then
					props.finish(0)
					-- A few cracks scratched across the sheet.
					for _ = 1, 5 do
						local a = rng.float() * TAU
						local p = L(sec.cs + rng.range(-0.3, 0.3) * sec.rs, sec.cd + rng.range(-0.3, 0.3) * sec.rd, level + 0.01)
						for _ = 1, 4 do
							local turn = a + rng.range(-0.6, 0.6)
							local nxt = p + vec(cos(turn), 0, sin(turn)) * rng.range(1.0, 2.2)
							local side = normalize(cross(nxt - p, UP)) * 0.04
							props.quad(p - side, p + side, nxt + side, nxt - side, vec(0.95, 0.98, 1.0))
							p = nxt
						end
					end
					props.finish(0)
				end
			end
		end
	end

	-- Do about `budget` units of work on the chunk under construction (a unit
	-- is roughly a tenth of a millisecond of Luau).
	local function work(budget: number): number
		local j = job
		local c = course
		while budget > 0 do
			local stage = j.stage
			if stage == "rows" then
				-- One extra row past the end gives the last row its normals.
				local r = j.r
				local s = min(j.s0 + r * ROW, c.total - 0.5)
				local pts, ys = terrain_row(s)
				if r > 0 then emit_row(r - 1, j.row_s, j.row, j.row_y, pts) end
				j.row, j.row_y, j.row_s = pts, ys, s
				j.r = r + 1
				budget -= 9
				if j.r > NROWS then
					j.stage = "obstacles"
					j.list = chunk_obs[j.k] or {}
				end
			elseif stage == "obstacles" then
				local o = j.list[j.i]
				if not o then
					j.stage = "gates"
				else
					j.i += 1
					local p = L(o.s, o.d, o.y)
					if o.kind == "tree" then
						tree(props, p, o.look)
					elseif o.kind == "house" then
						house(props, p, o.s, o.yaw or 0.0, o.id)
					elseif o.kind == "hay" then
						hay(props, p)
					else
						rock(props, p, o.r)
					end
					budget -= 2
				end
			elseif stage == "gates" then
				if START_LINE >= j.s0 and START_LINE < j.s0 + CHUNK then gate(START_LINE, false) end
				if c.length >= j.s0 and c.length < j.s0 + CHUNK then gate(c.length, true) end
				j.road = nil
				for _, road in c.roads do
					if road.s >= j.s0 and road.s < j.s0 + CHUNK then
						j.road = road
						j.road_d = road.min_d
						parked_car(props, road)
					end
				end
				waters()
				set_pieces(j.s0, j.s0 + CHUNK)
				j.stage = "road"
				budget -= 12
			elseif stage == "road" then
				local road = j.road
				if not road or j.road_d >= road.max_d - 0.001 then
					j.stage = "verge"
					j.s = j.s0
				else
					for _ = 1, 4 do
						if j.road_d < road.max_d - 0.001 then
							road_slice(road, j.road_d)
							j.road_d += 1.0
						end
					end
					budget -= 3
				end
			elseif stage == "verge" then
				if j.s >= j.s1 then
					j.stage = "deco"
					j.s = j.s0
				else
					verge(j.s)
					j.s += 5.0
					budget -= 3
				end
			elseif stage == "deco" then
				if j.s >= j.s1 then
					j.stage = "upload"
				else
					decorate_row(j.s)
					sward_row(j.s)
					bush_row(j.s)
					j.s += 2.0
					budget -= 9
				end
			elseif stage == "upload" then
				local slot = j.slot
				props.close()
				water.close()
				world.reshape(slot.id, 1, terrain)
				world.reshape(slot.id, 2, water.buf)
				world.reshape(slot.id, 3, props.buf)
				world.set(slot.id, { pos = vec(j.ox, j.oy, j.oz), visible = true })
				j.stage = "release"
				budget -= 5
			elseif stage == "release" then
				-- The slot's old trees and props back to their pools, a few
				-- a tick: a desert chunk holds hundreds.
				local slot = j.slot
				local n = #slot.trees
				if n == 0 then
					j.stage = "place"
					j.place = 1
				else
					local t = slot.trees[n]
					slot.trees[n] = nil
					world.set(t[2], { visible = false })
					table.insert(tree_free[t[1]], t[2])
					budget -= SET_COST
				end
			elseif stage == "place" then
				local slot = j.slot
				local t = j.trees[j.place]
				if t then
					j.place += 1
					local free = tree_free[t[1]]
					local id = if free and #free > 0 then table.remove(free) else nil
					local rot = if type(t[3]) == "vector" then t[3] else vec(0, t[3], 0)
					local at = { pos = vec(j.ox, j.oy, j.oz) + t[2], rot = rot, size = t[4], visible = true }
					if id then
						world.set(id, at)
						budget -= SET_COST
					else
						id = world.spawn(t[1], { pos = at.pos, rot = at.rot, size = at.size, solid = false, tag = "tree" })
						budget -= SPAWN_COST
					end
					table.insert(slot.trees, { t[1], id })
					continue
				end
				slot.k = j.k
				slot.shown = true
				self.built += 1
				self.last_props = props.count() / 3
				self.last_dropped = props.dropped
				job = nil
				return budget
			end
		end
		return budget
	end

	-- ── Which chunks ────────────────────────────────────────────────────────

	local function slot_of(k: number): any
		for _, slot in slots do
			if slot.k == k then return slot end
		end
		return nil
	end

	-- A new mountain: every chunk goes dark until it is built again. Call
	-- once the course's obstacles are all placed.
	function self.set_course(c: any)
		course = c
		pal = PALETTES[c.biome] or PALETTES.alpine
		GRASS, GRASS_DARK, MEADOW, DIRT, DIRT_DARK, STONE, CLIFF, SCREE, SAND, FOREST_FLOOR, FERN = pal[1], pal[2], pal[3], pal[4], pal[5], pal[6], pal[7], pal[8], pal[9], pal[10], pal[11]
		snow, desert = c.biome == "snow", c.biome == "desert"
		last_chunk = floor((c.total - 1.5) / CHUNK)
		table.clear(chunk_obs)
		for _, o in c.obstacles do
			local k = floor(o.s / CHUNK)
			local list = chunk_obs[k]
			if not list then
				list = {}
				chunk_obs[k] = list
			end
			table.insert(list, o)
		end
		job = nil
		for _, slot in slots do
			slot.k = -1
			if slot.shown then
				world.set(slot.id, { visible = false })
				slot.shown = false
			end
			release_trees(slot)
		end
	end

	-- Keep the mountain around `focus_s` built, spending about `budget` units
	-- this tick. Returns true when every chunk in view is there.
	function self.update(focus_s: number, budget: number): boolean
		if not course then return false end
		local first = clamp(floor((focus_s - BEHIND) / CHUNK), 0, last_chunk)
		local last = clamp(floor((focus_s + AHEAD) / CHUNK), 0, last_chunk)
		if last - first + 1 > POOL then first = last - POOL + 1 end
		local complete = true
		while budget > 0 do
			if not job then
				local want = nil
				for k = first, last do
					if not slot_of(k) then
						want = k
						break
					end
				end
				if not want then break end
				-- Reuse the slot furthest outside what is needed.
				local best, far = nil, -1
				for _, slot in slots do
					local dist = if slot.k < 0 then 1e9 elseif slot.k < first then first - slot.k elseif slot.k > last then slot.k - last else -1
					if dist > far then
						best, far = slot, dist
					end
				end
				if not best or far < 0 then break end
				if best.shown then
					world.set(best.id, { visible = false })
					best.shown = false
				end
				-- Its trees go back to the pools as part of the job.
				start(want, best)
			end
			budget = work(budget)
		end
		for k = first, last do
			if not slot_of(k) then complete = false end
		end
		return complete
	end

	-- Chunks in view that are built, out of those needed.
	function self.progress(focus_s: number): number
		if not course then return 0 end
		local first = clamp(floor((focus_s - BEHIND) / CHUNK), 0, last_chunk)
		local last = clamp(floor((focus_s + AHEAD) / CHUNK), 0, last_chunk)
		local have = 0
		for k = first, last do
			if slot_of(k) then have += 1 end
		end
		local part = 0
		if job then part = min(job.r / NROWS, 1) * 0.7 end
		return min(1, (have + part) / (last - first + 1))
	end

	return self
end

return { new = new, CHUNK = CHUNK, PALETTES = PALETTES }
