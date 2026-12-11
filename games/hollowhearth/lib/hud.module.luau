-- What each person sees over their view: health, the hotbar, build mode,
-- the make menu, the time of day and the Rootmother's health.

local T = require("content/tiles")
local R = require("content/recipes")
local Keepers = require("lib/keepers")
local World = require("lib/world")

local M = {}

local Art = require("lib/paper-hud")
local Stores = require("lib/stores")
local INK = "#402c2b"
local SOFT_INK = "#77523d"
local STOCK = "#f0d7a4"
local UMBER = "#513531"
local OCHRE = "#ecb969"
local MOSS = "#507047"
local CLAY = "#9e382b"
local WATER = "#397786"
local paper = Art.sheet

-- hud.text aligns inside a box from x to x + width: centre and right
-- align on x itself here.
local function txt(s: string, x: number, y: number, o: any?)
	local opts = o or {}
	if opts.align == "center" then
		local w = opts.width or 1600
		opts.width = w
		x -= w / 2
	elseif opts.align == "right" then
		local w = opts.width or 1600
		opts.width = w
		x -= w
	end
	hud.text(s, x, y, opts)
end

local function short(id: number): string
	return Keepers.item_name(id)
end

local function cost_line(k: any, cost: { [number]: number }): { any }
	local parts = {}
	for id, n in cost do
		table.insert(parts, { text = `{n} {short(id)}`, ok = Stores.count(k,id) >= n })
	end
	table.sort(parts, function(a, b) return a.text < b.text end)
	return parts
end

local function draw_costs(parts: { any }, x: number, y: number, size: number)
	for _, p in parts do
		local w = hud.measure(p.text, size)
		txt(p.text, x, y, { size = size, color = if p.ok then INK else CLAY })
		x += w + size * 0.8
	end
end

-- A narrow strip of ink, rotated about its first end, makes a pencil line
-- without moving the open guide out of the player's viewport.
local function stroke(x: number, y: number, nx: number, ny: number, thickness: number, ink: string)
	local dx, dy = nx-x, ny-y
	hud.tilt(x, y, math.deg(math.atan2(dy, dx)))
	hud.box(x, y-thickness/2, math.sqrt(dx*dx+dy*dy), thickness, ink)
	hud.tilt()
end

local function fitted(s: string, x: number, y: number, w: number, size: number, ink: string)
	local px = size * math.min(1, w/math.max(1, hud.measure(s, size)))
	txt(s, x, y, {size=px, width=w, align="center", color=ink})
end

-- Small offset cuts give a two-colour print its imperfect registration.
local function atlas_cut(x: number,y: number,w: number,h: number,angle: number,ink: string,r: number?)
	hud.tilt(x,y,angle)
	hud.box(x-w/2,y-h/2,w,h,ink,r)
	hud.tilt()
end

local function stamp(id: number,x: number,y: number,u: number)
	local dark,bone,red="#593b2c","#f1dfb8","#a74834"
	local function cut(dx: number,dy: number,w: number,h: number,a: number,c: string,r: number?)
		atlas_cut(x+dx*u,y+dy*u,w*u,h*u,a,c,if r then r*u else nil)
	end
	local function dot(dx: number,dy: number,r: number,c: string)
		hud.circle(x+dx*u,y+dy*u,r*u,c)
	end
	if id==1 then -- twin lobes, one imperfect pipped highlight, a little leaf
		cut(-3,1,9,13,-17,red,4); cut(3,0,9,13,16,"#bc5238",4)
		cut(0,-6,2,6,19,dark); cut(3,-8,6,3,-23,"#67804b",1); dot(-4,-2,1.3,bone)
	elseif id==2 then -- coast beacon, a stripe printed over its tower
		cut(0,1,8,14,3,"#b04b38"); cut(-0.2,0,8,4,3,bone); cut(0,-6,9,4,3,dark)
		cut(0,-6,4,3,3,"#ebba60"); cut(0,-9,12,2,-3,dark); cut(0,8,13,2,-5,"#916e56")
	elseif id==3 then -- engine on a pair of solid iron wheels
		cut(-3,0,14,7,-4,"#9f5739",2); cut(5,-3,8,11,-4,"#49746c")
		cut(5,-5,4,4,-4,bone); cut(-7,-5,3,6,4,dark); dot(-5,5,3,dark); dot(5,5,3,dark)
	elseif id==4 then -- wide cap and a pale stem with a violet shadow
		cut(1,3,4,11,-8,"#9a695f"); cut(-1,4,3,10,-8,"#ddbe8a")
		cut(-3,-4,12,8,-20,"#936482",3); cut(4,-4,10,7,21,"#a76d88",3)
		cut(0,-1,18,2,-2,"#694954"); dot(-3,-5,1.3,bone); dot(4,-4,1,bone)
	elseif id==5 then -- roots printed in two narrowing strokes
		cut(-1,1,14,7,-43,"#c36f3c",2); cut(-5,5,9,3,-44,"#af5b3b",1)
		cut(4,-6,3,9,-14,"#78844d",1); cut(7,-6,6,3,-39,"#566e46",1); cut(0,-1,4,1,21,dark)
	elseif id==6 then -- belly, fluke and a puff of brine
		cut(-2,1,17,11,-7,"#507c81",5); cut(-3,4,10,3,-9,"#a5bfaa",1)
		cut(8,0,4,10,39,"#507c81",2); cut(9,-3,6,3,-22,"#507c81",1)
		dot(-6,0,1,bone); cut(-1,-8,2,5,-18,"#659693",1)
	elseif id==7 then -- fire in the brick mouth of a kiln
		cut(0,2,15,12,-2,"#98513b"); cut(-3,-6,5,6,2,dark); cut(0,-4,17,3,-3,dark)
		cut(0,5,8,7,-2,dark); cut(0,4,3,6,22,"#e39e4e",1); cut(2,5,2,4,33,"#d3703d")
	else -- clock face hanging from its winding key
		dot(0,0,8.5,dark); dot(-0.5,-0.5,6.6,"#dba857"); dot(0,0,1.4,dark)
		cut(-0.5,-2,1.5,5,-12,dark); cut(2,-1,4,1.5,-24,dark); cut(0,8,5,2,5,dark)
	end
