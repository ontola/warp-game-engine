-- Triangulate a hand-cut silhouette and stamp both sides of the card. Paper
-- and hardware keep their own material slots when they share the same tint.
local v = vector.create
local M = {}

local function cross(p, a, b, c)
	return (p[2*b-1]-p[2*a-1])*(p[2*c]-p[2*a]) - (p[2*b]-p[2*a])*(p[2*c-1]-p[2*a-1])
end

-- Ear clipping preserves the notches of beaks, claws, leaves and gear teeth.
function M.triangles(p)
	local n = #p//2
	local area = 0
	for i = 1,n do
		local j = i%n+1
		area += p[2*i-1]*p[2*j] - p[2*j-1]*p[2*i]
	end
	local ring, indices = {}, {}
	for i = 1,n do ring[i] = if area > 0 then i else n+1-i end
	while #ring > 2 do
		local before = #ring
		for i = 1,before do
			local a,b,c = ring[(i-2)%before+1], ring[i], ring[i%before+1]
			if cross(p,a,b,c) <= .0000001 then continue end
			local clear = true
			for _,k in ring do
				if k ~= a and k ~= b and k ~= c and cross(p,a,b,k) >= -.0000001 and cross(p,b,c,k) >= -.0000001 and cross(p,c,a,k) >= -.0000001 then
					clear = false break
				end
			end
			if clear then
				table.insert(indices,a) table.insert(indices,b) table.insert(indices,c)
				table.remove(ring,i) break
			end
		end
		assert(#ring < before, "invalid card silhouette")
	end
	return indices
end

function M.face(b, tint, points, indices, dx, dy, depth, surface, steel)
	local key = if steel then tint.." metal" else tint
	local part = b.byColor[key]
	if not part then
		part = { color=tint, roughness=if steel then .36 else 1, metal=if steel then .55 else 0, surface=if steel then surface+12 else surface, positions={}, normals={}, indices={} }
		b.byColor[key] = part
		table.insert(b.layers, part)
	end
	local n = #part.positions
	for i=1,#points,2 do
		table.insert(part.positions, v(points[i]+dx,points[i+1]+dy,depth))
		table.insert(part.normals, v(0,0,1))
	end
	for i=1,#indices,3 do
		local a,d,c = n+indices[i],n+indices[i+1],n+indices[i+2]
		for _,j in {a,d,c,c,d,a} do table.insert(part.indices,j) end
	end
end

return M
