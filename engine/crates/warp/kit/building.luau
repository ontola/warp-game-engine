-- Build fixed geometry in init. Plans and edges use world XZ metres, with
-- elevations supplied separately. A registered level need not have a roof.
local F = require("kit/footprint")
local B = {}
local v = vector.create
local UP = v(0, 1, 0)
local EPS = 0.0001

function B.new()
	return {levels = {}}
end

function B.level(building, plan, base, height)
	assert(height > 0, "building: level height must be positive")
	local level = {plan = plan, base = base, height = height}
	table.insert(building.levels, level)
	return level
end

function B.at(building, pos)
	local best, zone
	for _, level in building.levels do
		if pos.y >= level.base - 0.10 - 1e-6 and pos.y < level.base + level.height
			and (not best or level.base > best.base) then
			local here = F.zoneAt(level.plan, pos.x, pos.z)
			if here ~= nil then best, zone = level, here end
		end
	end
	return best, zone
end

local function options(opts)
	local out = if opts then table.clone(opts) else {}
	if out.solid == nil then out.solid = true end
	out.tag = out.tag or "city"
	return out
end

local function edgeVector(a, b)
	local d = v(b.x-a.x, 0, b.z-a.z)
	local length = vector.magnitude(d)
	assert(length > 0, "building: coincident endpoints")
	return d, length
end

function B.wall(a, b, base, height, depth, opts)
	assert(height > 0 and depth > 0, "building: expected positive wall height and depth")
	local d, length = edgeVector(a, b)
	local box = options(opts)
	box.pos = v((a.x+b.x)/2, base+height/2, (a.z+b.z)/2)
	box.rot = v(0, math.atan2(-d.z, d.x), 0)
	box.size = v(length, height, depth)
	return world.spawn("cube", box)
end

function B.opening(edge, base, height, depth, offset, width, sill, head, opts)
	local a, b = edge.a, edge.b
	local d, length = edgeVector(a, b)
	offset = offset or length/2
	local left, right = offset-width/2, offset+width/2
	assert(width > 0 and left >= -EPS and right <= length+EPS, "building: opening outside edge")
	assert(sill >= 0 and head > sill and head <= height and depth > 0, "building: invalid opening")
	local p = if left <= EPS then a else a + d*(left/length)
	local q = if right >= length-EPS then b else a + d*(right/length)
	local ids = {}
	if left > EPS then table.insert(ids, B.wall(a, p, base, height, depth, opts)) end
	if right < length-EPS then table.insert(ids, B.wall(q, b, base, height, depth, opts)) end
	if sill > 0 then table.insert(ids, B.wall(p, q, base, sill, depth, opts)) end
	if head < height then table.insert(ids, B.wall(p, q, base+head, height-head, depth, opts)) end
	return ids
end

function B.steps(a, b, bottom, top, width, opts)
	local d = edgeVector(a, b)
	local box = options(opts)
	local riser = box.riser or 0.15
	box.riser = nil
	assert(top > bottom and width > 0 and riser > 0, "building: expected ascending steps")
	local n = math.max(1, math.ceil((top-bottom)/riser - 1e-6))
	local ids, p = {}, a
	for i = 1, n do
		local q = if i == n then b else a + d*(i/n)
		ids[i] = B.wall(p, q, bottom, (top-bottom)*i/n, width, box)
		p = q
	end
	return ids
end

-- A convex cell is rectangular when its opposite side is the translation
-- of the first along that side's inward normal. This also covers yawed rooms.
local function rectangle(points)
	if #points ~= 4 then return end
	local a, b, c, d = points[1], points[2], points[3], points[4]
	local axis, length = edgeVector(a, b)
	local normal = v(-axis.z, 0, axis.x)/length
	local depth = vector.dot(d-a, normal)
	local shift = normal*depth
	if depth > 0 and vector.magnitude((d-a)-shift) <= EPS and vector.magnitude((c-b)-shift) <= EPS then
		return a+shift/2, b+shift/2, depth
	end
end

local function vertex(part, p, n)
	local i = #part.positions + 1
	part.positions[i], part.normals[i] = p, n
	return i
end

local function triangle(part, a, b, c)
	local t = part.indices
	local i = #t
	t[i+1], t[i+2], t[i+3] = a, b, c
end