end

local function atlas_tape(x: number,y: number,w: number,u: number,angle: number)
	hud.tilt(x,y,angle)
	hud.box(x-w/2,y-4*u,w,9*u,"#c4a873")
	hud.box(x-w/2+2*u,y-4*u,w-3*u,6*u,"#dac290")
	hud.box(x-w/2+4*u,y+1*u,w*0.37,0.8*u,"#ecdbb3")
	hud.tilt()
end

local function field_guide(k: any,ctx: any,vx: number,vy: number,vw: number,vh: number,u: number)
	local w,h=492*u,252*u
	local x,y=vx+(vw-w)/2,vy+(vh-h)/2
	local umber,sand,ochre,red="#6e5340","#c1a77d","#b5843f","#9a4735"
	local function line(ax: number,ay: number,bx: number,by: number,c: string,weight: number?)
		stroke(x+ax*u,y+ay*u,x+bx*u,y+by*u,(weight or 1.2)*u,c)
	end
	-- A second leaf below the open sheet, worn edges and two old folds.
	atlas_cut(x+w/2,y+h/2+2*u,w-3*u,h-2*u,-0.9,"#ae8b61")
	paper(x,y,w,h,STOCK,u)
	line(169,2,166,247,"#bca17c",1.3); line(171,2,168,248,"#f5e4bd",1.5)
	line(324,2,327,249,"#bc9e75",1.0); line(322,3,325,248,"#f2dfb6",1.4)
	atlas_tape(x+8*u,y+9*u,33*u,u,-35)
	atlas_tape(x+w-9*u,y+h-5*u,35*u,u,-31)
	hud.circle(x+w-13*u,y+12*u,4.0*u,"#805b43"); hud.circle(x+w-14*u,y+10*u,3.8*u,red)
	hud.circle(x+w-15*u,y+9*u,1.25*u,"#d48e65")

	hud.tilt(x+24*u,y+19*u,-2)
	txt("Field guide",x+22*u,y+8*u,{size=25*u,color=INK})
	hud.tilt()
	line(23,39,99,36,red,1.8); line(32,41,108,38,"#bd7f5a",0.9)
	local found=0
	for _,s in World.places do if s.found then found+=1 end end
	txt(`{found}/8 found`,x+w-30*u,y+16*u,{size=14*u,color=umber,align="right",width=113*u})

	-- A hand-drawn elevation. Its scale is deliberately loose. The order and
	-- direction of the four clearings follow this world's seed.
	local cx={52,146,246,346,440}
	local cy={88,97,82,92,86}
	local low={171,178,0,174,166}
	local cord="#8e7051"
	for i=1,4 do
		local a,b=cx[i],cx[i+1]; local ya,yb=cy[i],cy[i+1]
		local q=a+(b-a)*0.43
		line(a,ya,q,ya+4,cord,1.9); line(q,ya+4,b,yb,cord,1.3)
		line(q+8,ya+5,q+19,ya+4,"#ba966e",0.8)
	end
	txt("West",x+13*u,y+60*u,{size=11*u,color=umber})
	txt("East",x+w-13*u,y+56*u,{size=11*u,color=umber,align="right",width=37*u})
	-- The hearth is sketched directly onto the map, with a scarlet door.
	atlas_cut(x+246*u,y+81*u,17*u,14*u,2,"#b59669")
	line(233,79,244,68,umber,3.2); line(244,68,259,76,umber,3.4)
	line(251,72,251,67,umber,3.2); line(254,60,258,58,sand)
	atlas_cut(x+246*u,y+84*u,5*u,8*u,-4,red); fitted("Hearth",x+246*u,y+94*u,70*u,14*u,INK)

	local function mark(s: any,mx: number,my: number)
		local px,py=x+mx*u,y+my*u
		if ctx.stage and ctx.stage.id==s.id then
			-- A greasy pencil circle, deliberately left open at its starting point.
			line(mx-14,my-5,mx-6,my-13,ochre,2); line(mx-6,my-13,mx+8,my-13,ochre,1.6)
			line(mx+8,my-13,mx+15,my-4,ochre,1.8); line(mx+15,my-4,mx+12,my+9,ochre,1.5)
			line(mx+12,my+9,mx-3,my+13,ochre,1.7); line(mx-3,my+13,mx-14,my+6,ochre,2.1)
		end
		if not s.found then
			atlas_cut(px-u,py+u,14*u,12*u,-11,"#c4ad87",4*u)
			atlas_cut(px+3*u,py,8*u,10*u,14,"#c1a781",3*u)
			fitted("?",px,py-8*u,24*u,15*u,umber)
			return
		end
		stamp(s.id,px,py,1.10*u)
		local tw=math.min(87*u,hud.measure(s.name,14*u))
		atlas_cut(px,py+23*u,tw+6*u,13*u,if s.id%2==0 then -2 else 1,"#e6d1a5")
		fitted(s.name,px,py+15*u,88*u,14*u,INK)
		if s.cleared then
			atlas_cut(px+10*u,py+8*u,12*u,6*u,-19,red)
			stroke(px+6*u,py+8*u,px+9*u,py+10*u,1.2*u,"#f1deb2")
			stroke(px+9*u,py+10*u,px+13*u,py+4*u,1.4*u,"#f1deb2")
		end
	end
	for i=1,4 do
		local top,under=World.places[i],World.places[i+4]
		if not top or not under then continue end
		local rank=if top.x>World.W/2 then 2 else 1
		for j=1,4 do if World.places[j].x<top.x then rank+=1 end end
		local mx,my,cave=cx[rank],cy[rank],low[rank]
		local turn=if rank<3 then 1 else -1
		local a=mx+turn*20
		-- A short run of ladder rungs crosses the path below each clearing.
		line(mx+turn*9,my+4,a+turn*7,my+11,sand)
		line(a+turn*7,my+11,a+turn*10,my+30,sand)
		line(a+turn*10,my+34,a+turn*6,my+44,cord)
		line(a+turn*7,my+47,a+turn*2,cave-12,cord)
		line(a+turn*2,cave-12,mx+turn*8,cave-3,sand)
		line(a+turn*6,my+32,a+turn*12,my+34,cord,1.2)
		line(a+turn*4,my+40,a+turn*10,my+42,cord,1.2)
		mark(top,mx,my); mark(under,mx,cave)
	end
	line(18,218,162,216,sand,0.9); line(165,216,471,219,sand,1.1)
	hud.circle(x+22*u,y+234*u,4.2*u,ochre); hud.circle(x+22*u,y+234*u,2.7*u,STOCK)
	txt("Here",x+31*u,y+225*u,{size=13*u,color=umber})
	atlas_cut(x+84*u,y+233*u,12*u,6*u,-14,red)
	txt("Guardian cleared",x+95*u,y+225*u,{size=13*u,color=umber})
	txt("Release Right to fold",x+w-20*u,y+226*u,{size=13*u,color=umber,align="right",width=170*u})
