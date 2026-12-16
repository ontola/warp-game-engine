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
		M.block(p+X*((x-.1)*s)+Y*.8,.32,.13,lot.d+.12,linen)
		M.block(p+Z*((z-.1)*s)+Y*.8,lot.w-.52,.13,.32,linen)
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
	local rolls = math.min(28, math.ceil(span*2/.41))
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
		for _,endZ in {-span,span} do
			M.beam(edge+Z*endZ, peak+Z*endZ, .16, tiles[2])
		end
	end
	M.block(peak+Y*.04, .23, .19, span*2+.13, tiles[3])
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

local function awning(p,t,n,stripe,home)
	local width = if home then 2.62 else 3.03
	local depth = if home then .63 else .88
	local fall = n*depth-Y*.32
	for i=-3,3 do
		local color = if home or i%2==0 then stripe else linen
		local back = p+Y*3.07+n*.045+t*(i*width/7)
		local across = t*(width/7)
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
		awning(p,t,n,paint,false)
		return
	end
	for _,s in {-1,1} do
		M.box(p+t*(1.105*s)+Y*1.275+n*.145, t*.21, Y*2.55, n*.21, stone)
	end
	M.box(p+Y*2.66+n*.16, t*2.58, Y*.22, n*.25, linen)
	local home = lot.index==3
	local grocery = lot.side==-1
	awning(p,t,n,if home then tiles[2] elseif grocery then leaf else tiles[1],home)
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

function art.house(lot)
	local ids = {}
	M.begin(function(id) table.insert(ids,id) end)
	local seed = math.floor(lot.seed)+lot.index*7+lot.side
	local tiles = clay[1+seed%#clay]
	local paint = shutters[1+seed%#shutters]
	roof(lot,tiles,seed)
	local floors = math.round((lot.top-lot.y-4.2)/3.1)
	local lane = -X*lot.side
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