-- A centre fan handles collinear vertices along a wall. CCW in XZ
-- faces down, so reverse the top fan. Split normals at all hard edges.
local function extrude(part, points, thickness)
	local centre = v(0, 0, 0)
	for _, p in points do centre += p end
	centre /= #points
	local down = -UP*thickness
	local top = vertex(part, centre, UP)
	local bottom = vertex(part, centre+down, -UP)
	for _, p in points do
		vertex(part, p, UP)
		vertex(part, p+down, -UP)
	end
	for i, a in points do
		local j = i % #points + 1
		triangle(part, top, top+2*j, top+2*i)
		triangle(part, bottom, bottom+2*i, bottom+2*j)
		local b = points[j]
		local outward = v(b.z-a.z, 0, a.x-b.x)
		local k = vertex(part, a+down, outward)
		vertex(part, a, outward)
		vertex(part, b, outward)
		vertex(part, b+down, outward)
		triangle(part, k, k+1, k+2)
		triangle(part, k, k+2, k+3)
	end
end

-- world.mesh uses a box collider. Instead take thin strips parallel to
-- the longest edge and intersect both ends with every interior half-plane.
-- Convexity keeps the whole box inside, including beside a stairwell.
local function contacts(ids, points, top, thickness, tag, spacing)
	local origin, dx, dz, longest = nil, 0, 0, 0
	for i, p in points do
		local q = points[i % #points + 1]
		local x, z = q.x-p.x, q.z-p.z
		local length = math.sqrt(x*x+z*z)
		if length > longest then origin, dx, dz, longest = p, x, z, length end
	end
	-- Keep projections in scalar precision. A tiny spurious slope on a
	-- near-parallel edge can remove an entire strip beside that edge.
	local localPoints, span = {}, 0
	for i, p in points do
		local x, z = p.x-origin.x, p.z-origin.z
		localPoints[i] = {x = (x*dx+z*dz)/longest, z = (z*dx-x*dz)/longest}
		span = math.max(span, localPoints[i].z)
	end
	if span <= EPS then return end
	local n = math.max(2, math.ceil((span-EPS)/spacing))
	local depth = span/n
	local run
	local function flush()
		if not run then return end
		local x, z = (run.left+run.right)/2, (run.start+run.stop)/2
		local p = v(origin.x+(x*dx-z*dz)/longest, top-thickness/2, origin.z+(x*dz+z*dx)/longest)
		table.insert(ids, world.spawn("cube", {
			pos = p, rot = v(0, math.atan2(-dz, dx), 0),
			size = v(run.right-run.left, thickness, run.stop-run.start),
			tag = tag, visible = false, solid = true,
		}))
		run = nil
	end
	for i = 1, n do
		local z0, z1 = (i-1)*depth, i*depth
		local left, right = -math.huge, math.huge
		for j, a in localPoints do
			local b = localPoints[j % #localPoints + 1]
			if math.abs(a.z-b.z) > EPS then
				local slope = (b.x-a.x)/(b.z-a.z)
				local x0, x1 = a.x+(z0-a.z)*slope, a.x+(z1-a.z)*slope
				if b.z > a.z then right = math.min(right, x0, x1)
				else left = math.max(left, x0, x1) end
			end
		end
		if run and math.abs(run.firstLeft-left) <= EPS and math.abs(run.firstRight-right) <= EPS
			and math.min(run.right, right)-math.max(run.left, left) > EPS then
			-- Merge parallel runs using their shared interior.
			run.left, run.right = math.max(run.left, left), math.min(run.right, right)
			run.stop = z1
		else
			flush()
			if right-left > EPS and right-left < math.huge then
				run = {start = z0, stop = z1, left = left, right = right, firstLeft = left, firstRight = right}
			end
		end
	end
	flush()
end

function B.slab(plan, top, thickness, opts)
	assert(thickness > 0, "building: slab thickness must be positive")
	local box = options(opts)
	local spacing = box.contact_spacing or 0.12
	assert(spacing > 0 and spacing < math.huge, "building: expected positive contact_spacing")
	box.contact_spacing = nil
	local ids, polygons = {}, {}
	for _, cell in plan.cells do
		local a, b, depth = rectangle(cell.points)
		if a then
			table.insert(ids, B.wall(a, b, top-thickness, thickness, depth, box))
		else
			table.insert(polygons, cell.points)
		end
	end
	if #polygons > 0 then
		local part = {positions = {}, normals = {}, indices = {}, color = box.color,
			surface = box.surface, roughness = box.roughness, metal = box.metal}
		for _, points in polygons do extrude(part, points, thickness) end
		local id, err = world.mesh({part}, {pos = UP*top, solid = false, tag = box.tag, visible = box.visible})
		assert(id, err)
		table.insert(ids, id)
		if box.hide_views or box.shadow_only then
			world.set(id, {hide_views = box.hide_views, shadow_only = box.shadow_only})
		end
		if box.solid then
			for _, points in polygons do contacts(ids, points, top, thickness, box.tag, spacing) end
		end
	end
	return ids
end

return B
