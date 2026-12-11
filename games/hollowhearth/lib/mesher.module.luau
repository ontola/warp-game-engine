-- Draws the cell world: a fixed pool of chunk meshes made once in init
-- (world.mesh with reshape) that cells.mesh rewrites when the chunk they
-- show changes or another chunk needs the slot. Nothing rebuilds the
-- renderer during play. A chunk of only air takes no slot.
--
-- cells.mesh writes four vertices a quad with a uv that surface.wgsl
-- reads: u = material * 4 + face (0 front, 1 side, 2 top, 3 back wall),
-- v = emitted light * 64 (whole part) + daylight (fraction).

-- A 32 × 26 m window intersects at most 5 × 5 chunks, even on a seam.
-- Keep room for four disjoint views and the prebuilt theatre scenery.
local POOL = 104
local QUADS = 1000 -- per chunk; the rest are dropped (cells.stats().dropped)
local RADIUS = 6.0
local SIZE = 8.0 -- metres a chunk
local floor = math.floor

local M = { built = 0, pool = POOL }

local slots: { any } = {}
local where: { [number]: any } = {} -- chunk key -> slot, or false (drawn, empty)
local CX = 256

function M.init(kind: number)
	local indices = table.create(QUADS * 6)
	for q = 0, QUADS - 1 do
		local b = q * 4
		table.insert(indices, b + 1) table.insert(indices, b + 2) table.insert(indices, b + 3)
		table.insert(indices, b + 1) table.insert(indices, b + 3) table.insert(indices, b + 4)
	end
	local zero = buffer.create(QUADS * 4 * 32)
	table.clear(slots)
	table.clear(where)
	CX = cells.info().chunks_x
	for i = 1, POOL do
		local id, err = world.mesh({ { data = zero, indices = indices, surface = kind, roughness = 1.0 } },
			{ reshape = RADIUS, solid = false, visible = false, pos = vector.create(-100, -100 - i * 30, 0), tag = "chunk" })
		if not id then error(`mesher: {err}`) end
		slots[i] = { id = id, k = -1 }
	end
end

local function build(slot: any, k: number): boolean
	local q = cells.mesh(k % CX, k // CX, slot.id)
	M.built += 1
	if q == 0 then
		world.set(slot.id, { visible = false })
		slot.k = -1
		where[k] = false
		return false
	end
	world.set(slot.id, { visible = true })
	slot.k = k
	where[k] = slot
	return true
end

-- Keep the chunks around the observers (camera centres) drawn, nearest
-- first, at most `budget` meshed this tick. Returns how many wanted
-- chunks are not drawn yet.
function M.update(observers: { vector }, budget: number): number
	local need: { [number]: number } = {}
	for _, o in observers do
		for cx = floor((o.x - 16) / SIZE), floor((o.x + 16) / SIZE) do
			for cy = floor((o.y - 13) / SIZE), floor((o.y + 13) / SIZE) do
				if cx < 0 or cx >= CX or cy < 0 then continue end
				local k = cy * CX + cx
				local dx, dy = (cx + 0.5) * SIZE - o.x, (cy + 0.5) * SIZE - o.y
				local d = dx * dx + dy * dy
				if not need[k] or d < need[k] then need[k] = d end
			end
		end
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
	for k in where do
		if not need[k] then where[k] = nil end
	end
	-- Rewrite what changed (nearest first), then draw what is missing.
	local todo = {}
	local dirty = cells.dirty()
	for i = 1, #dirty, 2 do
		local k = dirty[i + 1] * CX + dirty[i]
		if need[k] and where[k] ~= nil then table.insert(todo, { k = k, d = need[k] }) end
	end
	table.sort(todo, function(a, b) return a.d < b.d end)
	for _, t in todo do
		if budget <= 0 then break end
		local slot = where[t.k]
		if not slot then
			slot = table.remove(free)
			if not slot then break end
		end
		if not build(slot, t.k) then table.insert(free, slot) end
		budget -= 1
	end
	local missing = {}
	for k, d in need do
		if where[k] == nil then table.insert(missing, { k = k, d = d }) end
	end
	table.sort(missing, function(a, b) return a.d < b.d end)
	for _, m in missing do
		if budget <= 0 or #free == 0 then break end
		local slot = table.remove(free)
		if not build(slot, m.k) then table.insert(free, slot) end
		budget -= 1
	end
	local left = 0
	for k in need do
		if where[k] == nil then left += 1 end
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
