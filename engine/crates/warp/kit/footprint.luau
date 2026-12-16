-- One floor in metres. Convex cells have disjoint interiors and run CCW
-- in (x,z), so walking a cell boundary always keeps its room on the left.
local F = {}
local v = vector.create
local EPS = 0.0001 -- 0.1 mm, for rounding intersections to Luau vectors

function F.new()
	return {cells = {}, edges = {}}
end

function F.rect(cx, cz, w, d)
	assert(w > 0 and d > 0, "footprint: expected positive width and depth")
	local x0, x1 = cx - w/2, cx + w/2
	local z0, z1 = cz - d/2, cz + d/2
	return {v(x0,0,z0), v(x1,0,z0), v(x1,0,z1), v(x0,0,z1)}
end

-- Use scalar arithmetic until storing a point. Luau numbers preserve more
-- precision than vector intermediates, especially on translated plans.
local function cross(a, b, x, z)
	return (b.x-a.x)*(z-a.z) - (b.z-a.z)*(x-a.x)
end

local function length(a, b)
	local x, z = b.x-a.x, b.z-a.z
	return math.sqrt(x*x + z*z)
end

local function area(points)
	local sum = 0
	for i = 3, #points do
		local p = points[i]
		sum += cross(points[1], points[i-1], p.x, p.z)
	end
	return sum * 0.5
end

local function append(points, p)
	if #points == 0 or length(points[#points], p) > EPS then
		table.insert(points, p)
	end
end

local function close(points)
	if #points > 1 and length(points[1], points[#points]) <= EPS then
		table.remove(points)
	end
	return #points >= 3 and area(points) > EPS*EPS
end

local function polygon(input)
	local points = {}
	for _, p in input do
		assert(typeof(p) == "vector" and math.abs(p.x) < math.huge and math.abs(p.z) < math.huge,
			"footprint: expected finite XZ points")
		append(points, v(p.x, 0, p.z))
	end
	assert(close(points), "footprint: expected a nonempty counterclockwise polygon")
	for i, a in points do
		local b = points[i % #points + 1]
		local tolerance = EPS * length(a, b)
		for _, p in points do
			assert(cross(a, b, p.x, p.z) >= -tolerance, "footprint: expected a convex polygon")
		end
	end
	return points
end

local function side(a, b, p, tolerance)
	local d = cross(a, b, p.x, p.z)
	return if math.abs(d) <= tolerance then 0 else d
end

-- Bisect the remaining convex region. Crossings are computed once and
-- shared by both pieces, including where the cutter meets a diagonal.
local function split(points, a, b)
	local inside, outside = {}, {}
	local tolerance = EPS * length(a, b)
	local p = points[#points]
	local dp = side(a, b, p, tolerance)
	for _, q in points do
		local dq = side(a, b, q, tolerance)
		if dp*dq < 0 then
			local t = dp / (dp-dq)
			local hit = v(p.x + t*(q.x-p.x), 0, p.z + t*(q.z-p.z))
			append(inside, hit)
			append(outside, hit)
		end
		if dq >= 0 then append(inside, q) end
		if dq <= 0 then append(outside, q) end
		p, dp = q, dq
	end
	return inside, outside
end

-- A point outside the next clip edge cannot be in the intersection. Save
-- that slice and clip only the inside. If a later edge separates the two
-- polygons, retain the original cell to avoid seams from a distant cut.
local function subtract(out, cell, clip)
	local remaining, pieces = cell.points, {}
	for i, a in clip do
		local inside, outside = split(remaining, a, clip[i % #clip + 1])
		if not close(inside) then
			table.insert(out, cell)
			return
		end
		if close(outside) then
			table.insert(pieces, {points = outside, zone = cell.zone})
		end
		remaining = inside
	end
	for _, part in pieces do table.insert(out, part) end
end

function F.add(plan, points, zone)
	local parts = {{points = polygon(points), zone = if zone == nil then 1 else zone}}
	for _, cell in plan.cells do
		local nextParts = {}
		for _, part in parts do subtract(nextParts, part, cell.points) end
		parts = nextParts
		if #parts == 0 then break end
	end
	for _, part in parts do table.insert(plan.cells, part) end
	plan.edges = {}
	return plan
end

function F.cut(plan, points)
	local clip, cells = polygon(points), {}
	for _, cell in plan.cells do subtract(cells, cell, clip) end
	plan.cells, plan.edges = cells, {}
	return plan
end

function F.area(plan)
	local total = 0
	for _, cell in plan.cells do total += area(cell.points) end
	return total
end

function F.zoneAt(plan, x, z)
	for _, cell in plan.cells do
		local points, inside = cell.points, true
		for i, a in points do
			local b = points[i % #points + 1]
			if cross(a, b, x, z) < -EPS * length(a, b) then
				inside = false
				break
			end
		end
		if inside then return cell.zone end
	end
	return nil
end

-- Group segments by their supporting line. Two short room sides may face
-- part of one long side. Along the line their starts and ends delimit every
-- span on which the left and right neighbours are constant.
local function addSide(lines, a, b, zone)
	local line
	for _, l in lines do
		if math.abs(cross(l.a, l.b, a.x, a.z)) <= l.tolerance
			and math.abs(cross(l.a, l.b, b.x, b.z)) <= l.tolerance then
			line = l
			break
		end
	end
	if not line then
		local size = length(a, b)
		line = {a = a, b = b, x = (b.x-a.x)/size, z = (b.z-a.z)/size,
			tolerance = EPS*size, events = {}}
		table.insert(lines, line)
	end
	local ta = (a.x-line.a.x)*line.x + (a.z-line.a.z)*line.z
	local tb = (b.x-line.a.x)*line.x + (b.z-line.a.z)*line.z
	local room = 1
	if ta > tb then a, b, ta, tb, room = b, a, tb, ta, 2 end
	table.insert(line.events, {at = ta, p = a, side = room, zone = zone})
	table.insert(line.events, {at = tb, p = b, side = room})
end

local function walls(edges, events)
	table.sort(events, function(a, b) return a.at < b.at end)
	local i, active = 1, {}
	local last
	while i <= #events do
		-- End old segments before starting new ones at the same vertex.
		local j = i
		while j <= #events and events[j].at-events[i].at <= EPS do
			local e = events[j]
			if e.zone == nil then active[e.side] = nil end
			j += 1
		end
		if j > #events then break end
		for k = i, j-1 do
			local e = events[k]
			if e.zone ~= nil then active[e.side] = e.zone end
		end
		local a, b = events[i].p, events[j].p
		local zone, other = active[1], active[2]
		if zone ~= other then
			if zone == nil then a, b, zone, other = b, a, other, nil end
			if last and last.zone == zone and last.other == other and last.b == a then
				last.b = b
			elseif last and last.zone == zone and last.other == other and last.a == b then
				last.a = a
			else
				last = {a = a, b = b, zone = zone, other = other}
				table.insert(edges, last)
			end
		end
		i = j
	end
end

function F.finish(plan)
	local lines, edges = {}, {}
	for _, cell in plan.cells do
		local points = cell.points
		for i, a in points do addSide(lines, a, points[i % #points + 1], cell.zone) end
	end
	for _, line in lines do walls(edges, line.events) end
	for _, edge in edges do
		local a, b = edge.a, edge.b
		edge.length = length(a, b)
		edge.normal = v((b.z-a.z)/edge.length, 0, (a.x-b.x)/edge.length)
	end
	plan.edges = edges
	return plan
end

return F
