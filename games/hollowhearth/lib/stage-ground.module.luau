-- Collision and stage machinery share the destructible cell map. All coordinates
-- below are metres relative to the centre mark on the stage floor.
local Tiles = require("content/tiles")
local FX = require("lib/paper-fx")
local v = vector.create
local M = {}
local grounds: {[number]: any} = {}

M.hints = {
	"Cross the orchard bridge before its boards give way.",
	"Watch the spray. The next gust pushes airborne Keepers inland.",
	"Land on the raised railway to catch the eastbound express.",
	"The pink mushroom caps spring you to the high ledges.",
	"Dig out the orange carrots to recover health.",
	"Ride the bubbling blowhole to the upper deck.",
	"Watch for sparks. The forge vents fire in turn.",
	"Cross the brass steps in time with the escapement.",
}

local stocks = {
	{"Orchard bank", "Turf"}, {"Storm slate", "Dock board"},
	{"Canyon clay", "Rail sleeper"}, {"Moonstone", "Mushroom cap"},
	{"Cellar loam", "Carrot root"}, {"Grotto shale", "Shell shelf"},
	{"Kiln stone", "Hammered copper"}, {"Clock masonry", "Brass tread"},
}

-- A keeper can make a supply run without ringing the guardian bell.
-- Richer materials occupy only the thin top course, never the infinite
-- foundation or the regenerating brass steps.
local salvage = {
	Tiles.DIRT, Tiles.LOG, Tiles.LOG, Tiles.GLOWCAP,
	Tiles.DIRT, Tiles.CRYSTAL, Tiles.VERDIGRIS, Tiles.STONE,
}

function M.init()
	table.clear(grounds)
	for i, names in stocks do
		for j, name in names do
			local id = 38 + i * 2 + j
			local drop = if i == 1 or i == 4 or i == 5 then Tiles.DIRT else Tiles.STONE
			Tiles.DEF[id] = {name = name, shape = "block", solid = true, hard = if j == 1 then 0.45 else 0.28, tier = 0,
				drop = if j == 2 then salvage[i] else drop}
			cells.material(id, {kind = "solid", hard = 0, bevel = true, debris = if drop == Tiles.DIRT then Tiles.SOIL else Tiles.GRAVEL})
		end
	end
end

local function rect(s: any, x0: number, x1: number, y0: number, y1: number, mat: number, only: number?)
	cells.rect(s.x+x0, s.y+y0, s.x+x1, s.y+y1, mat, only)
end

local function at(s: any, x: number, y: number): number
	return cells.get(s.x+x, s.y+y)
end

local function scraps(s: any, x: number, y: number, kind: string, dir: vector, count: number?)
	FX.scatter(v(s.x+x, s.y+y, 0.68), kind, count or 4, 3.3, 0.16, dir)
end

-- Cut shelf silhouettes out of horizontal layers on the cell grid. The narrower
-- underside leaves space to pass under the ledge, while the top stays walkable.
local function ledge(s: any, x: number, top: number, width: number, base: number, cap: number)
	rect(s, x-width/2, x+width/2, top-0.25, top, cap)
	rect(s, x-width*0.41, x+width*0.38, top-0.50, top-0.25, base)
	rect(s, x-width*0.30, x+width*0.20, top-0.75, top-0.50, base)
end

-- Chamber limits and depth; the lower way always has a solid floor.
local cuts = {
	{-3.25, 0.00, -2.0}, {-3.75, 0.25, -2.5}, {-1.0, 1.0, -1.375}, {-2.25, 0.0, -1.5},
	{-4.0, -0.75, -1.625}, {-3.25, 0.25, -2.0}, {-2.625, -0.5, -1.25}, {-3.75, -0.5, -1.75},
}