end

-- Inventory illustrations are drawn only for the visible slots. Angled cuts
-- share the same shadow, binding and copper ferrule across the staff family.
local staffInk = {"#b54b3c","#edb839","#dc9757","#9164a8","#d67437","#45939c","#c85238","#c99340"}
local gemInk = {"#d79730","#8f5451","#c95535","#539478","#458da2"}
local mineralInk = {
	[1]="#996944",[3]="#77827e",[4]="#daa856",[5]="#b77855",[6]="#cbdedb",[7]="#7fb5c9",
	[8]="#75604b",[11]="#685769",[13]="#57a187",[14]="#9e7272",[15]="#daa53f",
	[16]="#9697bb",[17]="#d39a43",[26]="#7b9db9",
}

local function inventory_art(it: any, tier: number, x: number, y: number, u: number, stock: string)
	local function cut(ax: number,ay: number,bx: number,by: number,c: string,w: number)
		stroke(x+ax*u,y+ay*u,x+bx*u,y+by*u,w*u,c)
	end
	local function disc(dx: number,dy: number,r: number,c: string)
		hud.circle(x+dx*u,y+dy*u,r*u,c)
	end
	local function rect(dx: number,dy: number,w: number,h: number,c: string)
		hud.box(x+dx*u,y+dy*u,w*u,h*u,c)
	end
	local id=it.id
	local wood="#845235"
	local tool=if tier==3 then "#528778" elseif tier==4 then "#9e6674" else "#8a9894"
	if it.kind=="pick" then
		cut(-11,13,6,-6,wood,4); cut(-4,-12,8,-7,tool,5); cut(8,-7,13,2,tool,4)
		cut(-5,-13,3,-10,"#d4d8c6",2)
	elseif it.kind=="blade" then
		cut(-10,12,10,-10,tool,7); cut(2,0,13,-13,"#c7d6ca",3); cut(-12,10,-6,4,wood,5); cut(-12,2,-2,10,wood,2.7)
	elseif id==116 then -- bow with a nocked arrow
		cut(-11,-9,4,-9,wood,3); cut(4,-9,12,0,wood,3.8); cut(12,0,9,13,wood,3)
		cut(-11,-9,9,13,INK,1); cut(-6,7,9,-7,"#655441",2); cut(5,-6,10,-7,UMBER,3)
	elseif id==115 then
		cut(-11,10,-5,1,wood,6); cut(-5,1,14,-4,INK,5); cut(-2,-3,14,-7,tool,2.5); disc(-4,1,3,"#bd8647")
	elseif it.kind=="wand" then
		cut(-12,14,6,-6,"#644933",4.8); cut(-11,12,4,-5,"#a57542",2.4); cut(-6,10,-8,6,"#c8aa77",2)
		local ix,iy=x+6*u,y-7*u
		if id and id>=121 and id<=128 then
			local stage=id-120
			local c=staffInk[stage]
			if stage==1 or stage==5 then
				stamp(stage,ix,iy,u)
			elseif stage==2 then -- forked lightning
				cut(1,-1,7,-10,"#ac782b",5); cut(5,-8,11,-8,c,4); cut(9,-7,15,-14,c,3); cut(8,-7,12,-2,"#a087a3",2)
			elseif stage==3 then -- train ticket
				rect(-2,-13,16,11,c); rect(1,-10,5,5,wood); rect(9,-12,1,8,STOCK)
				disc(-2,-8,2,stock); disc(14,-8,2,stock)
			elseif stage==4 then
				disc(6,-8,7.5,c); rect(-1,-6,15,7,stock); rect(4,-6,4,6,"#8a6c76")
				cut(-2,-5,14,-5,"#e3cad7",2); disc(5,-11,1.8,"#f1e0cf")
			elseif stage==6 then
				disc(6,-7,8.5,"#397388"); disc(6,-7,5.7,stock); cut(1,-10,4,-13,"#afebe4",2.8)
			elseif stage==7 then
				cut(-1,-2,4,-11,c,5); cut(1,-3,11,-12,c,4); cut(5,-3,15,-9,c,3); cut(1,-3,8,-9,"#f0aa43",3)
			else -- clock star
				for n=0,4 do local a=n*math.pi*0.4; cut(6,-7,6+9*math.sin(a),-7-9*math.cos(a),c,3.8) end
				disc(6,-7,4.7,UMBER); cut(6,-7,6,-10,STOCK,1.5); cut(6,-7,9,-6,STOCK,1.5)
			end
		else
			local c=gemInk[(id or 110)-109] or WATER
			if id==111 then disc(5,-7,7,c); cut(7,-12,10,-15,wood,2)
			elseif id==112 then cut(2,-2,5,-12,c,6); cut(5,-5,12,-13,"#d98742",3.7)
			elseif id==113 then cut(0,-2,9,-12,c,6); cut(4,-9,9,-5,INK,2); cut(7,-12,12,-8,INK,2)
			elseif id==114 then disc(5,-7,7,c); disc(4,-9,2.5,"#a8d7d1")
			else disc(5,-7,6,c); cut(5,-17,5,-12,c,2); cut(12,-7,16,-7,c,2); disc(4,-8,2,STOCK) end
		end
	elseif id==25 then -- torch
		cut(-6,12,4,-6,wood,5); disc(4,-6,6,"#bf603e"); cut(3,-5,7,-13,"#e69942",5); cut(5,-7,6,-11,"#efcc70",2)
	elseif id==18 then
		cut(-9,6,9,-5,wood,12); disc(-9,6,6,"#bc8b5a"); disc(-9,6,3,"#895f43"); cut(-2,-1,8,-6,"#ab8058",1.5)
	elseif id==9 then stamp(4,x,y,u*1.35)
	elseif id==100 then
		disc(0,-6,6,MOSS); rect(-3,-1,6,12,wood); cut(-2,3,-9,-3,MOSS,3); cut(3,3,9,-2,MOSS,3); disc(1,-7,1.3,STOCK)
	elseif id==101 then
		disc(0,4,9,MOSS); rect(-4,-8,8,6,wood); cut(-5,-2,5,-2,"#d2c19a",2); cut(-3,4,3,4,STOCK,2); cut(0,1,0,7,STOCK,2)
	else -- torn and folded mineral or soil sample
		local ink=mineralInk[id] or wood
		cut(-8,6,6,-8,ink,13); cut(-9,2,3,-10,ink,5); cut(-5,7,9,-7,"#807b6c",2)
		if id and (id>=13 or id==7) then cut(-5,-1,2,-7,"#e8dbba",2) end
	end
