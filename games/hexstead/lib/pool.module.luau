--!strict
-- Meshes made once and used again. A new mesh rebuilds the renderer, which
-- stops the picture for a moment, so every generated mesh of the game comes
-- from here: `init` makes the first island's and a blank twin of each for
-- the next island (`P.twin`), and from then on a mesh nobody uses gets its
-- vertices rewritten instead (world.reshape). Meshes are interchangeable
-- when they have the same key: the same triangles, material and radius.
local v = vector.create

local P = {}

local AWAY = v(0, -500, 0) -- where unused meshes wait, hidden

type Kind = { key: string, bytes: number, indices: { number }?, surface: number?, face: number?, roughness: number, radius: number?, sample: buffer? }
local kinds: { [string]: Kind } = {}
local free: { [string]: { number } } = {}
local used: { [number]: string } = {} -- entity id -> key
P.late = 0 -- meshes that had to be made after init (each one is a stall)
local started = false

-- Any triangles at all, three vertices each.
local function filler(bytes: number): buffer
	local buf = buffer.create(bytes)
	for k = 0, bytes // 32 - 1 do
		buffer.writef32(buf, k * 32 + (if k % 3 == 1 then 0 else 8), if k % 3 == 0 then 0 else 1)
		buffer.writef32(buf, k * 32 + 16, 1)
	end
	return buf
end

local made: { [string]: number } = {}

local function make(k: Kind, data: buffer, opts): number
	made[k.key] = (made[k.key] or 0) + 1
	if started then
		P.late += 1
		game.log(`pool: no spare "{k.key}", made one mid-game (reserve more in init)`)
	end
	opts.reshape = k.radius
	-- world.mesh refuses triangles without area, world.reshape does not: a
	-- mesh with some (spare room) starts as a stand-in.
	local first = k.sample or filler(k.bytes)
	local id, err = world.mesh({ { data = first, indices = k.indices, surface = k.surface, face = k.face, roughness = k.roughness } }, opts)
	if not id then error(err) end
	if k.radius and data ~= first then world.reshape(id, 1, data) end
	return id
end

-- A mesh of kind `key` showing the packed vertices `data`. `about` says what
-- the kind is the first time: { surface or face (a picture slot), roughness, radius?, indices? (a
-- function) }. Without a radius the vertices are the same every time.
function P.mesh(key: string, data: buffer, about, opts): number
	local k = kinds[key]
	if not k then
		k = { key = key, bytes = buffer.len(data), indices = about.indices and about.indices(), surface = about.surface, face = about.face, roughness = about.roughness, radius = about.radius, sample = about.indices and data }
		kinds[key], free[key] = k, {}
	end
	local id = table.remove(free[key])
	if id then
		if k.radius then world.reshape(id, 1, data) end
		world.set(id, { pos = opts.pos or v(0, 0, 0), rot = opts.rot or v(0, 0, 0), size = opts.size or 1, tag = opts.tag or "", visible = opts.visible ~= false })
	else
		id = make(k, data, table.clone(opts))
	end
	used[id] = key
	return id
end

-- Make sure `total` meshes of a kind exist, in use or not.
function P.reserve(key: string, total: number)
	local k = kinds[key]
	local blank = k.sample or buffer.create(k.bytes)
	while (made[key] or 0) < total do
		table.insert(free[key], make(k, blank, { pos = AWAY, visible = false, tag = "spare" }))
	end
end

-- A second mesh for each of these: room for the next island while this one
-- still stands.
function P.twin(ids: { number })
	local count: { [string]: number } = {}
	for _, id in ids do
		local key = used[id]
		if key then count[key] = (count[key] or 0) + 1 end
	end
	for key, n in count do P.reserve(key, made[key] + n) end
end

-- From here on a new mesh is a mistake: it is counted and logged.
function P.start() started = true end

-- Rewrite mesh `id` where it stands.
function P.redraw(id: number, data: buffer) world.reshape(id, 1, data) end

-- Give a mesh back; anything that is not from the pool is removed.
function P.remove(id: number)
	local key = used[id]
	if not key then
		world.remove(id)
		return
	end
	used[id] = nil
	world.set_parent(id, nil)
	world.set(id, { pos = AWAY, visible = false, tag = "spare" })
	table.insert(free[key], id)
end

return P
