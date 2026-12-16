-- One removable mesh per Old Town lot. The caller places the whole house
-- at its surveyed yaw. All dimensions below are relative to its XZ centre.
local M = require("kit/masonry")
local v = vector.create
local X, Y, Z = v(1,0,0), M.up, v(0,0,1)
local stone, linen, iron = "#e7c89b", "#fff1cf", "#4b3631"
local glass, sky = "#254455", "#698992"
local leaf, olive, bloom = "#3e683d", "#8ba242", "#db3657"
local shutters = {"#256861", "#4c6e47", "#426384", "#673d34"}
local clay = {
	{"#ae4227", "#d66137", "#e78656"},
	{"#9b4533", "#c7583e", "#d47751"},
	{"#ae5130", "#e07145", "#ee9262"},
}
local art = {}

-- Thin face-mounted details only need one quad. Right cross up points out.
local function panel(p, right, up, color)
	local a, b = right*.5, up*.5
	M.face(color, nil, p-a-b, p+a-b, p+a+b, p-a+b)
end

local function terrace(lot)
	local p = Y*lot.top
	local x,z = lot.w*.5,lot.d*.5
	M.block(p,lot.w+.22,.15,lot.d+.22,stone)
	for _,s in {-1,1} do
		M.block(p+X*((x-.1)*s)+Y*.42,.2,.76,lot.d,lot.color)
		M.block(p+Z*((z-.1)*s)+Y*.42,lot.w,.76,.2,lot.color)
		if lot.quarter then continue end
		M.block(p+X*((x-.1)*s)+Y*.8,.32,.13,lot.d+.12,linen)
		M.block(p+Z*((z-.1)*s)+Y*.8,lot.w-.52,.13,.32,linen)
	end
	if lot.quarter then
		local c=p-X*.8
		for _,s in {-1,1} do
			for _,k in {-1,1} do M.block(c+v(s*1.95,1.14,k*1.5),.11,2.28,.11,iron) end
		end
		for i=-4,4 do
			local a=c+X*(i*.5)+Y*2.35
			panel(a,X*.5,-Z*3.6,if i%2==0 then linen else "#b8533e")
		end
		return
	end
	local arbor = p+X*1.6-Z*.45
	for _,s in {-1,1} do
		for _,k in {-1,1} do M.block(arbor+v(s*2.15,1.32,k*1.83),.17,2.64,.17,iron) end
		M.block(arbor+v(0,2.64,s*1.83),5.08,.22,.21,iron)
	end
	for i=-5,5 do
		M.block(arbor+v(i*.46,2.78,0),.34,.08,4.35,if i%2==0 then linen else "#43847d")
	end
	for i=-1,1 do M.pot(p+v(-x+1,.08,i*2.45),1.85) end
end

local function roof(lot, tiles, seed)
	if not lot.rise then terrace(lot); return end
	local half, span = lot.w*.5, lot.d*.5+.14
	local rise = lot.rise
	local base = Y*lot.top
	local peak = base + Y*rise
	local rolls = math.ceil(span*2/(if lot.quarter then .90 else .41))
	rolls = math.min(28,rolls)
	for _,s in {-1,1} do
		local front = Z*s
		local edge = base + X*(s*(half+.18))
		local gable = base + front*(lot.d*.5+.04)
		M.face(lot.color, nil, gable-X*(half*s), gable+X*(half*s), gable+Y*rise)
		panel(gable+front*.018+Y*.42, X*(s*.76), Y*.38, stone)
		panel(gable+front*.03+Y*.42, X*(s*.61), Y*.25, iron)

		-- Paired facets catch the sun along each rolled terracotta tile.
		-- Reverse the run on the other pitch to keep the normals upward.
		local step = front*(2*span/rolls)
		local a = -front*span
		for i=1,rolls do
			local b = a + step
			local cap = (a+b)*.5 + Y*.058
			local warm = if (i+seed)%5==0 then tiles[3] else tiles[2]
			M.face(warm, nil, peak+a, peak+cap, edge+cap, edge+a)
			M.face(tiles[1], nil, peak+cap, peak+b, edge+b, edge+cap)
			a = b
		end
		M.block(edge-Y*.034, .27, .20, span*2, iron)
		if not lot.quarter then
			for _,endZ in {-span,span} do
				M.beam(edge+Z*endZ, peak+Z*endZ, .16, tiles[2])
			end
		end
	end
	M.block(peak+Y*.04, .23, .19, span*2+.13, tiles[3])
	if lot.quarter and lot.quarter~="craft" then return end
	local flue = base + X*(lot.side*lot.w*.31) + Z*(lot.d*(if seed%2==0 then -.24 else .24))
	M.block(flue+Y*.69, .69, 1.02, .59, stone)
	M.block(flue+Y*1.29, .52, .22, .45, iron)
	M.block(flue+Y*1.45, .81, .14, .74, tiles[2])
end