end

local function prompt(text: string, cx: number, y: number, maxWidth: number, u: number)
	local size=math.min(16*u, 16*u*(maxWidth-14*u)/math.max(1,hud.measure(text,16*u)))
	txt(text,cx,y,{size=size,width=maxWidth,align="center",color="#fff0c8",outline=2.2*u,outline_color=INK})
end

-- Print shared information just once, including when a group occupies one
-- half of the screen and another player is somewhere else in the world.
local function home_strip(ctx, cx, y, width, u)
	local h=ctx.home
	if not h then return y end
	local active = h.near or ctx.night or h.dusk
	if not active then return y end
	local w=math.min(width,336*u)
	local x=cx-w*.5
	local raid=h.raid
	local title
	if ctx.night then
		local side=if raid.side==-1 then "West" elseif raid.side==1 then "East" else "Both sides"
		title=if raid.count>0 then `Wave {raid.wave}   /   {side}   x{raid.count}`
			else `Next wave in {math.ceil(raid.next)}s`
	elseif h.dusk then title="Night falls at 19:30"
	else title=`Day {h.day}     {h.wood} wood    {h.stone} stone` end
	paper(x,y,w,34*u,if h.flash then "#ffae85" else STOCK,u)
	local centre=x+73*u
	-- A little roof over the hearth's remaining embers.
	stroke(x+7*u,y+15*u,x+18*u,y+6*u,5*u,CLAY)
	stroke(x+18*u,y+6*u,x+30*u,y+14*u,5*u,CLAY)
	hud.box(x+11*u,y+14*u,15*u,12*u,UMBER)
	hud.circle(x+18*u,y+21*u,4*u,if h.hp>0 then "#ffc057" else SOFT_INK)
	hud.box(centre-34*u,y+12*u,68*u,11*u,UMBER)
	if h.hp>0 then hud.box(centre-32*u,y+14*u,.64*u*h.hp,7*u,if h.hp<40 then "#ff613d" else "#e89a36") end
	for j=1,3 do hud.box(centre+(j-2)*16*u,y+13*u,1.3*u,9*u,UMBER) end
	fitted(title,x+(w+109*u)*.5,y+7*u,w-122*u,16*u,if h.flash then CLAY else INK)
	return y+43*u