local ledges = {
	{{-5.50,3,2.25},{-2.25,4.50,2.75},{8.5,2.50,2.5}},
	{{-5.25,3,2.75},{-1.6,4.375,2.5},{8.6,2.625,2.75}},
	{{-6.00,3,2.25},{1.25,4.625,2.75},{9.5,2.5,2.75}},
	{{-4.25,3,3.0},{0.5,4.875,3.5},{8.25,2.75,3.5}},
	{{-5.25,3,2.75},{-1.625,4.375,2.75},{8.25,2.5,2.5}},
	{{-5.25,3,2.5},{1.0,4.75,3.0},{9.0,2.5,3.0}},
	{{-5.5,3,2.25},{-2.25,4.75,2.5},{8.75,2.75,2.5}},
	{{-5.875,3,2.5},{1.0,4.75,2.375},{8.75,2.5,2.75}},
}

local boards = {-3.125,-2.5,-1.875,-1.25,-0.625}
local roots = {{-4.75,-0.5},{-1.75,-2.125},{1.5,-0.5}}
local steps = {{-4.0,2.875},{-2.25,3.625},{-0.625,4.25}}
local vents = {-1.5,7.625}

-- Negative space below the footlights is part of the playable set. These
-- tapered galleries can be exposed with the pick or entered from the stage pit.
local galleries = {
	{{-5.0,-2.5,-1.3,1.7},{3.6,-2.4,1.0,2.4}},
	{{-4.9,-2.2,-1.0,2.4},{4.0,-2.5,1.4,2.6}},
	{{-4.2,-2.1,-1.0,2.4},{3.0,-2.1,1.5,2.5}},
	{{-4.8,-2.2,-1.7,2.3},{2.1,-2.1,1.3,2.25}},
	{{-1.6,-2.5,0.5,1.8},{1.4,-2.5,0.9,1.9},{3.9,-2.5,1.1,2.1}},
	{{-3.0,-2.6,-0.5,2.5},{1.1,-2.6,1.2,2.4},{4.7,-2.1,1.1,2.6}},
	{{-4.2,-2.4,-0.9,2.0},{1.7,-2.5,1.4,2.3}},
	{{-3.9,-2.6,-0.7,2.0},{1.3,-2.6,1.1,2.6}},
}

local function dig_gallery(s: any, cavity: {number})
	local center, floorY, skew, halfWidth = cavity[1], cavity[2], cavity[3], cavity[4]
	for row=0,13 do
		local t=row/14
		local radius=halfWidth*(1-0.65*t*t)
		local x=center+skew*t*0.45
		rect(s,x-radius,x+radius,floorY+row*0.125,floorY+(row+1)*0.125,Tiles.AIR)
	end
end

local function clock_step(s: any, n: number, mat: number, only: number?)
	local pos = steps[n]
	rect(s, pos[1]-0.625, pos[1]+0.625, pos[2]-0.25, pos[2], mat, only)
end

