--!strict
-- A small mesh builder for the island's props and pieces: boxes, prisms,
-- cylinders, cones and roofs, each vertex carrying its colour and finish
-- for surface.wgsl kind 3 (props). Triangles are written flat (three
-- vertices each), packed into a buffer: 32 bytes a vertex.
local Pool = require("lib/pool")
local v = vector.create

local M = {}
M.__index = M

-- Finishes, as surface.wgsl's props read them from uv.y. WOOL and CLOUD are
-- shaded round (corner normals), the rest flat.
M.MATTE, M.GLOSSY, M.GLOW, M.WINDOW, M.TILES, M.PLASTER, M.WOOD, M.CLOTH = 0, 1, 2, 3, 4, 5, 6, 7
M.STONE, M.COBBLE, M.GRASS, M.WOOL, M.CLOUD = 8, 9, 10, 11, 12

-- A colour as surface.wgsl's props read it: red and green in one number,
-- blue in the other with the finish (vertex uvs keep about 16 bits).
function M.pack(hex: string): (number, number)
	local r = tonumber(string.sub(hex, 2, 3), 16) or 0
	local g = tonumber(string.sub(hex, 4, 5), 16) or 0
	local b = tonumber(string.sub(hex, 6, 7), 16) or 0
	return r + g * 256, b
end

-- Mix two "#rrggbb" colours: t = 0 is a, 1 is b.
function M.mix(a: string, b: string, t: number): string
	local function ch(h: string, i: number) return tonumber(string.sub(h, i, i + 1), 16) or 0 end
	local out = "#"
	for i = 2, 6, 2 do
		out ..= string.format("%02x", math.clamp(math.floor(ch(a, i) * (1 - t) + ch(b, i) * t + 0.5), 0, 255))
	end
	return out
end

function M.new()
	return setmetatable({ faces = {} }, M)
end

function M.tri(self, a: vector, b: vector, c: vector, color: string, finish: number?)
	local rg, bl = M.pack(color)
	table.insert(self.faces, { a, b, c, c, rg, bl + (finish or 0) * 256 })
end

-- A quad with a normal per corner (cloth, balls: shaded round, not flat).
-- One without area is left out.
function M.smooth(self, a: vector, b: vector, c: vector, d: vector, na: vector, nb: vector, nc: vector, nd: vector, color: string, finish: number?)
	if vector.magnitude(vector.cross(c - a, d - b)) < 1e-7 then return end
	local rg, bl = M.pack(color)
	table.insert(self.faces, { a, b, c, d, rg, bl + (finish or 0) * 256, na, nb, nc, nd })
end

-- `d` closes the triangle a, b, c to a quad: four vertices, not six.
function M.quad(self, a: vector, b: vector, c: vector, d: vector, color: string, finish: number?)
	local rg, bl = M.pack(color)
	table.insert(self.faces, { a, b, c, d, rg, bl + (finish or 0) * 256 })
end

-- Rotate (x, z) by yaw around the origin; yaw 0 keeps +z.
local function turn(p: vector, yaw: number): vector
	local c, s = math.cos(yaw), math.sin(yaw)
	return v(p.x * c + p.z * s, p.y, -p.x * s + p.z * c)
end
M.turn = turn

-- A box from its centre bottom, size (w, h, d), turned by yaw.
function M.box(self, at: vector, size: vector, yaw: number, color: string, finish: number?, top: string?)
	local hw, hd = size.x / 2, size.z / 2
	local function P(x: number, y: number, z: number) return at + turn(v(x, y, z), yaw) end
	local a, b, c, d = P(-hw, 0, -hd), P(hw, 0, -hd), P(hw, 0, hd), P(-hw, 0, hd)
	local e, f, g, h = P(-hw, size.y, -hd), P(hw, size.y, -hd), P(hw, size.y, hd), P(-hw, size.y, hd)
	self:quad(a, e, f, b, color, finish)
	self:quad(b, f, g, c, color, finish)
	self:quad(c, g, h, d, color, finish)
	self:quad(d, h, e, a, color, finish)
	self:quad(e, h, g, f, top or color, finish)
end

