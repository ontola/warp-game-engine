-- Build a furnished floor from its seed and footprint when a visitor
-- approaches a street opening or arrives by lift.
local refuge = require("refuge")
local building = require("kit/building")
local voice = require("movie_sound")
local don = require("biscotti")
local room = {}
local v = vector.create
local WALL, FLOOR, CEILING_SLAB = .23, .024, .17
local finishes = {}
local function finish(color, surface, emissive)
	local look = {color=color, surface=surface, emissive=emissive}
	table.insert(finishes, look)
	return look
end

local STONE = finish("#d8cbb5", 24)
local SLATE = finish("#819390", 24)
local CONCRETE = finish("#acaaa0", 24)
local PLASTER = finish("#e6e0c9", 26)
local CREAM = finish("#eed9c0", 26)
local PALE_GREY = finish("#c4ccc6", 26)
local OAK = finish("#ac764d", 25)
local WALNUT = finish("#81573d", 25)
local CEILING = finish("#eae6d9")
local STEEL = finish("#435c61")
local SCREEN = finish("#386068")
local LINEN = finish("#f1e4c9")
local BRASS = finish("#c28a4b")
local TEAL = finish("#438c87")
local RUSSET = finish("#b85d46")
local INDIGO = finish("#566f88")
local VELVET = finish("#842c47")
local FABRICS = {TEAL, RUSSET, INDIGO}
local models = {}
local function furnishing(name,mirrorX,width,depth)
	local look = {mesh="assets/lounge/"..name..".glb",mirrorX=mirrorX,width=width,depth=depth}
	table.insert(models,look)
	return look
end
local SOFAS = {
	[TEAL]=furnishing("sofa-teal",true), [RUSSET]=furnishing("sofa-rust",true),
	[INDIGO]=furnishing("sofa-indigo",true), [VELVET]=furnishing("sofa-velvet",true),
}
local CAT, HEAD, TAIL = furnishing("cat-body"), furnishing("cat-head"), furnishing("cat-tail")
local MOUTH = {color="#542132"}
local CHAIR = furnishing("chair")
local SINGLE = furnishing("desk-single",false,1.64,.8)
local TWIN = furnishing("desk-twin",false,1.64,.8)
local BOOKS = furnishing("case",false,1.66,.53)
local PLANT = furnishing("planter",false,.84,.84)
local PANEL = furnishing("panel-xiii",false,.48,5.53)
local PANTRY = furnishing("pantry",false,2.24,.73)
-- 3,000 nits at the warm diffuser and 3,400 at the cool panel.
local LIGHT = finish("#fff1d4", nil, .75)
local COOL_LIGHT = finish("#e1f4f7", nil, .85)
local OFFICE_LIGHT = finish("#fff0d9", nil, .76)
local PRINTS = {finish("#528982", 28), finish("#cc865e", 28)}
local CRATES = {finish("#c8aa75", 27), finish("#a68e68", 27), finish("#b47c5b", 27)}
local QUAY_SIGN = finish("#32656b", 11)
local GLASS = {color="#8e9b95", glass=.064, roughness=.055}

-- Warp creates a renderer mesh on first use of a shape/material combination.
-- Register the finite swatches at startup without creating any room entities.
function room.warm(buildings)
	don.warm()
	world.warm("pane", GLASS)
	world.warm("sphere", MOUTH)
	for _, prop in models do world.warm(prop.mesh) end
	for _, look in finishes do world.warm("cube", look) end
	for _,floor in {STONE,SLATE,CONCRETE,OAK,WALNUT,TEAL,RUSSET,INDIGO} do
		world.warm("cube",{surface=if floor.surface then floor.surface+12 else 38,
			color=floor.color,coverage=1})
	end
	local known = {}
	for _, b in buildings do
		local key = b.color .. tostring(b.surface)
		if not known[key] then
			world.warm("cube", {color=b.color, surface=b.surface})
			known[key] = true
		end
	end
end

local function sampler(seed)
	local value = 1 + math.floor(seed) % 2147483646
	return function()
		value = (value * 48271) % 2147483647
		return value / 2147483647
	end
end

