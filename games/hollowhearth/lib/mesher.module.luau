-- Draws the tile world: a fixed pool of chunk meshes made once in init
-- (world.mesh with reshape) and rewritten with world.reshape when the chunk
-- they show changes or another chunk needs the slot. Nothing rebuilds the
-- renderer during play.
--
-- Every quad is four vertices: position, normal and a uv that
-- surface.wgsl reads: u = material * 4 + face (0 front, 1 side, 2 top,
-- 3 back wall), v = emitted light * 64 (whole part) + daylight (fraction).

local T = require("content/tiles")
local World = require("lib/world")

local C = World.C
local POOL = 64
local QUADS = 1100 -- per chunk; the rest are dropped (and counted)
local VERTS = QUADS * 4
local BYTES = VERTS * 32
local RADIUS = 12.5
local readu8 = buffer.readu8
local writef32 = buffer.writef32
local floor = math.floor

local M = { dropped = 0, built = 0, pool = POOL }

local slots: { any } = {}
local where: { [number]: any } = {} -- chunk key -> slot
local data = buffer.create(BYTES)
local zero = buffer.create(BYTES)

function M.init(kind: number)
	local indices = table.create(QUADS * 6)
	for q = 0, QUADS - 1 do
		local b = q * 4
		table.insert(indices, b + 1) table.insert(indices, b + 2) table.insert(indices, b + 3)
		table.insert(indices, b + 1) table.insert(indices, b + 3) table.insert(indices, b + 4)
	end
	table.clear(slots)
	table.clear(where)
	for i = 1, POOL do
		local id, err = world.mesh({ { data = zero, indices = indices, surface = kind, roughness = 1.0 } },
			{ reshape = RADIUS, solid = false, visible = false, pos = vector.create(-100, -100 - i * 30, 0), tag = "chunk" })
		if not id then error(`mesher: {err}`) end
		slots[i] = { id = id, k = -1 }
	end
end

-- The light grid of the chunk being built and its origin.
local grid: buffer = buffer.create(4)
local gx0, gy0 = 0, 0
local N = C + 2
local function sky(x: number, y: number): number
	-- Average of the four tiles around the corner nearest (x, y).
	local cx, cy = floor(x + 0.5) - gx0, floor(y + 0.5) - gy0
	cx = math.clamp(cx, 1, N - 1)
	cy = math.clamp(cy, 1, N - 1)
	local a = buffer.readf32(grid, ((cy - 1) * N + cx - 1) * 4)
	local b = buffer.readf32(grid, ((cy - 1) * N + cx) * 4)
	local c = buffer.readf32(grid, (cy * N + cx - 1) * 4)
	local d = buffer.readf32(grid, (cy * N + cx) * 4)
	return (a + b + c + d) * 0.25
end

local quads = 0
local ox, oy = 0, 0
local emitgrid: buffer = buffer.create(4)

local function emit_at(x: number, y: number): number
	local cx, cy = floor(x + 0.5) - gx0, floor(y + 0.5) - gy0
	cx = math.clamp(cx, 1, N - 1)
	cy = math.clamp(cy, 1, N - 1)
	local a = buffer.readf32(emitgrid, ((cy - 1) * N + cx - 1) * 4)
	local b = buffer.readf32(emitgrid, ((cy - 1) * N + cx) * 4)
	local c = buffer.readf32(emitgrid, (cy * N + cx - 1) * 4)
	local d = buffer.readf32(emitgrid, (cy * N + cx) * 4)
	return (a + b + c + d) * 0.25
end

local function vert(at: number, x: number, y: number, z: number, nx: number, ny: number, nz: number, u: number)
	writef32(data, at, x - ox)
	writef32(data, at + 4, y - oy)
	writef32(data, at + 8, z)
	writef32(data, at + 12, nx)
	writef32(data, at + 16, ny)
	writef32(data, at + 20, nz)
	writef32(data, at + 24, u)
	local s = math.clamp(sky(x, y), 0, 0.999)
	local e = math.clamp(emit_at(x, y), 0, 1)
	writef32(data, at + 28, floor(e * 63 + 0.5) + s)
end

-- One quad, corners counter-clockwise seen from outside.
local function quad(u: number, nx: number, ny: number, nz: number,
	ax: number, ay: number, az: number, bx: number, by: number, bz: number,
	cx: number, cy: number, cz: number, dx: number, dy: number, dz: number)
	if quads >= QUADS then
		M.dropped += 1
		return
	end
	local at = quads * 128
	vert(at, ax, ay, az, nx, ny, nz, u)
	vert(at + 32, bx, by, bz, nx, ny, nz, u)
	vert(at + 64, cx, cy, cz, nx, ny, nz, u)
	vert(at + 96, dx, dy, dz, nx, ny, nz, u)
	quads += 1
end