-- An n-sided cylinder or cone from radius r1 at the bottom to r2 at the top.
function M.cylinder(self, at: vector, r1: number, r2: number, h: number, sides: number, color: string, finish: number?, cap: boolean?)
	for k = 0, sides - 1 do
		local a1, a2 = k / sides * math.pi * 2, (k + 1) / sides * math.pi * 2
		local p1, p2 = v(math.cos(a1), 0, math.sin(a1)), v(math.cos(a2), 0, math.sin(a2))
		local b1, b2 = at + p1 * r1, at + p2 * r1
		local t1, t2 = at + p1 * r2 + v(0, h, 0), at + p2 * r2 + v(0, h, 0)
		if r2 > 0.001 then
			self:quad(b1, t1, t2, b2, color, finish)
			if cap ~= false then self:tri(at + v(0, h, 0), t2, t1, color, finish) end
		else
			self:tri(b1, at + v(0, h, 0), b2, color, finish)
		end
	end
end

-- A lumpy ball (a rock, a bush, a sack, a fleece) standing on `at`, of
-- radius r and squashed by sy, or with the radii of a vector; lit round when
-- its finish is WOOL.
function M.ball(self, at: vector, r: number | vector, sy: number, color: string, seed: number, finish: number?, lumps: number?, rings: number?, sides: number?)
	local size = if type(r) == "number" then v(r, r * sy, r) else r
	local rings, sides, lump = rings or 4, sides or 7, lumps or 0.18
	local pts, normals = {}, {}
	for i = 0, rings do
		local phi = i / rings * math.pi
		pts[i], normals[i] = {}, {}
		for k = 0, sides - 1 do
			local th = k / sides * math.pi * 2 + i * 0.4
			local j = 1 + lump * math.sin(seed * 12.9898 + i * 4.1 + k * 7.3) * (if i == 0 or i == rings then 0 else 1)
			local dir = v(math.sin(phi) * math.cos(th), math.cos(phi), math.sin(phi) * math.sin(th))
			pts[i][k] = at + dir * size * j + v(0, size.y, 0)
			normals[i][k] = vector.normalize(dir / size)
		end
	end
	for i = 0, rings - 1 do
		for k = 0, sides - 1 do
			local k2 = (k + 1) % sides
			local a, b, c, d = pts[i][k], pts[i][k2], pts[i + 1][k2], pts[i + 1][k]
			local na, nb, nc, nd = normals[i][k], normals[i][k2], normals[i + 1][k2], normals[i + 1][k]
			self:smooth(a, b, c, d, na, nb, nc, nd, color, finish)
		end
	end
end

-- The packed vertices, four a face. `room` (faces) leaves space for a bigger
-- mesh of the same kind: the rest are points nobody sees. Without it there
-- is a little room anyway, so near sizes serve each other.
function M.pack_mesh(self, room: number?): buffer
	local count = #self.faces
	if room and count > room then error(`a mesh of {count} faces in room for {room}`) end
	local buf = buffer.create((room or math.ceil(count / 16) * 16) * 4 * 32)
	local o = 0
	for _, t in self.faces do
		local n = vector.cross(t[3] - t[1], t[4] - t[2])
		local len = vector.magnitude(n)
		n = if len > 1e-9 then n / len else v(0, 1, 0)
		for k = 1, 4 do
			local p = t[k]
			local n = t[6 + k] or n
			buffer.writef32(buf, o, p.x); buffer.writef32(buf, o + 4, p.y); buffer.writef32(buf, o + 8, p.z)
			buffer.writef32(buf, o + 12, n.x); buffer.writef32(buf, o + 16, n.y); buffer.writef32(buf, o + 20, n.z)
			buffer.writef32(buf, o + 24, t[5]); buffer.writef32(buf, o + 28, t[6])
			o += 32
		end
	end
	return buf
end

-- Show packed vertices from pack_mesh as an entity from the pool.
-- `far`: the mesh reaches further than 40 m from its origin. `kind` names a
-- pool of its own: whatever is reserved by number needs one, or a mesh that
-- happens to be as large takes its spares.
function M.show(data: buffer, opts, far: boolean?, kind: string?): number
	return Pool.mesh(M.key(data, far, kind), data, { surface = 3, roughness = 0.85, radius = if far then 260 else 40, quads = true }, opts)
end

function M.key(data: buffer, far: boolean?, kind: string?): string
	return `{kind or "mk"}{buffer.len(data) // 128}{if far then "far" else ""}`
end

-- Spawn it: returns the entity id. Remove it with Pool.remove.
function M.spawn(self, opts, room: number?, far: boolean?, kind: string?): number
	return M.show(self:pack_mesh(room), opts, far, kind)
end

return M
