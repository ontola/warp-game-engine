--!strict
-- A tiny scene graph of clay pieces, standing in for Godot's Node3D tree so
-- bug.gd's animation code ports as it was: every node has a local position,
-- rotation (Euler, the engine's YXZ order: x pitch, y yaw, z roll) and scale,
-- and children. Leaves are sphere or capsule entities; `flush` works out
-- each leaf's place in the world and moves its entity. A non-uniform scale
-- on a parent stretches its children's sizes along their own axes (the
-- squash and stretch bug.gd does is small enough for that).
local Clay = require("lib/clay")

local sin, cos, asin, atan2, abs, acos, max = math.sin, math.cos, math.asin, math.atan2, math.abs, math.acos, math.max
local vec = vector.create
local normalize, magnitude = vector.normalize, vector.magnitude
local ZERO, ONE = vec(0, 0, 0), vec(1, 1, 1)

local M = {}

-- 3x3 rotation as three columns.
type Mat = { x: vector, y: vector, z: vector }

local function euler(r: vector): Mat
	local cx, sx, cy, sy, cz, sz = cos(r.x), sin(r.x), cos(r.y), sin(r.y), cos(r.z), sin(r.z)
	-- Ry * Rx * Rz
	return {
		x = vec(cy * cz + sy * sx * sz, cx * sz, -sy * cz + cy * sx * sz),
		y = vec(-cy * sz + sy * sx * cz, cx * cz, sy * sz + cy * sx * cz),
		z = vec(sy * cx, -sx, cy * cx),
	}
end
M.euler = euler

local function mul(a: Mat, v: vector): vector
	return a.x * v.x + a.y * v.y + a.z * v.z
end
M.mul = mul

local function compose(a: Mat, b: Mat): Mat
	return { x = mul(a, b.x), y = mul(a, b.y), z = mul(a, b.z) }
end

-- Back to YXZ Euler angles for the engine.
local function to_euler(m: Mat): vector
	local m12 = m.z.y -- row 1, column 2
	local x = asin(math.clamp(-m12, -1, 1))
	local y, z
	if abs(m12) < 0.9999 then
		y = atan2(m.z.x, m.z.z)
		z = atan2(m.x.y, m.y.y)
	else
		y = atan2(-m.x.z, m.x.x)
		z = 0
	end
	return vec(x, y, z)
end
M.to_euler = to_euler

-- The rotation that turns +Y towards d.
function M.aim(d: vector): vector
	local l = magnitude(d)
	if l < 1e-6 then return ZERO end
	d /= l
	return vec(acos(math.clamp(d.y, -1, 1)), atan2(d.x, d.z), 0)
end

function M.node(parent: any?, pos: vector?): any
	local n: any = { pos = pos or ZERO, rot = ZERO, scale = ONE, kids = {}, visible = true, parent = parent }
	if parent then table.insert(parent.kids, n) end
	return n
end

local function leaf(parent: any, shape: string, pos: vector, size: vector, look: any): any
	local n = M.node(parent, pos)
	n.shape = shape
	n.size = size
	look = look or {}
	n.id = world.spawn(shape, {
		pos = vec(0, -50, 0), size = size, color = look.color, emissive = look.emissive or 0, roughness = look.roughness or 0.86,
		surface = if look.surface == false then nil else Clay.ENTITY_SURFACE, solid = false, visible = false,
	})
	n.look = look
	return n
end

-- Godot's Clay.ball: a 1 m sphere scaled by size.
function M.ball(parent: any, at: vector, size: vector, color: any, glow: number?): any
	return leaf(parent, "sphere", at, size, { color = color, emissive = glow or 0 })
end

-- Godot's Clay.rod: a capsule from a to b, `width` its radius.
function M.rod(parent: any, from: vector, to: vector, width: number, color: any): any
	local d = to - from
	local len = magnitude(d)
	local n = leaf(parent, "capsule", (from + to) * 0.5, vec(width * 2, max(width * 2, len) * 0.5, width * 2), { color = color })
	n.rot = M.aim(d)
	return n
end

-- A flat hollow ring lying on the ground.
function M.ring(parent: any, at: vector, outer: number, width: number, color: any): any
	local share = width / (outer * 2)
	return leaf(parent, string.format("outline24:%.3f", share), at, vec(outer * 2, 0.02, outer * 2), { color = color, roughness = 0.8, surface = false })
end

function M.set_look(n: any, look: any)
	world.set(n.id, look)
end

-- Every leaf under n, depth first.
function M.leaves(n: any, out: { any }?): { any }
	local list = out or {}
	if n.id then table.insert(list, n) end
	for _, k in n.kids do M.leaves(k, list) end
	return list
end

-- Detach n from its parent, keeping where it is in the world (Godot's
-- top_level): it becomes its own root.
function M.detach(n: any)
	local p = n.parent
	if not p then return end
	local m, pos, scale = M.world_of(n)
	table.remove(p.kids, table.find(p.kids, n) :: number)
	n.parent = nil
	n.pos = pos
	n.rot = to_euler(m)
	n.scale = scale
end

-- A node's world rotation, position and scale.
function M.world_of(n: any): (Mat, vector, vector)
	local chain = {}
	local c = n
	while c do
		table.insert(chain, 1, c)
		c = c.parent
	end
	local m = euler(ZERO)
	local pos, scale = ZERO, ONE
	for _, k in chain do
		pos = pos + mul(m, k.pos * scale)
		m = compose(m, euler(k.rot))
		scale = scale * k.scale
	end
	return m, pos, scale
end

local function flush(n: any, m: Mat, pos: vector, scale: vector, shown: boolean)
	local wpos = pos + mul(m, n.pos * scale)
	local wm = compose(m, euler(n.rot))
	local wscale = scale * n.scale
	local vis = shown and n.visible
	if n.id then
		if vis then
			world.set(n.id, { pos = wpos, rot = to_euler(wm), size = n.size * wscale, visible = true })
			n.shown = true
		elseif n.shown then
			world.set(n.id, { visible = false })
			n.shown = false
		end
	end
	for _, k in n.kids do flush(k, wm, wpos, wscale, vis) end
end

-- Move every entity under root (a node without a parent) to where the tree
-- puts it this tick.
function M.flush(root: any, shown: boolean?)
	flush(root, euler(ZERO), ZERO, ONE, shown ~= false)
end

-- Hide a whole tree.
function M.hide(root: any)
	flush(root, euler(ZERO), ZERO, ONE, false)
end

function M.remove(root: any)
	for _, l in M.leaves(root) do world.remove(l.id) end
end

return M