function M.build(s: any)
	local id = s.id
	if grounds[id] then return end
	local base, cap = 39 + 2*id, 40 + 2*id
	local air, stock = buffer.create(100), buffer.create(100)
	buffer.fill(stock, 0, base)
	for cx = s.x//8-2, s.x//8+1 do
		for cy = s.y//8-2, s.y//8+1 do
			cells.fill(cx, cy, if cy < s.y//8 then stock else air, {scale = 8, jitter = 0})
		end
	end
	grounds[id] = {time=0, boardTimes={}, harvested={}, clockBeat=0}
	local cut = cuts[id]
	for _, cavity in galleries[id] do dig_gallery(s,cavity) end
	rect(s, -16, 16, -0.375, 0, cap)
	rect(s, cut[1], cut[2], cut[3], 0, Tiles.AIR)
	rect(s, cut[1], cut[2], cut[3]-0.25, cut[3], cap)
	-- A step at each side makes it possible to climb out of a mined or dried pool.
	for _, edge in {cut[1],cut[2]-0.5} do
		rect(s, edge, edge+0.5, cut[3], cut[3]*0.5, base)
	end
	-- Keep the low route under each landing clear for the hat and for
	-- arcing spells. The raised rail and its sleepers line up with the pad.
	for _, shelf in ledges[id] do ledge(s, shelf[1], shelf[2], shelf[3], base, cap) end
	if id == 1 then
		rect(s,cut[1],cut[2],cut[3],-1.25,Tiles.WATER,Tiles.AIR)
		for _, x in boards do rect(s,x,x+0.50,-0.25,0,Tiles.PLANKS) end
	elseif id == 2 then
		rect(s,cut[1],cut[2],cut[3],-1.375,Tiles.WATER,Tiles.AIR)
		for _, x in {-2.875,-1.50,-0.125} do rect(s,x-0.25,x+0.25,-1.0,-0.25,cap) end
	elseif id == 3 then
		rect(s,-5.875,1.125,2.75,3,cap)
		for n=0,9 do local x=-5.875+n*0.75; rect(s,x,x+0.375,2.50,2.75,base) end
	elseif id == 4 then
		rect(s,-3.75,-2.375,0,0.25,cap)
	elseif id == 5 then
		for _, root in roots do
			local x,y=root[1],root[2]
			rect(s,x-0.375,x+0.375,y,y+0.375,cap)
			rect(s,x-0.25,x+0.25,y-0.375,y,cap)
			rect(s,x-0.125,x+0.125,y-0.625,y-0.375,cap)
			rect(s,x-0.125,x+0.125,y+0.375,y+0.625,Tiles.GRASS)
		end
	elseif id == 6 then
		rect(s,cut[1],cut[2],cut[3],-0.625,Tiles.WATER,Tiles.AIR)
	elseif id == 7 then
		for _, x in vents do
			local y=if x<0 then cut[3] else 0
			rect(s,x-0.5,x+0.5,y-0.375,y,cap)
			for n=-1,1 do rect(s,x+n*0.25,x+n*0.25+0.125,y-0.25,y,base) end
		end
	elseif id == 8 then
		for n=1,#steps do if n~=2 then clock_step(s,n,cap) end end
	end
end

-- A narrow lined well through the existing world. Only the two lips stand
-- proud of the orchard/coast floor. The stage-side door is open at foot level.
function M.connect(top: any, below: any)
	local ground=grounds[top.id]
	if not ground or not grounds[below.id] or ground.connected then return end
	local floorY = below.y-top.y
	local left, right = -11.75, -10.25
	local base, cap = 39+top.id*2, 40+top.id*2
	rect(top,left,right,floorY,0,Tiles.AIR)
	rect(top,left-0.25,left,floorY-0.375,0.375,base)
	rect(top,right,right+0.25,floorY+2.375,0.375,base)
	rect(top,left-0.25,right+0.25,floorY-0.375,floorY,base)
	rect(top,left-0.375,left,0.375,0.50,cap)
	rect(top,right,right+0.375,0.375,0.50,cap)
	-- Recessed ladder stock stops liquids at the rungs; the continuous side
	-- rails make it visible above the rim before a player steps into the well.
	for _,x in {left+0.125,right-0.25} do
		rect(top,x,x+0.125,floorY,1.375,Tiles.LADDER)
	end
	for i=0,math.floor((1.0-floorY)*2) do
		local y=floorY+i*0.5
		rect(top,left+0.125,right-0.125,y,y+0.125,Tiles.LADDER)
	end
	ground.connected=true
end

local function present(s: any, x: number, y: number, material: number): boolean
	return at(s,x,y)==material
end

function M.tick(s: any, _t: number, dt: number, keepers: {any}, hurt: any)
	local ground=grounds[s.id]
	if not ground then return end
	local occupied=false
	for _,k in keepers do
		if k.alive and math.abs(k.body.x-s.x)<18 and math.abs(k.body.y-s.y)<17 then occupied=true; break end
	end
	if not occupied then return end
	local prev=ground.time
	ground.time+=dt
	local t,id,cap=ground.time,s.id,40+2*s.id
	local beat = math.floor(t*4)~=math.floor(prev*4)
	local gust=t%5.5
	local spout=t%4.5
	local ventTurn=math.floor(t/2.5)%2+1
	local heat=t%2.5
	local vent=vents[ventTurn]
	local ventY=if vent<0 then cuts[7][3] else 0
	local activeVent = id==7 and present(s,vent+0.16,ventY-0.06,cap)
	if beat then
		if id==2 and gust>2.65 and gust<4.2 then scraps(s,-1.75,0.35,"aqua",v(1,0.4,0)) end
		if id==6 and spout>2.1 then scraps(s,-1.5,-0.625,"aqua",v(0,1,0),if spout>3.1 then 8 else 3) end
		if activeVent and heat>1.1 then scraps(s,vent,ventY+0.1,"ember",v(0,1,0),if heat>1.8 then 8 else 3) end
	end
	if id==8 then
		local stepBeat=math.floor(t/1.35)
		if stepBeat~=ground.clockBeat then
			ground.clockBeat=stepBeat
			for i,p in steps do
				if (i+stepBeat)%2==0 then
					clock_step(s,i,Tiles.AIR,cap)
				else
					local clear=true
					for _,k in keepers do
						local b=k.body
						if k.alive and math.abs(b.x-s.x-p[1]) < 0.625+b.w/2 and b.y<s.y+p[2] and b.y+b.h>s.y+p[2]-0.25 then clear=false end
					end
					if clear then clock_step(s,i,cap,Tiles.AIR) end
				end
			end
		end
	end
	for _, k in keepers do
		if not k.alive then continue end
		local b=k.body
		local x,y=b.x-s.x,b.y-s.y
		if math.abs(x)>16 or math.abs(y)>16 then continue end
		if id==1 and b.grounded and math.abs(y)<0.15 then
			for i,bx in boards do
				if ground.boardTimes[i]==nil and x>bx-0.15 and x<bx+0.65 and present(s,bx+0.2,-0.125,Tiles.PLANKS) then
					ground.boardTimes[i]=t+0.50; scraps(s,bx+0.25,0,"kraft",v(0,1,0),3)
				end
			end
		elseif id==2 and gust>3.25 and gust<4.2 and not b.grounded and x>-5 and x<5 and y<5 then
			b.vx=math.min(12,b.vx+38*dt)
		elseif id==3 and b.grounded and x>-5.875 and x<1.125 and math.abs(y-3)<0.15 and at(s,x,y-0.07)==cap then
			b.vx=math.max(b.vx,10.75)
			if beat then scraps(s,x,y,"gold",v(-1,0.15,0),2) end
		elseif id==4 and b.grounded and at(s,x,y-0.05)==cap and (y>1 or (x>=-3.75 and x<=-2.375)) then
			b.vy=19; b.grounded=false; b.jumped=false; scraps(s,x,y,"ash",v(0,1,0),7)
		elseif id==5 then
			for i,root in roots do
				local rx,ry=root[1],root[2]
				if not ground.harvested[i] and math.abs(x-rx)<3.5 and math.abs(y-ry)<3.0 and at(s,rx,ry-0.125)~=cap then
					ground.harvested[i]=true; k.hp=math.min(100,k.hp+24)
					k.toast="Carrot unearthed  +24 health"; k.toast_t=2
					scraps(s,rx,ry+0.25,"gold",v(0,1,0),6)
				end
			end
		elseif id==6 and spout>3.1 and math.abs(x+1.5)<0.85 and y>-2.25 and y<1.4 then
			b.vy=math.max(b.vy,16); b.grounded=false; b.jumped=false
		elseif activeVent and heat>1.85 and math.abs(x-vent)<0.7 and y<ventY+1.8 and y>=ventY-0.2 then
			hurt(k,10,if x<vent then -1 else 1)
		end
	end
	if id==1 then
		for i,expires in ground.boardTimes do
			if expires and t>=expires then
				local x=boards[i]; rect(s,x,x+0.5,-0.25,0,Tiles.AIR,Tiles.PLANKS)
				scraps(s,x+0.25,-0.125,"kraft",v(0,-1,0)); ground.boardTimes[i]=false
			end
		end
	end
end

return M