end

local function home_hint(k,ctx)
	if k.helping then return ctx.prompt end
	local h=ctx.home
	if h and not h.near and (h.dusk or ctx.night) then
		if (k.recall or 0)>0 then return `Going home   {math.floor(k.recall*100)}%` end
		local dir=if h.above then "above" elseif h.west then "west" else "east"
		return `Home {h.distance} m {dir}   /   Hold LEFT to return`
	end
	return ctx.prompt
end

local dyes={"#684481","#236960","#a0394b","#335c94"}
local function marker(k,vx,vy,vw,vh,u)
	if not k.wslot then return end
	local x,y=hud.project(vector.create(k.body.x,k.body.y+2.55,.6),k.id)
	if not x or not y or x<vx+13*u or x>vx+vw-13*u or y<vy+92*u or y>vy+vh-90*u then return end
	local color=dyes[k.wslot]
	atlas_cut(x,y,11*u,11*u,45,STOCK)
	hud.circle(x,y-6*u,11*u,STOCK)
	hud.circle(x,y-6*u,9.5*u,color)
	fitted(tostring(k.wslot),x,y-15*u,16*u,14*u,"#fff4d8")
end

-- Keep only the item in hand and the adjacent tickets on a crowded couch.
-- A player can keep building while the others are running and casting.
local function tray(k,x,y,w,u,common)
	local dye=dyes[k.wslot] or CLAY
	local tile=if w<275*u then .79 else 1
	local stamp=u*tile
	Art.vitals(k,x,y,stamp,false)
	local name=k.name
	local tabW=math.min(144*stamp,hud.measure(name,15*stamp)+40*stamp)
	atlas_cut(x+tabW*.5,y+68*stamp,tabW,20*stamp,-1,dye)
	fitted(`{k.wslot}    {name}`,x+tabW*.5,y+58*stamp,tabW-7*stamp,15*stamp,"#fff2cd")
	local left=x+153*stamp
	local span=w-153*stamp
	local mid=left+span*.5
	if not k.alive then
		prompt(`Down   {math.ceil(k.down_t)}s`,mid,y+17*u,span,u)
	elseif k.mode=="build" and k.ghost then
		local g=k.ghost
		local what=if g.ok then "LT   Place" elseif g.why=="materials" then "Need supplies" elseif g.why=="limit" then "Ward limit" else "Blocked"
		paper(left+3*u,y,span-6*u,74*u,STOCK,u)
		fitted("<  "..g.m.name.."  >",mid,y+2*u,span-11*u,17*u,INK)
		local amounts={}
		for id,n in g.m.cost do table.insert(amounts,`{Stores.count(k,id)}/{n} {short(id)}`) end
		table.sort(amounts)
		fitted(table.concat(amounts,"  "),mid,y+27*u,span-10*u,14*u,SOFT_INK)
		fitted(what,mid,y+49*u,span-10*u,16*u,if g.ok then MOSS else CLAY)
	else
		local item,bar=Keepers.selected(k)
		local around=if span>=140*u then 1 else 0
		for i=-around,around do
			local index=(k.slot+i-1)%#bar+1
			local it=bar[index]
			local on=i==0
			local a=if on then u else .74*u
			local px,py=mid+46*i*u,y+(if on then 21 else 29)*u
			local bg=if on then "#ffdc8a" else "#e4c28a"
			Art.ticket(px,py,a,on,index,bg)
			inventory_art(it,if it.kind=="blade" then k.blade else k.pick,px,py,a,bg)
			if it.n then txt(tostring(it.n),px+17*a,py+5*a,{size=14*a,color=INK,align="right",width=40*a,outline=a,outline_color=STOCK}) end
		end
		local label=if item.kind=="pick" then R.picks[k.pick] elseif item.kind=="blade" then R.blades[k.blade] else short(item.id)
		prompt(label,mid,y+53*u,span,u)
	end
	if k.toast_t>0 and k.toast and not common then prompt(k.toast,x+w*.5,y-37*u,w,u) end