local function window(p,t,n,paint,detail,door)
	local height = if door then 2.26 else 1.66
	local c = p + Y*(2.44-height*.5)
	panel(c+n*.036, t*1.36, Y*(height+.17), stone)
	panel(c+n*.052, t*1.16, Y*height, glass)
	panel(c+n*.06+Y*(height*.295), t*1.15, Y*(height*.40), sky)
	panel(c+n*.073, t*.065, Y*height, linen)
	panel(c+n*.074+Y*(height*.09), t*1.16, Y*.073, linen)
	for _,s in {-1,1} do
		local blade = c + t*(.89*s) + n*.10
		local wing = t*.47+n*(s*.095)
		panel(blade, wing, Y*(height+.08), paint)
		if detail then
			for _,k in {-1,1} do
				panel(blade+Y*(k*height*.32)+n*.017, wing, Y*.07, iron)
			end
		end
	end
	local sill = c-Y*(height*.5+.066)
	if detail and not door then
		M.box(sill+n*.16, t*1.49, Y*.116, n*.23, linen)
	else
		panel(sill+n*.081, t*1.44, Y*.12, linen)
	end
end

local function planter(p,t,n,tiles)
	local pot = p + n*.27 + Y*.77
	M.box(pot, t*1.06, Y*.22, n*.30, tiles[1])
	for i=-2,2 do
		local root = pot + t*(i*.17) + Y*.09
		local tip = root + Y*(if i%2==0 then .20 else .29) + n*.19
		M.face(leaf, nil, root-t*.16, root+t*.16, tip)
		M.face(olive, nil, root-t*.14+n*.22, root+t*.14+n*.22, tip)
		if i%2==0 then panel(tip+n*.026, t*.136, Y*.127, bloom) end
	end
end

local function balcony(p,t,n)
	local foot = p + Y*.12
	M.box(foot+n*.39, t*2.52, Y*.16, n*.70, stone)
	local rail = foot + Y*.99
	M.box(rail+n*.71, t*2.44, Y*.081, n*.083, iron)
	for _,s in {-1,1} do
		M.box(rail+t*(1.18*s)+n*.38, t*.082, Y*.081, n*.68, iron)
	end
	-- Folded uprights have a visible edge from both ends of the lane.
	for i=-5,5 do
		local post = foot+Y*.54+t*(math.clamp(i,-4,4)*.295)+n*(if math.abs(i)==5 then .38 else .71)
		panel(post, t*.054, Y*.91, iron)
		panel(post, n*(if i<0 then .054 else -.054), Y*.91, iron)
	end
end

local function awning(p,t,n,stripe,home,compact)
	local width = if home then 2.62 else 3.03
	local depth = if home then .63 elseif compact then .78 else .88
	local fall = n*depth-Y*.32
	local half = if compact then 2 else 3
	local strip = width/(2*half+1)
	for i=-half,half do
		local color = if home or i%2==0 then stripe else linen
		local back = p+Y*3.07+n*.045+t*(i*strip)
		local across = t*strip
		panel(back+fall*.5, across, fall, color)
		if home then
			local a, b, top = back-across*.5, back+across*.5, back+Y*.06
			M.face(color, nil, top, a, a+fall, top+fall)
			M.face(color, nil, b, top, top+fall, b+fall)
			M.face(color, nil, a+fall, b+fall, top+fall)
		else
			panel(back+fall*.5, -across, fall, color)
		end
		panel(back+fall-Y*.075, across, Y*.15, color)
	end
end

local function entry(p,t,n,lot,paint,tiles)
	if lot.index==1 then
		-- The glazed lobby already owns its door, windows and trim.
		awning(p,t,n,paint,false,lot.quarter)
		return
	end
	for _,s in {-1,1} do
		M.box(p+t*(1.105*s)+Y*1.275+n*.145, t*.21, Y*2.55, n*.21, stone)
	end
	M.box(p+Y*2.66+n*.16, t*2.58, Y*.22, n*.25, linen)
	local home = lot.index==3
	local grocery = lot.side==-1
	local stripe = if home then tiles[2] elseif lot.quarter then paint elseif grocery then leaf else tiles[1]
	awning(p,t,n,stripe,home,lot.quarter)
	if home then return end
	-- An olive sprig or a demitasse above the striped shop canopy.
	local crest = p+Y*3.52+n*.08
	panel(crest, t*1.15, Y*.75, stone)
	panel(crest+n*.015, t*1.03, Y*.64, iron)
	local icon = crest+n*.03
	if grocery then
		panel(icon, t*.045, Y*.49, olive)
		for _,s in {-1,1} do
			local a = icon+Y*(s*.07)
			M.face(olive,nil,a,a+t*(s*.22),a+t*(s*.29)+Y*(s*.14))
		end
	else
		panel(icon-t*.045, t*.41, Y*.23, linen)
		panel(icon+t*.186, t*.152, Y*.12, linen)
		panel(icon-Y*.17, t*.61, Y*.047, linen)
	end
