-- The lanes and the campanile court share a single, level stone inlay.
-- All edges meet at the same height, including those at the market gate.
local M = require("kit/masonry")
local plan = require("old_town_plan")
local v = vector.create
local paving = {}
local width, radius = 1.93, 6.46
local clay, cream, slate = "#a34f36", "#ead2a3", "#555954"
local stone, sand, olive = "#ac8b70", "#cd9c72", "#41665b"
local kerbs = {"#e6c691", "#d9b786", "#edd5aa", "#dcb890"}
local function normal(d) return v(-d.z,0,d.x) end
local function direction(a) return v(math.cos(a),0,math.sin(a)) end
local function turn(a,b) return (b.angle-a.angle)%(math.pi*2) end

local function survey(y)
	local nodes, links = {}, {}
	local function node(p)
		-- Short spurs sometimes stop just inside a through street. Snap
		-- their tips to the existing bend rather than laying a second kerb.
		for _,n in nodes do
			if vector.magnitude(n.p-p)<2.4 then return n end
		end
		local n = {p=p,arms={}}
		table.insert(nodes,n)
		return n
	end
	local function arm(a,b)
		local d = vector.normalize(b.p-a.p)
		local arrow = {p=a.p,d=d,angle=math.atan2(d.z,d.x)}
		table.insert(a.arms,arrow)
		return arrow
	end
	local function link(a,b)
		local u,w = node(a),node(b)
		if u~=w then table.insert(links,{arm(u,w),arm(w,u)}) end
	end
	-- The market already has a pavement at this elevation. Trim its two
	-- side approaches at the edges of that rectangle, not at the shops.
	local function trim(a,b)
		if a.x<=11.1 or a.x>=44.9 or a.z<=66.6 or a.z>=101.4 then return a end
		if b.x<=11.1 or b.x>=44.9 then
			local limit = if b.x<=11.1 then 11.1 else 44.9
			return a+(b-a)*((limit-a.x)/(b.x-a.x))
		end
		return nil
	end
	for _,lane in plan.lanes do
		for i=2,#lane do
			local a,b = lane[i-1],lane[i]
			local u,w = v(a[1],y,a[2]),v(b[1],y,b[2])
			local first,last = trim(u,w),trim(w,u)
			if first and last then link(first,last) end
		end
	end
	link(v(28,y,104),v(28,y,101.4))
	return nodes,links
end

local function junction(n)
	local arms = n.arms
	if #arms==1 then
		-- Square off the paving exactly at the district boundary.
		local a = arms[1]
		a.left = if math.abs(a.d.x)>math.abs(a.d.z) then v(0,0,1/a.d.x) else v(-1/a.d.z,0,0)
		a.right = -a.left
		return
	end
	-- Intersect the two offset lines in each sector. One shared miter per
	-- corner works for bends, three-way junctions and the four-way crossing.
	for i,a in arms do
		local b = arms[i%#arms+1]
		local corner = normal(a.d)+a.d*(1/math.tan(turn(a,b)*.5))
		a.left,b.right = corner,corner
	end
end

local function piazza(n)
	local p,arms = n.p,n.arms
	local rim = {}
	local distance = math.sqrt(radius*radius-width*width)
	local half = math.asin(width/radius)
	for i,a in arms do
		-- Replace a short arc with a chord for each approaching street.
		a.left = normal(a.d)
		a.right = -a.left
		a.p = p+a.d*distance
		table.insert(rim,a.p+a.right*width)
		table.insert(rim,a.p)
		table.insert(rim,a.p+a.left*width)
		local gap = turn(a,arms[i%#arms+1])-2*half
		for j=1,5 do
			table.insert(rim,p+direction(a.angle+half+gap*j/6)*radius)
		end
	end
	for i,outer in rim do
		local nextOuter = rim[i%#rim+1]
		local a,b = vector.normalize(outer-p),vector.normalize(nextOuter-p)
		local function band(lo,hi,color)
			M.face(color,nil,p+a*lo,p+b*lo,p+b*hi,p+a*hi)
		end
		-- A compass below the vault, rays between the piers and a pair
		-- of concentric borders visible from beyond the tower's shadow.
		M.face(if i%2==0 then olive else cream,nil,p,p+b*1.08,p+a*1.08)
		band(1.08,1.31,clay)
		local u,w = p+a*1.31,p+b*1.31
		local l,r = p+a*5.38,p+b*5.38
		M.face(if i%2==0 then cream else sand,24,u,w,r)
		M.face(if i%2==0 then sand else cream,24,u,r,l)
		band(5.38,5.57,olive)
		band(5.57,5.88,if i%2==0 then clay else cream)
		band(5.88,6.03,olive)
		M.face(stone,24,p+a*6.03,p+b*6.03,nextOuter,outer)
	end
end

local function flank(a,b)
	-- Split each lane at its axis. At a T the two sides of the through
	-- street end on different bisectors but meet at the common centre.
	local function line(offset)
		return a.p+a.left*offset,b.p+b.right*offset
	end
	local l,r = line(1.43)
	local u,w = line(1.54)
	local c,d = line(1.82)
	local e,f = line(width)
	M.face(stone,24,a.p,l,r,b.p)
	M.face(slate,nil,l,u,w,r)
	M.face(clay,24,c,e,f,d)
	local count = math.max(1,math.round(vector.magnitude(d-c)/1.62))
	local start,edge = u,c
	for i=1,count do
		local finish = u+(w-u)*(i/count)
		local endEdge = c+(d-c)*(i/count)
		M.face(kerbs[1+i%#kerbs],24,start,edge,endEdge,finish)
		start,edge = finish,endEdge
	end
end

function paving.build(y)
	local nodes,links = survey(y+.01)
	for _,n in nodes do
		table.sort(n.arms,function(a,b) return a.angle<b.angle end)
		if n.p.x==56 and n.p.z==112 then piazza(n) else junction(n) end
	end
	for _,link in links do
		flank(link[1],link[2])
		flank(link[2],link[1])
	end
	M.flush()
end

return paving