end

function M.shared(group,ctx,k)
	local vx,vy,vw,vh=hud.view(k.id)
	local n=#group.members
	local u=math.min(vh/720,vw/math.max(550,250*n))
	local cx=vx+vw*.5
	local step=math.min((vw-16*u)/n,344*u)
	local top=vy+14*u
	local title=if ctx.night then `Night {ctx.home.day}` else ctx.biome
	Art.location(title,ctx.clock.hour,ctx.night,vx+vw-14*u,top,u)
	local boss=ctx.guardian or ctx.boss
	if boss and not boss.dead then
		top=Art.marquee(boss.name or "The Rootmother",boss.hp/(boss.maxhp or boss.max),boss.phase,cx,vy,top,u)
	end
	top=home_strip(ctx,cx,top,vw-270*u,u)
	local hint=if boss and not boss.dead and boss.tell then boss.tell else home_hint(k,ctx)
	for _,member in group.members do
		if member.helping then hint="UP   Help " .. member.helping .. " up" break end
	end
	if hint then prompt(hint,cx,top,math.min(490*u,vw-252*u),u) end
	local common=k.toast_t>0 and k.toast~=nil
	if common then
		for _,member in group.members do
			if member.toast_t<=0 or member.toast~=k.toast then common=false end
		end
		if common then prompt(k.toast,cx,vy+vh-135*u,vw-32*u,u) end
	end
	for i,member in group.members do
		local x=cx+(i-1-n*.5)*step+8*u
		marker(member,vx,vy,vw,vh,u)
		tray(member,x,vy+vh-98*u,step-16*u,u,common)
	end