local function box(mat: number, x0: number, x1: number, y0: number, y1: number, z0: number, z1: number,
	left: boolean, right: boolean, up: boolean, down: boolean)
	local m = mat * 4
	quad(m, 0, 0, 1, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1)
	if right then quad(m + 1, 1, 0, 0, x1, y0, z1, x1, y0, z0, x1, y1, z0, x1, y1, z1) end
	if left then quad(m + 1, -1, 0, 0, x0, y0, z0, x0, y0, z1, x0, y1, z1, x0, y1, z0) end
	if up then quad(m + 2, 0, 1, 0, x0, y1, z1, x1, y1, z1, x1, y1, z0, x0, y1, z0) end
	if down then quad(m + 1, 0, -1, 0, x0, y0, z0, x1, y0, z0, x1, y0, z1, x0, y0, z1) end
end

local OPAQUE = buffer.create(256)
local SHAPES: { [number]: any } = {}
for id, d in T.DEF do
	buffer.writeu8(OPAQUE, id, if d.shape == "block" then 1 else 0)
	if type(d.shape) == "table" then SHAPES[id] = d.shape end
end

local function build(slot: any, cx: number, cy: number)
	local ch = World.chunk(cx, cy)
	if not ch then return end
	quads = 0
	ox, oy = cx * C + C / 2, cy * C + C / 2
	gx0, gy0 = cx * C - 1, cy * C - 1
	grid, emitgrid = World.light_grid(cx, cy)
	local tiles, walls = ch.tiles, ch.walls
	local x0, y0 = cx * C, cy * C
	local function opaque_at(lx: number, ly: number): boolean
		if lx >= 0 and lx < C and ly >= 0 and ly < C then
			return readu8(OPAQUE, readu8(tiles, ly * C + lx)) == 1
		end
		return readu8(OPAQUE, World.get(x0 + lx, y0 + ly)) == 1
	end
	for ly = 0, C - 1 do
		local y = y0 + ly
		for lx = 0, C - 1 do
			local x = x0 + lx
			local t = readu8(tiles, ly * C + lx)
			if readu8(OPAQUE, t) == 1 then
				box(t, x, x + 1, y, y + 1, -0.5, 0.5,
					not opaque_at(lx - 1, ly), not opaque_at(lx + 1, ly),
					not opaque_at(lx, ly + 1), not opaque_at(lx, ly - 1))
			else
				local w = readu8(walls, ly * C + lx)
				if w ~= 0 then
					quad(w * 4 + 3, 0, 0, 1, x, y, -0.5, x + 1, y, -0.5, x + 1, y + 1, -0.5, x, y + 1, -0.5)
				end
				local s = SHAPES[t]
				if s then
					box(t, x + s[1], x + s[2], y + s[3], y + s[4], s[5], s[6], true, true, true, s[3] > 0)
				end
			end
		end
	end
	-- Collapse the rest to a point.
	local used = quads * 128
	if used < BYTES then buffer.fill(data, used, 0, BYTES - used) end
	world.reshape(slot.id, 1, data)
	world.set(slot.id, { pos = vector.create(ox, oy, 0), visible = true })
	slot.k = World.key(cx, cy)
	slot.quads = quads
	M.built += 1
end

-- Keep the chunks around the observers (camera centres) drawn, nearest
-- first, at most `budget` rebuilt this tick. Returns how many wanted
-- chunks are not drawn yet.
function M.update(observers: { vector }, budget: number): number
	local need: { [number]: number } = {}
	for _, o in observers do
		for cx = floor(o.x - 26) // C, floor(o.x + 26) // C do
			for cy = floor(o.y - 18) // C, floor(o.y + 18) // C do
				if cx < 0 or cx >= World.CW or cy < 0 or cy >= World.CH then continue end
				local k = World.key(cx, cy)
				local dx, dy = (cx + 0.5) * C - o.x, (cy + 0.5) * C - o.y
				local d = dx * dx + dy * dy
				if not need[k] or d < need[k] then need[k] = d end
			end
		end
	end
	-- Rewrite what changed.
	local dirty = World.take_dirty()
	for k in dirty do
		local slot = where[k]
		if slot and budget > 0 then
			build(slot, k % World.CW, k // World.CW)
			budget -= 1
			dirty[k] = nil
		end
	end
	-- Hand back what is left over budget.
	for k in dirty do
		if where[k] then World.redirty(k) end
	end
	-- Free slots nobody needs.
	local free = {}
	for _, slot in slots do
		if slot.k >= 0 and not need[slot.k] then
			where[slot.k] = nil
			slot.k = -1
			world.set(slot.id, { visible = false })
		end
		if slot.k < 0 then table.insert(free, slot) end
	end
	local missing = {}
	for k, d in need do
		if not where[k] then table.insert(missing, { k = k, d = d }) end
	end
	table.sort(missing, function(a, b) return a.d < b.d end)
	for _, m in missing do
		if budget <= 0 or #free == 0 then break end
		local slot = table.remove(free)
		where[m.k] = slot
		build(slot, m.k % World.CW, m.k // World.CW)
		budget -= 1
	end
	local left = 0
	for k in need do
		if not where[k] then left += 1 end
	end
	return left
end

function M.reset()
	for _, slot in slots do
		slot.k = -1
		world.set(slot.id, { visible = false })
	end
	table.clear(where)
end

return M
