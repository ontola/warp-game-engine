--!strict
-- A small mesh builder for the island's props and pieces: boxes, prisms,
-- cylinders, cones and roofs, each vertex carrying its colour and finish
-- for surface.wgsl kind 3 (props). Triangles are written flat (three
-- vertices each), packed into a buffer: 32 bytes a vertex.
local Pool = require("lib/pool")
local v = vector.create

local M = {}
M.__index = M

-- Finishes, as surface.wgsl's props read them from uv.y.
M.MATTE, M.GLOSSY, M.GLOW, M.WINDOW, M.TILES, M.PLASTER, M.WOOD, M.CLOTH = 0, 1, 2, 3, 4, 5, 6, 7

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
	return setmetatable({ tris = {}, n = 0 }, M)
end

function M.tri(self, a: vector, b: vector, c: vector, color: string, finish: number?)
	local rg, bl = M.pack(color)
	table.insert(self.tris, { a, b, c, rg, bl + (finish or 0) * 256 })
	self.n += 3
end

-- A triangle with a normal per corner (cloth: shaded round, not flat).
-- One without area is left out.
function M.smooth(self, a: vector, b: vector, c: vector, na: vector, nb: vector, nc: vector, color: string, finish: number?)
	if vector.magnitude(vector.cross(b - a, c - a)) < 1e-7 then return end
	local rg, bl = M.pack(color)
	table.insert(self.tris, { a, b, c, rg, bl + (finish or 0) * 256, na, nb, nc })
	self.n += 3
end

function M.quad(self, a: vector, b: vector, c: vector, d: vector, color: string, finish: number?)
	self:tri(a, b, c, color, finish)
	self:tri(a, c, d, color, finish)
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
	self:quad(a, b, f, e, color, finish)
	self:quad(b, c, g, f, color, finish)
	self:quad(c, d, h, g, color, finish)
	self:quad(d, a, e, h, color, finish)
	self:quad(e, f, g, h, top or color, finish)
end

-- A gable roof over a w x d footprint at height y (ridge along x), with
-- eaves overhanging by `over`.
function M.roof(self, at: vector, w: number, d: number, rise: number, yaw: number, color: string, gable: string, over: number?)
	local o = over or 0.35
	local hw, hd = w / 2 + o, d / 2 + o
	local function P(x: number, y: number, z: number) return at + turn(v(x, y, z), yaw) end
	local a, b, c, dd = P(-hw, 0, -hd), P(hw, 0, -hd), P(hw, 0, hd), P(-hw, 0, hd)
	local r1, r2 = P(-hw, rise, 0), P(hw, rise, 0)
	self:quad(a, b, r2, r1, color, M.TILES)
	self:quad(c, dd, r1, r2, color, M.TILES)
	-- Gable ends, set in from the eaves.
	local ga, gb = P(-w / 2, 0, -d / 2), P(-w / 2, 0, d / 2)
	local gc, gd = P(w / 2, 0, -d / 2), P(w / 2, 0, d / 2)
	self:tri(ga, gb, P(-w / 2, rise * (d / 2) / hd, 0), gable, M.PLASTER)
	self:tri(gd, gc, P(w / 2, rise * (d / 2) / hd, 0), gable, M.PLASTER)
	-- Underside of the eaves, so a low camera sees no hole.
	self:quad(b, a, dd, c, M.mix(color, "#000000", 0.5))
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

-- A lumpy ball (a low-poly rock, bush or crown) of radius r, squashed by sy.
function M.ball(self, at: vector, r: number, sy: number, color: string, seed: number, finish: number?)
	local rings, sides = 4, 7
	local pts = {}
	for i = 0, rings do
		local phi = i / rings * math.pi
		pts[i] = {}
		for k = 0, sides - 1 do
			local th = k / sides * math.pi * 2 + i * 0.4
			local j = 1 + 0.18 * math.sin(seed * 12.9898 + i * 4.1 + k * 7.3)
			pts[i][k] = at + v(math.sin(phi) * math.cos(th) * r * j, math.cos(phi) * r * sy * j + r * sy, math.sin(phi) * math.sin(th) * r * j)
		end
	end
	for i = 0, rings - 1 do
		for k = 0, sides - 1 do
			local k2 = (k + 1) % sides
			self:quad(pts[i][k], pts[i][k2], pts[i + 1][k2], pts[i + 1][k], color, finish)
		end
	end
end

-- The packed vertices. `room` (triangles) leaves space for a bigger mesh of
-- the same kind: the rest of the triangles are points nobody sees.
function M.pack_mesh(self, room: number?): buffer
	local n = #self.tris
	if room and n > room then error(`a mesh of {n} triangles in room for {room}`) end
	local buf = buffer.create((room or n) * 3 * 32)
	local o = 0
	for _, t in self.tris do
		local a, b, c = t[1], t[2], t[3]
		local n = vector.cross(b - a, c - a)
		local len = vector.magnitude(n)
		n = if len > 1e-9 then n / len else v(0, 1, 0)
		for k = 1, 3 do
			local p = t[k]
			local n = t[5 + k] or n
			buffer.writef32(buf, o, p.x); buffer.writef32(buf, o + 4, p.y); buffer.writef32(buf, o + 8, p.z)
			buffer.writef32(buf, o + 12, n.x); buffer.writef32(buf, o + 16, n.y); buffer.writef32(buf, o + 20, n.z)
			buffer.writef32(buf, o + 24, t[4]); buffer.writef32(buf, o + 28, t[5])
			o += 32
		end
	end
	return buf
end

-- Show packed vertices from pack_mesh as an entity from the pool.
-- `far`: the mesh reaches further than 40 m from its origin.
function M.show(data: buffer, opts, far: boolean?): number
	return Pool.mesh(M.key(data, far), data, { surface = 3, roughness = 0.85, radius = if far then 260 else 40 }, opts)
end

function M.key(data: buffer, far: boolean?): string
	return `mk{buffer.len(data) // 96}{if far then "far" else ""}`
end

-- Spawn it: returns the entity id. Remove it with Pool.remove.
function M.spawn(self, opts, room: number?, far: boolean?): number
	return M.show(self:pack_mesh(room), opts, far)
end

return M