end

local colors = {
	harbor={"#23648a","#257a86","#3e6089"},
	hill={"#58693a","#3e6747","#667d45"},
	craft={"#983f31","#a0592d","#763b34"},
}

-- Full shutters on the lane, painted leaves and sills on the side streets.
local function quarterWalls(lot,tiles,seed,floors,lane)
	local palette = colors[lot.quarter]
	local paint = palette[1+seed%#palette]
	local trim = if lot.quarter=="harbor" then linen else stone
	for _,n in {Z,lane,-Z,-lane} do
		local t = v(n.z,0,-n.x)
		local p = Y*lot.y + n*((if n.x==0 then lot.d else lot.w)*.5)
		local width = if n.x==0 then lot.w else lot.d
		local entrance = if lot.index==1 then n==Z else n==lane
		panel(p+Y*4.05+n*.05,t*width,Y*.18,trim)
		if entrance then entry(p,t,n,lot,paint,tiles) end
		local count = if entrance then 3 else 2
		for i=1,count do
			local bay = p+t*(width*((i-.5)/count-.5))
			for level=0,floors do
				if level==0 and (lot.index==1 or (entrance and i==2)) then continue end
				local sill = bay+Y*(if level==0 then .36 else 4.2+(level-1)*3.1)
				if entrance then
					window(sill,t,n,paint,false,lot.quarter=="harbor" and i==2 and level==1)
				else
					local c = sill+Y*1.61
					panel(c+n*.032,t*1.46,Y*1.86,trim)
					panel(c+n*.049,t*1.22,Y*1.64,if (i+level+seed)%4==0 then sky else glass)
					panel(c+n*.067,t*.095,Y*1.64,paint)
					panel(c+n*.069,t*1.22,Y*.066,linen)
					if (seed+i+level)%3~=0 then
						for _,s in {-1,1} do
							panel(c+n*.06+t*(s*.91),t*.48,Y*1.70,paint)
						end
						panel(c+n*.086-Y*.92,t*1.66,Y*.125,linen)
					end
				end
			end
		end
		if not entrance then continue end
		local landing = p+Y*4.2
		if lot.quarter=="harbor" then
			-- White ironwork on a shallow sea-facing balcony.
			M.box(landing+Y*.11+n*.24,t*2.15,Y*.15,n*.46,trim)
			local rail = landing+n*.45
			panel(rail+Y*1.07,t*2.12,Y*.086,linen)
			for i=-4,4 do panel(rail+Y*.61+t*(i*.25),t*.06,Y*.89,linen) end
		elseif lot.quarter=="hill" then
			planter(landing,t,n,tiles)
		else
			-- Glazed diamond tiles set into the string course.
			for i=-4,4 do
				local tile = p+Y*4.05+n*.075+t*(width*i/10)
				panel(tile,(t+Y)*.20,(Y-t)*.20,paint)
				panel(tile+n*.012,(t+Y)*.105,(Y-t)*.105,linen)
			end
		end
	end
end

function art.house(lot)
	local ids = {}
	M.begin(function(id) table.insert(ids,id) end)
	local seed = math.floor(lot.seed)+lot.index*7+lot.side
	local tiles = clay[1+seed%#clay]
	local paint = shutters[1+seed%#shutters]
	roof(lot,tiles,seed)
	local floors = math.round((lot.top-lot.y-4.2)/3.1)
	local lane = -X*lot.side
	if lot.quarter then
		quarterWalls(lot,tiles,seed,floors,lane)
		M.finish()
		return ids
	end
	for _,n in {Z, lane, -Z, -lane} do
		local t = v(n.z,0,-n.x)
		local p = Y*lot.y + n*((if n.x==0 then lot.d else lot.w)*.5)
		local width = if n.x==0 then lot.w else lot.d
		local detail = n==Z or n==lane
		local count = if detail then 3 else 2
		local entrance = if lot.index==1 then n==Z else n==lane
		panel(p+Y*4.04+n*.044, t*width, Y*.21, stone)
		panel(p+Y*4.18+n*.061, t*width, Y*.08, linen)
		if entrance then entry(p,t,n,lot,paint,tiles) end
		for i=1,count do
			local bay = p+t*(width*((i-.5)/count-.5))
			if lot.index~=1 and not (entrance and i==2) then
				window(bay+Y*.36,t,n,paint,detail,false)
			end
			for level=1,floors do
				local sill = bay+Y*(4.2+(level-1)*3.1)
				local terrace = n==lane and i==2 and level==1
				window(sill,t,n,paint,detail,terrace)
				if terrace then
					balcony(sill,t,n)
				elseif level==1 and ((n==lane and i~=2) or (n==Z and i==2)) then
					planter(sill,t,n,tiles)
				end
			end
		end
	end
	M.finish()
	return ids
end

return art