end

function M.view(k: any, ctx: any)
	local vx, vy, vw, vh = hud.view(k.id)
	local u = math.min(vh / 720, vw / 520)
	local pad = 14 * u
	local multi = #Keepers.list()>1
	local cx = vx + vw / 2
	Art.vitals(k,vx+pad,vy+pad,u,multi)
	Art.location(ctx.biome,ctx.clock.hour,ctx.night,vx+vw-pad,vy+pad,u)

	local boss,guardian = ctx.boss,ctx.guardian
	local room = vw-384*u
	local top = vy+pad
	if room<326*u then top+=(if multi then 81 else 61)*u end
	if boss and not boss.dead then
		top=Art.marquee("The Rootmother",boss.hp/boss.max,nil,cx,vy,top,u)
	end
	if guardian and not guardian.dead and ctx.stage then
		top=Art.marquee(guardian.name,guardian.hp/guardian.maxhp,guardian.phase,cx,vy,top,u)
	end
	if k.alive and k.mode~="make" and not k.guide then
		top=home_strip(ctx,cx,top,math.min(336*u,vw-2*pad),u)
		local hint=if guardian and not guardian.dead and guardian.tell then guardian.tell else home_hint(k,ctx)
		if hint and hint~="" then
			prompt(hint,cx,top,math.min(vw-2*pad,if top<vy+80*u then math.max(room,300*u) else 490*u),u)
		end
	end

	if not k.alive then
		local width = math.min(vw - 2 * pad, 300 * u)
		local x, y = vx + (vw - width) / 2, vy + vh * 0.4
		paper(x, y - 10 * u, width, 86 * u, STOCK, u)
		txt("You are down", vx + vw / 2, y, { size = 34 * u, color = CLAY, align = "center" })
		txt(`Waking at the Hearth in {math.ceil(k.down_t)}`, vx + vw / 2, y + 44 * u, { size = 18 * u, color = INK, align = "center" })
		return
	end

	-- The make menu.
	if k.mode == "make" then
		local pw, ph = math.min(vw - 2 * pad, 460 * u), (82 + #R.recipes * 34) * u
		local px, py = vx + (vw - pw) / 2, vy + (vh - ph) / 2
		paper(px, py, pw, ph, STOCK, u)
		txt("Make", px + 16 * u, py + 12 * u, { size = 22 * u, color = INK })
		local bench = Keepers.station_near(k, T.BENCH)
		for i, r in R.recipes do
			local y = py + (48 + (i - 1) * 34) * u
			if i == k.menu then paper(px + 8 * u, y - 4 * u, pw - 16 * u, 30 * u, OCHRE, u) end
			local can = Keepers.has(k, r.cost) and (r.needs ~= "workbench" or bench)
			txt(r.name, px + 18 * u, y, { size = 16 * u, color = if can then INK else SOFT_INK })
			if r.needs == "workbench" and not bench then
				txt("Workshop", px + pw - 18 * u, y + 2 * u, { size = 13 * u, color = CLAY, align = "right" })
			else
				local parts = cost_line(k, r.cost)
				local tw = 0
				for _, p in parts do tw += hud.measure(p.text, 13 * u) + 13 * u * 0.8 end
				draw_costs(parts, px + pw - 18 * u - tw, y + 2 * u, 13 * u)
			end
		end
		hud.button(k.id, "A", px + 16 * u, py + ph - 26 * u, 20 * u)
		txt("Make", px + 42 * u, py + ph - 26 * u, { size = 14 * u, color = INK })
		hud.button(k.id, "B", px + 110 * u, py + ph - 26 * u, 20 * u)
		txt("Close", px + 136 * u, py + ph - 26 * u, { size = 14 * u, color = INK })
		if k.toast_t>0 and k.toast then prompt(k.toast,cx,py+ph+6*u,vw-36*u,u) end
		return
	end

	-- Build mode: the chosen module.
	if k.mode == "build" and k.ghost then
		local g = k.ghost
		local m = g.m
		local pw = math.min(vw - 2 * pad, 460 * u)
		local px, py = vx + (vw - pw) / 2, vy + vh - pad - 104 * u
		paper(px, py, pw, 92 * u, STOCK, u)
		local lb = hud.button(k.id, "LB", px + 12 * u, py + 10 * u, 22 * u)
		txt(m.name, px + pw / 2, py + 10 * u, { size = 20 * u, color = INK, align = "center" })
		hud.button(k.id, "RB", px + pw - 12 * u - lb, py + 10 * u, 22 * u)
		txt(m.about, px + pw / 2, py + 38 * u, { size = 13 * u, color = SOFT_INK, align = "center", width = pw - 24 * u })
		local parts = cost_line(k, m.cost)
		local tw = 0
		for _, p in parts do tw += hud.measure(p.text, 14 * u) + 14 * u * 0.8 end
		draw_costs(parts, px + (pw - tw) / 2, py + 62 * u, 14 * u)
		local sx, sy = hud.project(vector.create(g.x0 + g.w / 2, g.y0 + g.h + 0.6, 0.5), k.id)
		if sx and sy then
			local word = if g.ok then "Place" elseif g.why == "materials" then "Need materials" elseif g.why == "ground" then "Needs ground" elseif g.why=="limit" then "Ward limit" else "Blocked"
			if g.ok then
				local bw = hud.button(k.id, "LT", sx - 40 * u, sy - 12 * u, 22 * u)
				txt(word, sx - 40 * u + bw + 6 * u, sy - 10 * u, { size = 16 * u, color = "#c6e4a7", outline = 2 * u, outline_color = INK })
			else
				txt(word, sx, sy - 10 * u, { size = 16 * u, color = "#ffba9b", align = "center", outline = 2 * u, outline_color = INK })
			end
		end
	else
		-- Fan the tickets around the held item. Only print its full name.
		local sel,bar = Keepers.selected(k)
		local n=#bar
		local pitch=51*u
		local shown=math.min(9,n,math.max(1,math.floor((vw-2*pad-88*u)/pitch)))
		local first=math.clamp(k.slot-shown//2,1,n-shown+1)
		local x0 = cx - (shown-1)*pitch/2
		local y0 = vy + vh - pad - 28*u
		for i=first,first+shown-1 do
			local it=bar[i]
			local x=x0+(i-first)*pitch
			local on=i==k.slot
			local y=y0 + (if on then -10 else (i*7)%4)*u
			local stock=if on then "#ffdc8a" elseif i%2==0 then "#f2dbac" else "#e8c794"
			local scale=if on then u*1.10 else u*.94
			Art.ticket(x,y,scale,on,i,stock)
			inventory_art(it,if it.kind=="blade" then k.blade else k.pick,x,y+(if it.n then -3 else 1)*u,1.08*scale,stock)
			if it.n then
				local qty=tostring(it.n)
				txt(qty,x+18*u,y+8*u,{size=13*u,color=INK,align="right",width=40*u,outline=u,outline_color=STOCK})
			end
		end
		for _,side in {-1,1} do
			local x = cx + side*(shown*pitch*.5+17*u)
			local button = if side<0 then "LB" else "RB"
			local key = hud.key(k.id,button) or button
			stroke(x-6*u*side,y0-14*u,x+3*u*side,y0-8*u,3.8*u,INK)
			stroke(x+3*u*side,y0-8*u,x-6*u*side,y0-u,3.8*u,INK)
			stroke(x-6*u*side,y0-15*u,x+3*u*side,y0-9*u,2.4*u,STOCK)
			stroke(x+3*u*side,y0-9*u,x-6*u*side,y0-2*u,2.4*u,STOCK)
			txt(key,x,y0+u,{size=13*u,color=STOCK,width=44*u,align="center",outline=1.5*u,outline_color=INK})
		end
		if sel then
			local what = if sel.kind == "pick" then R.picks[k.pick] elseif sel.kind == "blade" then R.blades[k.blade] else short(sel.id)
			prompt(what,cx,y0-66*u,300*u,u)
		end
	end

	if k.guide and k.mode~="make" then
		field_guide(k,ctx,vx,vy,vw,vh,u)
	elseif k.toast_t > 0 and k.toast then
		prompt(k.toast,cx,vy+vh-143*u,vw-36*u,u)
	end
end

function M.loading(frac: number)
	local w, h = hud.size()
	local u = h / 720
	hud.box(0, 0, w, h, UMBER)
	txt("Hollowhearth", w / 2, h * 0.38, { size = 46 * u, color = STOCK, align = "center" })
	txt("Raising the world", w / 2, h * 0.38 + 62 * u, { size = 18 * u, color = STOCK, align = "center" })
	local bw = math.min(w-50*u,320*u)
	local ratio=math.clamp(frac,0,1)
	hud.box((w-bw)/2,h*.38+96*u,bw,8*u,INK)
	if ratio>0 then hud.box((w-bw)/2,h*.38+96*u,bw*ratio,7*u,OCHRE) end
end

return M