-- The GPU window preview uses the same mirror, upholstery and wood as the
-- furnished room. A small set of surface kinds shares meshes between lots.
local function style(kind, draw)
	local mirror = if draw()<.5 then -1 else 1
	local mirrorBit = if mirror<0 then 1 else 0
	if kind=="warehouse" then return mirror, nil, nil, 66+3*mirrorBit end
	local fabric = math.floor(draw()*#FABRICS)
	local dark = (draw()<.5) == (kind=="hotel")
	local variant = mirrorBit + 2*fabric + (if dark then 6 else 0)
	local surface = (if kind=="hotel" then 65 else 64) + 3*variant
	return mirror, FABRICS[fabric+1], if dark then WALNUT else OAK, surface
end

function room.proxy_surface(kind, seed, use)
	local _, _, _, surface = style(kind, sampler(seed))
	-- The second set of 36 keys shares all finishes and orientations.
	if use=="apartment" or use=="factory" or use=="openOffice" then return surface+36 end
	return surface
end

local function reception(depth,draw)
	return depth*(.21+.05*draw())
end

-- The donut shop occupies the street-facing wing across the atrium.
-- Reuse its local coordinates for the fittings, the sign and the seat.
local function shopSeat(b)
	return b.w*.29,b.d*.205
end

-- Reproduce the first two furnishing decisions without streaming the lobby.
-- The board faces south on the return behind the existing reception desk.
function room.stationLayout(b)
	local draw=sampler(b.seed)
	local mirror=style(b.kind,draw)
	local board=v(b.x-mirror*b.w*.36,b.y+2,b.z-b.d*.10+.10)
	local desk=v(b.x-mirror*b.w*.26,b.y+.46,b.z+reception(b.d,draw)+.48)
	local x,z=shopSeat(b)
	return board,desk,v(b.x+mirror*x,b.y,b.z+z)
end

-- These dimensions also drive the distant glaze drawn by pm_ground_floor.
local function sideWindow(b)
	if b.kind=="warehouse" then return 7.2, 0, 2.45, 3.58 end
	if b.kind=="hotel" then return 5.6, 1.4, .85, 3.58 end
	return 7.4, 1.4, .72, 3.58
end

local function storefront(b)
	-- Smaller observation windows keep the loading bays beside the warehouse door.
	if b.kind=="warehouse" then return 2.24, 4.78, 1.02, 2.50 end
	local sill = if b.kind=="hotel" then .60 else .47
	return 1.76, b.w/2-.66, sill, 2.50
end

-- The room probe extends to the middle of the boundary slabs. At a window
-- this is the glass plane, so a reflection heading out sees the street.
function room.light_bounds(b)
	local halfW, halfD = (b.w-WALL)/2, (b.d-WALL)/2
	local y = b.y
	return v(b.x-halfW,y+FLOOR/2,b.z-halfD-(if b.court then b.court.depth else 0)),
		v(b.x+halfW,y+b.h-CEILING_SLAB/2,b.z+halfD)
end

function room.window_distance_sq(b, feet)
	local x, z, eye = math.abs(feet.x-b.x), feet.z-b.z, feet.y-b.y+1.5
	local span, center, sill, head = sideWindow(b)
	local dx = x-((b.w-WALL)/2)
	local dz = math.max(0,math.abs(z-center)-span/2)
	local dy = math.max(sill-eye,0,eye-head)
	local lateral = dx*dx + dy*dy + dz*dz
	local left, right, bottom, top = storefront(b)
	dx, dy, dz = math.max(left-x,0,x-right), math.max(bottom-eye,0,eye-top), z-((b.d-WALL)/2)
	return math.min(lateral, dx*dx + dy*dy + dz*dz)
end

-- The street threshold uses the continuous island collider. Higher up the
-- slab itself supports the walker, even if the room below is also occupied.
room.shaftZ = -5.2
room.front = room.shaftZ+1.8
-- Cut the same shaft through occupied storeys, cornices and roof.
function room.slab(w,d,put)
	local wing=(w-4)/2
	for _,s in {-1,1} do put(s*(2+wing/2),0,wing,d) end
	local back=room.shaftZ-1.8
	put(0,(back-d/2)/2,4,back+d/2)
	put(0,(room.front+d/2)/2,4,d/2-room.front)
end

local function slabs(b,put,floor,lamp)
	b.floorFinish=floor
	if b.lift then
		room.slab(b.w,b.d,function(x,z,w,d)
			put(x,FLOOR/2,z,w,FLOOR,d,floor,b.level>0)
			put(x,b.h-CEILING_SLAB/2,z,w,CEILING_SLAB,d,CEILING)
		end)
	else
		put(0,FLOOR/2,0,b.w-2*WALL,FLOOR,b.d-2*WALL,floor,false)
		put(0,b.h-CEILING_SLAB/2,0,b.w,CEILING_SLAB,b.d,CEILING)
	end
	-- The same command draws each flush diffuser and supplies lights.room
	-- with its size, tint and location. Fill the lift approach as well.
	local function panel(x,z,cd)
		put(x,b.h-CEILING_SLAB-.018,z,1.5,.036,.60,lamp,false,nil,cd)
	end
	for _, xSide in {-1,1} do
		for _, zSide in {-1,1} do
			panel(xSide*b.w*.23,zSide*b.d*.22,if b.kind=="hotel" then 700 else 1250)
		end
	end
	if b.lift then
		panel(0,-1.62,820)
		if b.stationBoard then panel(-b.w*.36,.1,1140) end
		if b.suite then panel(3.75,2.25,880)
		else panel(0,b.d*.18,840) end
	end
end

local function envelope(b, put, pane, wall, floor, lamp)
	local w, d, h = b.w, b.d, b.h
	local thick, lining = WALL, .045
	local doorW, doorH = 2.8, 2.5
	local wing = (w - doorW) / 2
	local exterior = {color=b.color, surface=b.surface}
	-- Outside skins match the distant podium. A thinner interior finish lets
	-- the same facade keep its street-facing windows and plastered inner face.
	for _, side in {-1, 1} do
		local x = side * (w - thick) / 2
		local sideD = d-2*thick
		local function sidePanel(y,z,height,depth)
			put(x,y,z,thick,height,depth,exterior)
			put(x-side*(thick+lining)/2,y,z,lining,height,depth,wall,false)
		end
		local span, windowZ, sill, head = sideWindow(b)
		local left, right = windowZ-span/2, windowZ+span/2
		sidePanel(h/2,(left-sideD/2)/2,h,left+sideD/2)
		sidePanel(h/2,(right+sideD/2)/2,h,sideD/2-right)
		sidePanel(sill/2,windowZ,sill,span)
		sidePanel((h+head)/2,windowZ,h-head,span)
		pane(x,(sill+head)/2,windowZ,span,head-sill,side*math.pi/2)
		put(x,(sill+head)/2,windowZ,.14,head-sill,.085,STEEL)
		local frontX = side * (doorW+wing) / 2
		local frontZ = (d-thick)/2
		local inner, outer, base, top = storefront(b)
		local center, width = (inner+outer)/2, outer-inner
		put(frontX,base/2,frontZ,wing,base,thick,exterior)
		put(frontX-side*thick/2,base/2,d/2-thick-lining/2,wing-thick,base,lining,wall,false)
		-- Slender door jamb, masonry corner pier, aluminium transom and stiles.
		put(side*(inner+doorW/2)/2,(top+base)/2,frontZ,inner-doorW/2,top-base,thick,STEEL)
		put(side*(outer+w/2)/2,(top+base)/2,frontZ,w/2-outer,top-base,thick,exterior)
		pane(side*center,(top+base)/2,frontZ,width,top-base,0)
		local divisions = if b.kind=="office" then 3 else 2
		for i=1,divisions-1 do
			put(side*(inner+width*i/divisions),(top+base)/2,frontZ,.068,top-base,.11,STEEL)
		end
		put(side*center,2.17,frontZ,width,.068,.11,STEEL)
	end
	if b.court then
		-- Keep both joins open. Only the section facing the court is exterior.
		local gap=w-2*b.court.width
		put(0,h/2,(-d+thick)/2,gap,h,thick,exterior)
		put(0,h/2,-d/2+thick+lining/2,gap,h,lining,wall,false)
	else
		put(0,h/2,(-d+thick)/2,w,h,thick,exterior)
		put(0,h/2,-d/2+thick+lining/2,w-2*thick,h,lining,wall,false)
	end
	put(0,(h+doorH)/2,(d-thick)/2,w,h-doorH,thick,exterior)
	put(0,(h+doorH)/2,d/2-thick-lining/2,w-2*thick,h-doorH,lining,wall,false)
	slabs(b,put,floor,lamp)
end

-- Stationary landing doors guard the shaft while the car is elsewhere.
function room.liftDoors(put,h)
	local z=room.front
	local leaves={}
	for _,side in {-1,1} do
		put(side*1.94,h/2,room.shaftZ,.12,h,3.6,STEEL)
		put(side*1.47,1.18,z,1.06,2.36,.16,BRASS)
		local id=put(side*.47,1.18,z-.095,.94,2.36,.07,PALE_GREY)
		table.insert(leaves,{id=id,pos=world.get(id).pos})
	end
	put(0,h/2,z-3.54,4,h,.12,STEEL)
	put(0,(h+2.36)/2,z,4,h-2.36,.16,STEEL)
	put(0,2.58,z+.1,1.10,.09,.06,LIGHT,false)
	put(1.28,1.24,z+.11,.12,.18,.055,LIGHT,false)
	return leaves
end

local function lift(b,put)
	b.leaves=room.liftDoors(put,b.h)
	put(0,.032,room.front+1.22,2.8,.014,2.36,TEAL,false)
	put(0,.043,room.front+2.25,2.6,.008,.075,BRASS,false)
end

local function desk(put,x,z,width,wood)
	put(x,.46,z,width-.22,.88,.94,wood)
	put(x,.955,z,width,.11,1.12,LINEN)
	put(x,1.13,z,.13,.26,.14,STEEL,false)
	put(x,1.40,z,.73,.43,.09,SCREEN,false)
end

local function chair(put,x,z,back,color)
	put(x,.28,z,.58,.51,.58,color,"collider")
	put(x,FLOOR,z,1,1,1,CHAIR,false,if back>0 then math.pi else 0)
end

local function sofa(put,x,z,length,color)
	-- The rounded upholstery shares the old seat and backrest footprint.
	put(x,.32,z,1.03,.62,length,color,"collider")
	put(x+.42,.77,z,.19,.72,length,color,"collider")
	put(x,FLOOR,z,1,1,length/3.4,SOFAS[color],false)
end

-- A cluster faces either the centre of its bay or another bank of screens.
-- Guarantee a worker at one terminal and leave spare desks for visitors.
local function terminals(put,activity,draw,x,z,back,count,paired)
	local busy=1+math.floor(draw()*count)
	local twin=draw()<.55
	for i=1,count do
		local u=x+(i-(count+1)*.5)*1.76
		local yaw=if back>0 then math.pi else 0
		local station=if (draw()<.76)==twin then TWIN else SINGLE
		put(u,FLOOR,z,1,1,1,station,true,yaw)
		chair(put,u,z+back*.84,back,TEAL)
		if i==busy or (not paired and i==busy%count+1 and draw()<.45) then
			activity(if station==TWIN then "designer" else "clerk","sit",u,z+back*.80,yaw)
		end
	end
end

local function meeting(put,activity,draw,x,z,fabric,wood)
	put(x,.395,z,2.77,.76,1.19,wood)
	put(x,.81,z,3.04,.09,1.32,LINEN)
	put(x,.89,z,.31,.069,.29,STEEL,false)
	local flip=if draw()<.5 then -1 else 1
	for _,side in {-1,1} do
		put(x+flip*side*.77,.867,z+side*.41,.24,.018,.30,INDIGO,false)
		for _,i in {-1,1} do
			local u=x+i*.77
			chair(put,u,z+side*1.05,side,fabric)
			if i==flip*side then
				activity("colleague","sit",u,z+side*1.01,if side>0 then math.pi else 0,2)
			end
		end
	end
end

local function donutShop(b,put,activity,fabric)
	local x,z=shopSeat(b)
	-- Leave the front of the shop open to pedestrians entering the atrium.
	-- The pastry case and sign share a single batch with the table settings.
	local wall=b.w/2-.30
	put((wall+3.45)/2,1.85,z-4.05,wall-3.45,3.7,.12,CREAM)
	put(3.45,1.85,z+.15,.14,3.7,8.48,CREAM)
	put(3.53,1.19,z+.15,.08,.14,8.48,TEAL,false)
	put(x,.52,z-2.35,5.75,1,.92,TEAL)
	put(x,1.053,z-2.35,5.93,.085,1.05,LINEN)
	activity("barista","reach",x+1.50,z-3.35,0)
	-- A pedestal leaves room for both shins under the laminate top.
	put(x,.38,z+.89,.17,.72,.17,STEEL)
	put(x,.732,z+.89,1.42,.053,.93,BRASS)
	put(x,.768,z+.89,1.44,.038,.95,LINEN)
	chair(put,x,z-.04,-1,TEAL)
	sofa(put,wall-1.02,z+.23,3.4,fabric)
	activity("guest","sit",wall-1.14,z+.54,-math.pi/2)
end

local function office(b,put,pane,activity,draw,fabric,wood)
	local w,d = b.w,b.d
	envelope(b,put,pane,PLASTER,SLATE,OFFICE_LIGHT)
	local receptionZ = reception(d,draw)
	desk(put,-w*.26,receptionZ,4.8,wood)
	activity("receptionist","reach",-w*.26,receptionZ-.93,0,1)
	activity("visitor","idle",-w*.26,receptionZ+1.0,math.pi,1)
	if b.stationBoard then donutShop(b,put,activity,fabric)
	else
		sofa(put,w*.29,d*.23,4.4,fabric)
		activity("guest","sit",w*.29-.12,d*.23,-math.pi/2)
	end
	local bayX,bayZ = -w*.26,-d*(.23+.04*draw())
	if b.use=="openOffice" and not b.lift and not b.stationBoard then
		-- Six desks share a low fabric screen. Keep the centre aisle clear.
		for _,side in {-1,1} do
			terminals(put,activity,draw,bayX,bayZ+side*.44,side,3,true)
		end
		put(bayX,1.01,bayZ,5.15,.54,.07,fabric,false)
		put(bayX-3.18,FLOOR,bayZ,1,1,1,PLANT)
		activity("colleague","idle",bayX+3.05,bayZ+1.20,-math.pi/2)
	else
		-- A low return and a taller side partition enclose the conference area.
		put(-w*.115,1.28,-d*.31,.18,2.56,d*.33,PLASTER)
		local height=if b.stationBoard then 3.48 else 1.52
		put(-w*.36,height/2,-d*.10,w*.24,height,.18,PLASTER)
		put(bayX,.45,bayZ,2.9,.84,.83,STEEL)
		put(bayX,.93,bayZ,4.4,.15,1.65,wood)
		for _, side in {-1,1} do
			for _, endOfTable in {-1,1} do
				local seatX,seatZ = bayX+endOfTable*1.25,bayZ+side*1.23
				chair(put,seatX,seatZ,side,fabric)
				if side<0 or endOfTable<0 then
					activity("colleague","sit",seatX,seatZ-side*.04,if side>0 then math.pi else 0,2)
				end
			end
		end
	end
	local workX,workZ = w*(.254+.036*draw()),-d*.20
	terminals(put,activity,draw,workX,workZ,-1,if draw()<.5 then 2 else 3,false)
	activity("visitor","wave",workX,workZ+.99,math.pi,3)
	terminals(put,activity,draw,workX,-d*.37,-1,2,true)
	for _,side in {-1,1} do
		put(side*(w*.5-1.6),FLOOR,d*.36,1,1,1,PLANT)
		put(workX+side*.88,FLOOR,.08,1,1,1,BOOKS)
	end
	activity("courier","walk",2.2,d*.31,math.pi,nil,2.2,if b.lift then -.6 else -d*.16)
	activity("colleague","walk",-2.2,if b.lift then -1 else -d*.32,0,nil,-2.2,if b.lift then d*.24 else .8)
	if b.lift then lift(b,put)
	else put(0,2.08,-d/2+.32,4.8,1.95,.065,PRINTS[1],false) end
end

-- The tower narrows at its crown. Fit both wings to the current footprint
-- and leave the centre aisle clear all the way from the lift to the glass.
local function studio(put,activity,draw,x,z,fabric,wood,b)
	local conferenceSide=if draw()<.5 then -1 else 1
	local conferenceRow=if draw()<.5 then -1 else 1
	for _,side in {-1,1} do
		for _,row in {-1,1} do
			local u,t=side*x,row*z
			if side==conferenceSide and row==conferenceRow then
				meeting(put,activity,draw,u,t,fabric,wood)
			else
				local pair=draw()<.67
				local count=if b.w>=22 and draw()<.45 and not pair then 3 else 2
				terminals(put,activity,draw,u,t+row*(if pair then .44 else 0),row,count,pair)
				if pair then terminals(put,activity,draw,u,t-row*.44,-row,count,true) end
			end
		end
		put(side*x,.695,0,2.65,1.35,.17,fabric)
		put(side*(x+1.89),FLOOR,0,1,1,1,PLANT)
	end
end

local function lounge(put,activity,draw,x,z,fabric,wood,b)
	-- Two conversation nooks and a long coffee bar with a brass foot rail.
	for _,side in {-1,1} do
		sofa(put,x,side*z,3.8,fabric)
		put(x-1.75,.24,side*z,.65,.43,1.6,wood)
		put(x-1.75,.51,side*z,.95,.11,1.94,LINEN)
		for _,seat in {-1,1} do
			if seat==side or draw()<.64 then activity("guest","sit",x-.12,side*z+seat*.62,-math.pi/2) end
			put(x-1.75,.652,side*z+seat*.51,.135,.17,.135,if draw()<.5 then INDIGO else TEAL,false)
		end
	end
	put(-b.w/2+.74,FLOOR,0,1,1,1,PANTRY,true,math.pi/2)
	put(-x,.55,0,1.18,1.08,z*2,wood)
	put(-x,1.14,0,1.54,.12,z*2+.24,STONE)
	put(-x+.65,.21,0,.12,.08,z*2,BRASS)
	for i=-1,1 do
		put(-x,1.34,z*i*.62,.28,.28,.41,FABRICS[1+math.floor(draw()*#FABRICS)],false)
	end
	activity("barista","reach",-x-1.06,0,math.pi/2)
	activity("guest","idle",-x+1.14,0,-math.pi/2)
	local side=if draw()<.5 then -1 else 1
	terminals(put,activity,draw,-x,side*(z+1.59),side,2,true)
	put(x,FLOOR,0,1,1,1,PLANT)
	put(-x,FLOOR,-side*(z+1.66),1,1,1,PLANT)
end

local function boardroom(put,activity,draw,x,z,fabric,wood)
	-- Leave the head of the table free for a standing speaker.
	put(-x,.035,0,3.98,.017,z*2+.73,fabric,false)
	put(-x,.45,0,.85,.85,z*1.72,STEEL)
	put(-x,.93,0,1.75,.15,z*2,wood)
	activity("speaker","wave",-x,-z-.96,0)
	local screenZ=z+1.49
	put(-x,.235,screenZ,2.84,.436,.49,wood)
	put(-x,1.32,screenZ,3.5,1.77,.16,SCREEN)
	for bar=-3,3 do
		local h=.32+draw()*.92
		put(-x+bar*.428,.66+h*.5,screenZ-.09,.32,h,.023,if bar<1 then TEAL else BRASS,false)
	end
	for _,side in {-1,1} do
		for i=-1,1 do
			local u, t = -x+side*1.3, i*z*.65
			put(u,.28,t,.58,.51,.58,fabric,"collider")
			put(u,FLOOR,t,1,1,1,CHAIR,false,-side*math.pi/2)
			put(-x+side*.55,1.02,t,.31,.024,.27,if i==0 then TEAL else INDIGO,false)
			if i==-1 or draw()<.68 then activity("director","sit",u-side*.04,t,-side*math.pi/2) end
		end
	end
	local wing=if draw()<.5 then 1 else -1
	terminals(put,activity,draw,x,-z*wing,-wing,2,true)
	z*=wing
	sofa(put,x,z,3.4,fabric)
	put(x-1.75,.285,z,.72,.52,1.78,wood)
	put(x-1.75,.584,z,.86,.075,1.89,STONE)
	activity("guest","sit",x-.12,z,-math.pi/2)
end

local function archives(put,activity,draw,x,z,fabric,wood,b)
	for _,row in {-1,1} do
		local count=if b.w>=22 and draw()<.7 then 3 else 2
		for i=1,count do
			put(-x+(i-(count+1)/2)*1.70,FLOOR,row*z,1,1,1,BOOKS,true,if row>0 then math.pi else 0)
		end
		activity("archivist","reach",-x,row*(z-.83),if row>0 then 0 else math.pi)
	end
	terminals(put,activity,draw,x,-z,-1,2,false)
	meeting(put,activity,draw,x,0,fabric,wood)
	for _,side in {-1,1} do
		local u = x+side*.85
		put(u,.52,z,1.44,.99,1.30,CRATES[1+math.floor(draw()*#CRATES)])
		put(u,1.305,z,.85,.58,.65,CRATES[1+math.floor(draw()*#CRATES)])
		put(-x+side*.85,FLOOR,0,1,1,1,BOOKS)
	end
	activity("courier","idle",x,z-1.06,0)
end

local BOSS_X, BOSS_Z = 5.25, 2.25
function room.bossVisit(b)
	return v(b.x+BOSS_X-1.70,b.y,b.z+BOSS_Z)
end

local function privateLounge(put,activity,draw,x,z,fabric,wood)
	-- Don Biscotti and Gnocchi share one seat and stream with the office.
	-- The first activity owns the cat's joints until the last visitor leaves.
	local boss = activity("boss","sit",BOSS_X,BOSS_Z,-math.pi/2)
	boss.profile="host"
	for _,side in {-1,1} do
		local escort=activity("escort","idle",BOSS_X-.85,BOSS_Z+side*2.15,boss.yaw-side*.12)
		escort.profile=if side<0 then "valet" else "steward"
	end
	sofa(put,BOSS_X+.12,BOSS_Z,3.8,VELVET)
	put(6.31,FLOOR,BOSS_Z,1,1,1,PANEL)
	local cx,cy = BOSS_X-.416,FLOOR+.737
	boss.cat={
		body=put(cx,cy,BOSS_Z,.79,.79,.79,CAT,false,boss.yaw),
		head=put(cx-.028,cy+.049,BOSS_Z+.158,.79,.79,.79,HEAD,false,boss.yaw),
		tail=put(cx,cy,BOSS_Z-.15,.79,.79,.79,TAIL,false,boss.yaw),
		rest=0,
	}
	-- Parent to the muzzle, so turning the head and unloading this floor
	-- also move and remove the mouth.
	boss.cat.mouth=world.spawn("sphere",{pos=v(0,-.036,.084),size=v(.03,.005,.014),
		color=MOUTH.color,solid=false,tag="interior_detail"},boss.cat.head)
	put(4.65,.032,BOSS_Z,4.2,.013,6.1,BRASS,false)
	put(4.65,.041,BOSS_Z,4.04,.012,5.94,INDIGO,false)
	for _,side in {-1,1} do
		local t=BOSS_Z+side*2.35
		put(6.31,1.33,BOSS_Z+side*3.47,.14,2.61,1.43,WALNUT,false)
		for i=0,3 do
			put(6.22,1.33,BOSS_Z+side*(2.84+i*.43),.06,2.61,.043,BRASS,false)
		end
		put(5.36,.346,t,.72,.64,.72,WALNUT)
		put(5.36,.685,t,.80,.06,.80,BRASS)
		put(5.36,.92,t,.13,.43,.13,STEEL,false)
		put(5.36,1.24,t,.56,.34,.56,LIGHT,false)
	end
	terminals(put,activity,draw,x,-z,-1,2,true)
	desk(put,-x,-z,3.4,WALNUT)
	activity("concierge","reach",-x,-z-1,0)
	meeting(put,activity,draw,-x,0,VELVET,WALNUT)
	sofa(put,-x,z,3.4,fabric)
	activity("guest","sit",-x-.12,z,-math.pi/2)
end

function room.animatePets(stream,pop,dt)
	for id,anchors in stream.activities do
		local boss=anchors[1]
		if not boss or not boss.cat then continue end
		local cat=boss.cat
		local seated=don.tick(boss,pop,id)
		-- Hop down onto the cushion if the owner gets up.
		local r=math.clamp(cat.rest+(if seated then -1 else 1)*dt*2.4,0,1)
		cat.rest=r
		local t=pop.elapsed
		local p=boss.pos+v(-.416+r*.371,.737-r*.131+.52*r*(1-r)+.004*math.sin(3*t),-.7*r)
		local scene=pop.scene
		local look,mew=0,0
		if scene and scene.room==id and seated then
			if scene.line==3 then look=math.clamp((scene.at-scene.duration+.6)/.6,0,1)
			elseif scene.line==4 then look,mew=1,voice.level(scene)
			elseif scene.line==5 then look=math.clamp(1-scene.at/.75,0,1) end
			look=look*look*(3-2*look)
		end
		local yaw=-.22+.27*math.sin(1.3*t)
		world.place(cat.body,p,boss.yaw)
		world.set(cat.head,{pos=p+v(-.028,.049+.01*math.sin(3*t)+.011*mew,.158),
			rot=v(.09*math.sin(3*t)-.19*look-.16*mew,boss.yaw+yaw+(.26-yaw)*look,
				.09*math.cos(1.7*t)-.18*look)})
		if mew>0 or cat.open then
			world.set(cat.mouth,{size=v(.03,.005+.022*mew,.014),pos=v(0,-.036-.007*mew,.084)})
			cat.open=mew>0
		end
		world.set(cat.tail,{pos=p+v(0,0,-.15),rot=v(0,boss.yaw+.4*math.sin(2*t),.23*math.sin(2.6*t)-.56*mew)})
	end
end

local private = {name="Private lounge", furnish=privateLounge, floor=WALNUT}
local floors = {
	{name="Design studio", furnish=studio, floor=SLATE},
	{name="Boardroom", furnish=boardroom, floor=STONE},
	{name="Archives", furnish=archives, floor=CONCRETE},
	{name="Sky lounge", furnish=lounge, floor=OAK},
}

local function floorPlan(b)
	if b.suite then return private end
	return floors[1+(b.level-1)%#floors]
end

function room.floorName(b)
	return floorPlan(b).name
end

local function upper(b,put,pane,activity,draw,fabric,wood)
	local w,d,h = b.w,b.d,b.h
	local plan = floorPlan(b)
	local sill,head = .66,h-.49
	local mid,height = (sill+head)/2,head-sill
	-- Ribbon windows on three sides. A continuous sill and solid panes
	-- keep the walker and camera inside, including at the corner posts.
	for _,side in {-1,1} do
		local x = side*(w-WALL)/2
		put(x,sill/2,0,WALL,sill,d-2*WALL,PLASTER)
		put(x,(h+head)/2,0,WALL,h-head,d-2*WALL,PLASTER)
		pane(x,mid,0,d-2*WALL,height,side*math.pi/2)
		put(side*(w-.5)/2,mid,(d-WALL)/2,.5,height,WALL,STEEL)
		for i=-1,1 do
			put(x,mid,i*d*.25,.15,height,.10,STEEL)
			if side>0 then put(i*w*.25,mid,(d-WALL)/2,.10,height,.15,STEEL) end
		end
	end
	put(0,sill/2,(d-WALL)/2,w,sill,WALL,PLASTER)
	put(0,(h+head)/2,(d-WALL)/2,w,h-head,WALL,PLASTER)
	pane(0,mid,(d-WALL)/2,w-1,height,0)
	put(0,h/2,(-d+WALL)/2,w,h,WALL,wood)
	slabs(b,put,plan.floor,OFFICE_LIGHT)
	lift(b,put)
	local x,z = w*(.317+.011*draw()),d*(.224+.029*draw())
	put(x,1.85,-d/2+.28,3.4,1.60,.07,PRINTS[1+math.floor(draw()*#PRINTS)],false)
	plan.furnish(put,activity,draw,x,z,fabric,wood,b)
	-- A reading wall and window planters give all departments a shared
	-- architectural rhythm without occupying the lift or escape routes.
	for _,side in {-1,1} do
		put(-x+side*.86,FLOOR,-d/2+.61,1,1,1,BOOKS)
		put(side*(w/2-1.08),FLOOR,d/2-1.10,1,1,1,PLANT)
		if w>=22 then put(side*(w/2-1.08),FLOOR,-d/2+1.10,1,1,1,PLANT) end
	end
	-- On the wider floors, screen off the front or rear bay of each
	-- wing. Keep both ends open and the narrower crown levels panoramic.
	if w>=22 and plan~=private then
		for _,side in {-1,1} do
			local u = side*w*.14
			local t = if draw()<.5 then -z else z
			local length = d*(.27+.09*draw())
			put(u,.48,t,.15,.96,length,wood)
			pane(u,1.52,t,length,1.12,side*math.pi/2)
			put(u,2.12,t,.16,.08,length,STEEL)
		end
	end
	if plan==private then return end
	activity("courier","walk",1.14,d*.31,math.pi,nil,1.14,-1.45)
	activity("colleague","walk",-1.14,-1.45,0,nil,-1.14,d*.31)
end

-- The two wings open directly onto the living room. The bathroom backs
-- onto the court between them. The mirrored plan swaps the entire route,
-- including each staircase, the furniture and the residents' anchors.
local function apartment(b,put,pane,activity,draw,fabric,wood,stairs)
	local c, w, d, h = b.court, b.w, b.d, b.h
	local x, rear, run = c.offset, -d/2, c.depth
	local far, width = rear-run, c.width-2*WALL
	local exterior={color=b.color,surface=b.surface}
	envelope(b,put,pane,CREAM,OAK,LIGHT)
	for _,side in {-1,1} do
		local cx=side*x
		for _,edge in {-1,1} do
			local wx=cx+edge*(c.width-WALL)/2
			put(wx,h/2,rear-(run-WALL)/2,WALL,h,run+WALL,exterior)
			put(wx-edge*(WALL+.04)/2,h/2,rear-(run-WALL)/2,.04,h,run+WALL,CREAM,false)
		end
		put(cx,h/2,far+WALL/2,width,h,WALL,exterior)
		put(cx,h/2,far+WALL+.02,width,h,.04,PLASTER,false)
		put(cx,FLOOR/2,rear-(run-2*WALL)/2,width,FLOOR,run,OAK,false)
		put(cx,h-CEILING_SLAB/2,rear-run/2,c.width,CEILING_SLAB,run,CEILING)
		put(cx,h-CEILING_SLAB-.018,rear-run*.45,1.1,.036,.48,LIGHT,false,nil,850)
	end

	-- A recessed shower, basin and mirror, with an offset doorway so the
	-- fittings are screened from passers-by looking in through the front.
	local bath=w-2*c.width
	for _,side in {-1,1} do put(side*bath/2,1.65,rear+1.63,.14,3.3,3.26,CREAM) end
	put(-.64,1.65,rear+3.22,bath-1.28,3.3,.14,CREAM)
	put(0,.034,rear+1.7,bath-.15,.012,2.88,SLATE,false)
	put(-bath/2+.78,.095,rear+1,1.34,.14,1.39,LINEN)
	put(-bath/2+1.46,1.12,rear+.96,.08,2.24,1.35,TEAL)
	put(-bath/2+.71,2.16,rear+.47,.32,.08,.42,STEEL,false)
	put(bath/2-.75,.45,rear+.64,1.15,.85,.67,wood)
	put(bath/2-.75,.91,rear+.64,1.23,.12,.75,LINEN)
	put(bath/2-.75,1.68,rear+.30,.96,1.01,.07,SCREEN,false)

	-- Leave the central approach and both side aisles open.
	local lounge=d*(.19+.04*draw())
	put(w*.25,.032,lounge,w*.34,.014,3.8,fabric,false)
	sofa(put,w*.35,lounge,2.96,fabric)
	activity("guest","sit",w*.35-.12,lounge,-math.pi/2)
	put(w*.20,.28,lounge,.64,.41,1.33,wood)
	put(w*.20,.51,lounge,.79,.07,1.49,LINEN)
	put(w*.20,.57,lounge+.36,.34,.05,.22,TEAL,false)
	put(-w*.29,.40,lounge,.54,.79,.62,STEEL)
	put(-w*.29,.84,lounge,1.85,.09,1.08,wood)
	for _,side in {-1,1} do
		chair(put,-w*.29,lounge+side*.98,side,fabric)
	end
	activity("guest","sit",-w*.29,lounge-.98,0)
	put(-w*.37,FLOOR,-.55,1,1,1,PLANT)
	put(-.64,1.96,rear+3.31,1.16,1.38,.035,PRINTS[1],false)

	-- Three shallow risers to the kitchen. A full-width landing continues
	-- under the fitted cabinets so the last tread has no hidden lip.
	local high, endZ=.45,rear-1.36
	stairs(-x,rear-.16,endZ,high,width,OAK)
	put(-x,high/2,(endZ+far)/2,width,high,endZ-far,OAK)
	put(-x,high+.43,far+.69,width,.86,.89,wood)
	-- Cabinet faces, enamel handles, and a tiled splashback sit clear of
	-- the worktop. Freestanding appliances stay out of the landing.
	put(-x,high+1.32,far+.30,width,.79,.04,SLATE,false)
	for i=-1,1 do
		local cx=-x+i*.69
		put(cx,high+.47,far+1.16,.65,.76,.05,TEAL,false)
		put(cx,high+.74,far+1.20,.26,.055,.05,BRASS,false)
	end
	put(-x,high+.90,far+.69,width,.09,.94,LINEN)
	put(-x,high+.96,far+.71,.80,.04,.48,STEEL,false)
	put(-x,high+1.13,far+.43,.06,.36,.10,BRASS,false)
	put(-x,high+1.29,far+.55,.06,.06,.28,BRASS,false)
	for _,s in {-1,1} do
		local cx=-x-.53+s*.42
		put(cx,high+2.03,far+.56,.81,.76,.53,TEAL)
		put(cx-s*.28,high+1.89,far+.85,.05,.23,.06,BRASS,false)
	end
	put(-x+width/2-.45,high+1.03,far+1.62,.89,2.06,1.02,LINEN)
	put(-x+width/2-.45,high+1.48,far+2.14,.89,.035,.04,STEEL,false)
	put(-x+width/2-.76,high+1.12,far+2.18,.06,.49,.08,STEEL,false)
	put(-x-width/2+.37,high+.46,far+2.35,.74,.92,2.42,wood)
	put(-x-width/2+.37,high+.94,far+2.34,.77,.07,1.04,STEEL)
	put(-x-width/2+.38,high+1.02,far+3.19,.28,.2,.29,RUSSET,false)
	put(-x-width/2+.33,high+1.66,far+2.54,.56,.07,1.85,wood,false)
	for i=-1,1 do
		put(-x-width/2+.38,high+1.84,far+2.54+i*.36,.21,.31,.22,if i==0 then TEAL else LINEN,false)
	end
	put(-x,h-CEILING_SLAB-.018,far+1.43,1.1,.036,.48,LIGHT,false,nil,580)

	-- A partial sleeping loft leaves a double-height opening over the
	-- lower study. Charge the staircase and railing only to this visit.
	local loft, edge = 2.04,rear-4.42
	local stairX=x-width/2+.7
	stairs(stairX,rear-.22,edge,loft,1.36,wood)
	put(x,loft-.08,(edge+far)/2,width,.16,edge-far,wood)
	local rail=width-1.52
	put(x+.76,loft+.41,edge-.05,rail,.82,.10,TEAL)
	put(x+.76,loft+.85,edge-.05,rail+.04,.07,.15,BRASS)
	put(x+.61,loft+.19,far+1.12,1.65,.38,1.71,LINEN)
	put(x+.61,loft+.40,far+1.40,1.68,.04,1.18,fabric,false)
	put(x+.61,loft+.44,far+.57,1.10,.15,.41,LINEN,false)
	put(x+.77,FLOOR,far+1.04,1,1,1,SINGLE,true,math.pi)
	chair(put,x+.77,far+1.94,1,fabric)
	put(x,loft-.18,far+1.48,.85,.036,.34,LIGHT,false,nil,240)
	put(x+width/2-.34,FLOOR,rear-1.63,1,1,1,BOOKS,true,math.pi/2)
end

local function hotel(b,put,pane,activity,draw,fabric,wood)
	local w,d = b.w,b.d
	envelope(b,put,pane,CREAM,STONE,LIGHT)
	put(0,.032,0,2.15,.014,d*.89,fabric,false)
	local receptionZ = d*(.20+.06*draw())
	desk(put,-w*.285,receptionZ,w*.26,wood)
	activity("concierge","reach",-w*.285,receptionZ-.94,0,1)
	activity("traveler","idle",-w*.285,receptionZ+1.02,math.pi,1)
	sofa(put,w*.34,d*.21,2.80,fabric)
	activity("guest","sit",w*.34-.12,d*.21+.55,-math.pi/2,2)
	activity("guest","sit",w*.34-.12,d*.21-.56,-math.pi/2,2)
	put(w*.215,.22,d*.21,.41,.40,.68,BRASS)
	put(w*.215,.46,d*.21,.70,.09,.96,wood)
	-- A lounge and a writing desk share the lobby. The bedroom at the back
	-- opens onto the central passage on its inner side.
	local suiteX,bedZ = w*.265,-d*.32
	put(w*.365,1.58,-d*.105,w*.25,3.16,.16,CREAM)
	put(w*.155,1.58,-d*.375,.15,3.16,d*.21,CREAM)
	put(suiteX,.30,bedZ,2.22,.55,3.15,wood)
	put(suiteX,.64,bedZ,2.17,.24,3.08,LINEN)
	put(suiteX,.83,bedZ-1.55,2.31,1.56,.13,wood)
	put(suiteX,.77,bedZ+.65,2.18,.08,.86,fabric)
	for _,side in {-1,1} do
		put(suiteX+side*.49,.82,bedZ-1.03,.81,.18,.48,LINEN,false)
	end
	local workX,workZ = -w*.285,-d*(.24+.06*draw())
	put(workX,FLOOR,workZ,1,1,1,SINGLE,true,math.pi)
	chair(put,workX,workZ+.84,1,fabric)
	activity("clerk","sit",workX,workZ+.80,math.pi)
	activity("porter","idle",suiteX,-d*.04,math.pi)
	activity("porter","walk",1.02,d*.36,math.pi,nil,1.02,.40)
	activity("traveler","walk",-1.02,-d*.35,0,nil,-1.02,.20)
	put(0,2.17,-d/2+.32,2.60,1.75,.065,PRINTS[2],false)
end

-- A press straddles the conveyor, with its controls facing the operator
-- and the finished cartons passing the inspector near the loading bay.
local function assemblyLine(put,draw,x,z,depth,side)
	local paint=if side<0 then TEAL else RUSSET
	put(x,.40,z,2.25,.76,depth,STEEL)
	put(x,.83,z,1.52,.10,depth+.02,SLATE)
	local press=z-depth*.17
	for _,leg in {-1,1} do
		put(x+leg*.95,1.72,press,.34,1.88,1.65,paint)
	end
	put(x,2.96,press,2.38,.60,1.95,paint)
	put(x,2.18,press,.54,.96,.54,BRASS)
	put(x,1.61,press,1.48,.18,1.38,STEEL)
	put(x-side*1.20,1.31,press,.16,.56,.88,SCREEN)
	put(x-side*1.29,1.39,press,.02,.14,.58,COOL_LIGHT,false)
	local carton=CRATES[1+math.floor(draw()*#CRATES)]
	for _,offset in {0,2.1} do
		put(x,1.24,z+depth*.20+offset,1.20,.72,1.31,carton)
	end
end

local function warehouse(b,put,pane,activity,draw)
	local w,d = b.w,b.d
	envelope(b,put,pane,PALE_GREY,CONCRETE,COOL_LIGHT)
	local rackD, rackZ = d*.60,-d*.05
	for _, side in {-1,1} do
		local rackX = side*w*(.265+.05*draw())
		local inside = rackX-side*1.73
		activity("picker","reach",inside,rackZ-rackD*.17,side*math.pi/2)
		activity("stocktaker","idle",inside,rackZ+rackD*.20,side*math.pi/2)
		if b.use=="factory" then
			assemblyLine(put,draw,rackX,rackZ,rackD,side)
		else
			for _, xEnd in {-1,1} do
				for _, zEnd in {-1,1} do
					put(rackX+xEnd*1.07,1.62,rackZ+zEnd*(rackD/2-.09),.15,3.24,.15,STEEL)
				end
			end
			for level = 0,1 do
				local shelfY = .29+1.58*level
				put(rackX,shelfY,rackZ,2.30,.17,rackD,RUSSET)
				for _,bay in {-1,1} do
					local height = .74+.57*draw()
					local z = rackZ+bay*rackD*(.19+.11*draw())
					local color = CRATES[1+math.floor(draw()*#CRATES)]
					put(rackX,shelfY+.085+height/2,z,1.46+.40*draw(),height,rackD*(.19+.10*draw()),color)
				end
			end
		end
		put(side*2.28,.033,0,.12,.016,d*.86,BRASS,false)
	end
	put(-w*.29,.14,d*.37,2.7,.25,1.8,WALNUT)
	put(-w*.29,.88,d*.37,2.35,1.23,1.51,CRATES[1+math.floor(draw()*#CRATES)])
	put(0,2.46,-d/2+.32,3.60,.99,.065,QUAY_SIGN,false)
	activity("loader","reach",-w*.29+1.84,d*.37,-math.pi/2,1)
	activity("driver","wave",-w*.29+3.0,d*.41,-math.pi/2,1)
	activity("supervisor","idle",2.3,-d*.41,0)
	activity("runner","walk",2.15,d*.29,math.pi,nil,2.15,-d*.19)
	activity("checker","walk",-2.15,-d*.36,0,nil,-2.15,.80)
end

function room.build(b)
	local ids, activities, panels = {}, {}, {}
	b.mats={}
	local area = refuge.area(b.x,b.z,b.w-2*WALL,b.d-2*WALL)
	if b.lift then refuge.block(area,b.x,b.z+room.shaftZ,4,3.6) end
	local draw = sampler(b.seed)
	local mirror, fabric, wood = style(b.kind, draw)
	if b.suite then mirror=1 end
	local base = b.y
	local feet = if (b.level or 0)>0 then FLOOR else 0
	local function point(x,y,z) return v(b.x+mirror*x,base+y,b.z+z) end
	local function put(x,y,z,w,h,d,look,solid,yaw,cd)
		if not solid and y>.025 and y<.05 and w>=1 and d>=1 and look~=BRASS then
			table.insert(b.mats,{pos=point(x,y+h/2,z),w=w,d=d,finish=look})
		end
		if cd then
			table.insert(panels,{pos=point(x,y-h/2-.025,z),width=w,depth=d,
				color=look.color,intensity=cd,range=18})
		end
		local blocking = solid ~= false
		-- The area boundary already covers the envelope. Keep only fixtures
		-- at body height, using the same mirrored footprint as their colliders.
		if blocking and y-h/2<1.85 and y+h/2>.10 then
			local width,depth=look.width or w,look.depth or d
			if yaw and math.abs(yaw)==math.pi/2 then width,depth=depth,width end
			refuge.block(area,b.x+mirror*x,b.z+z,width,depth)
		end
		local angle = if mirror<0 and look.mirrorX then math.pi else mirror*(yaw or 0)
		local id = world.spawn(look.mesh or "cube", {
			pos=point(x,y,z), size=v(w,h,d), rot=if angle~=0 then v(0,angle,0) else nil,
			color=look.color, surface=look.surface, emissive=look.emissive,
			solid=blocking, visible=solid~="collider", tag=if blocking then "city" else "interior_detail",
		})
		table.insert(ids,id)
		return id
	end
	local function pane(x,y,z,width,height,yaw)
		local id = world.spawn("pane", {
			pos=point(x,y,z), size=v(width,height,1), rot=v(0,mirror*yaw,0),
			color=GLASS.color, roughness=GLASS.roughness, glass=GLASS.glass,
			solid=true, tag="city",
		})
		table.insert(ids,id)
	end
	-- Activity positions share the furniture's seeded rotation and layout. A
	-- seated root is on the floor under the hips; +Z is forward for Warp Humans.
	local function activity(role,pose,x,z,yaw,group,endX,endZ)
		table.insert(activities,{
			role=role, pose=pose, pos=point(x,feet,z), yaw=mirror*yaw, group=group, refuge=area,
			to=if endX then point(endX,feet,endZ) else nil,
		})
		return activities[#activities]
	end
	if (b.level or 0)>0 then upper(b,put,pane,activity,draw,fabric,wood)
	elseif b.kind=="office" then office(b,put,pane,activity,draw,fabric,wood)
	elseif b.use=="apartment" then
		local function stairs(x,startZ,endZ,top,width,finish)
			local steps=building.steps(point(x,0,startZ),point(x,0,endZ),base,base+top,width,finish)
			for _,id in steps do table.insert(ids,id) end
		end
		apartment(b,put,pane,activity,draw,fabric,wood,stairs)
	elseif b.kind=="hotel" then hotel(b,put,pane,activity,draw,fabric,wood)
	else warehouse(b,put,pane,activity,draw) end
	return ids, activities, panels
end

return room
