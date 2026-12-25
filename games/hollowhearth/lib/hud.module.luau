-- What each person sees over their view: health, the hotbar, build mode,
-- the make menu, the time of day and the Rootmother's health.

local Errands = require("lib/errands")
local Mods = require("lib/mod-content")
local Stories = require("lib/story-cards")
local Items = require("lib/item-art")
local Book = require("lib/make-book")
local Wardrobe = require("lib/wardrobe")
local Outfits = require("lib/outfits")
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
	txt(if Mods.pages>2 then "LB Mods   /   RB Quests" else "LB / RB   Quests",x+w-20*u,y+226*u,{size=13*u,color=umber,align="right",width=186*u})
end

-- Each world marker belongs to this camera. Keep the entire label on
-- one side of the split and let the rescue prompt take priority.
local function canTalk(k)
	return k.mode=="play" and k.alive and not k.guide and not k.helping
end
local function neighbours(k,vx,vy,vw,vh,u,members)
	if not members and not canTalk(k) then return end
	for _,n in Errands.people do
		if not n.visible then continue end
		local x,y=hud.project(vector.create(n.poseX,n.y+2.6,.64),k.id)
		if not x or x<vx+21*u or x>vx+vw-21*u or y<vy+87*u or y>vy+vh-110*u then continue end
		-- The camera owner may be far away or busy building. Offer the
		-- prompt to whoever can talk, favouring a ready hand-in.
		local mark,near=nil,false
		for _,viewer in members or {k} do
			if not canTalk(viewer) then continue end
			local here=Errands.nearby(n,viewer)
			if not near or here then mark=Errands.marker(n,viewer) end
			if here then
				near=true
				if mark=="?" then break end
			end
		end
		if not mark and not near then continue end
		y+=2*u*math.sin(3*game.time()+n.i)
		local color=if mark=="?" then "#4b9872" else "#ffd36a"
		local w=if near then 116*u else 29*u
		local mx=math.max(math.min(x,vx+vw-w*.5-4*u),vx+w*.5+4*u)
		atlas_cut(mx,y+10*u,11*u,11*u,45,INK)
		atlas_cut(mx,y+2*u,w,27*u,-3,INK)
		atlas_cut(mx,y,w-3*u,25*u,-3,if near then STOCK else color)
		local ix=if near then mx-w*.5+16*u else mx
		if mark=="mail" then Items.draw("mail",1,ix,y,.72*u,-8)
		else fitted(mark or "...",ix,y-12*u,22*u,20*u,INK) end
		if near then fitted("UP   "..n.story.name,mx+11*u,y-10*u,w-32*u,17*u,INK) end
	end
end

local function inventory_art(it, k, x, y, scale)
	Items.draw(it.id or it.kind, if it.kind=="blade" then k.blade else k.pick,x,y,scale)
end

local function prompt(text: string, cx: number, y: number, maxWidth: number, u: number)
	local size=math.min(16*u, 16*u*(maxWidth-14*u)/math.max(1,hud.measure(text,16*u)))
	txt(text,cx,y,{size=size,width=maxWidth,align="center",color="#fff0c8",outline=2.2*u,outline_color=INK})
end

local function gear_strip(k,x,y,u)
	local item=Keepers.selected(k)
	if item.kind~="item" then
		atlas_cut(x+25*u,y+u,51*u,22*u,-2,INK)
		atlas_cut(x+25*u,y,49*u,20*u,-2,if k.hook then "#ffce62" else STOCK)
		Items.draw("hasHook",1,x+10*u,y,.6*u)
		fitted(hud.key(k.id,"LT") or "LT",x+35*u,y-9*u,24*u,15*u,INK)
	end
	if k.wings then
		local charge=math.clamp(k.charge or 0,0,1)
		atlas_cut(x+99*u,y+u,88*u,22*u,1,INK)
		atlas_cut(x+99*u,y,86*u,20*u,1,if k.flying then "#ffce62" else STOCK)
		Items.draw("wings",1,x+68*u,y,.68*u)
		fitted(hud.key(k.id,"A") or "A",x+86*u,y-9*u,14*u,15*u,INK)
		hud.box(x+95*u,y-5*u,44*u,11*u,INK)
		if charge>0 then
			hud.box(x+96*u,y-4*u,42*u*charge,9*u,if charge<.23 then "#ee6441" else "#5cb697")
			hud.box(x+96*u,y-4*u,42*u*charge,2*u,"#ffdf95")
		end
		for n=1,3 do atlas_cut(x+(96+10.5*n)*u,y,1.7*u,10*u,11,INK) end
	end
end

-- A pair of punched cardboard badges. Two filled rivets mean the next
-- swing or dive triggers the third hit. Continuous effects use a ribbon.
local function badge(item,x,y,u,fill,pips,angle)
	local ready=fill==1
	hud.circle(x,y+u,18*u,INK)
	hud.circle(x,y,17*u,if ready then "#ffbf3c" else "#ac774c")
	hud.circle(x,y-u,15.5*u,if ready then "#fff2bc" else STOCK)
	Items.draw(item.id,item.tier,x,y-u,.94*u,angle)
	if pips then
		for i=1,2 do
			local px=x+(i*10-15)*u
			hud.circle(px,y+15*u,4.7*u,INK)
			if fill*2>=i then
				hud.circle(px,y+15*u,3.3*u,item.color)
				hud.circle(px-u,y+14*u,1.4*u,"#fff5b4")
			end
		end
	elseif fill then
		hud.box(x-13*u,y+12*u,26*u,7*u,INK,2*u)
		if fill>0 then
			hud.box(x-11*u,y+13.5*u,22*u*fill,4*u,item.color)
			hud.box(x-11*u,y+13.5*u,22*u*fill,u,"#fff0c1")
		end
	end
end

local function badges(k,x,y,u)
	local hat,pin=Outfits.list[k.hat],Outfits.list[k.pin]
	if hat then
		local fill,pips
		if hat.family=="lion" then fill,pips=k.combo/2,true
		elseif hat.family=="hive" and hat.tier==3 then fill,pips=(k.beeHits%3)/2,true
		elseif hat.family=="prism" then fill=k.weave
		elseif hat.family=="swift" then fill=k.draw end
		badge(hat,x+18*u,y,u,fill,pips,-7)
		x+=38*u
	end
	if pin then badge(pin,x+18*u,y,u,k.pinMeter,false,6) end
end

local function badge_count(k)
	if not k.alive or k.guide then return 0 end
	return (if k.hat>0 then 1 else 0)+(if k.pin>0 then 1 else 0)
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
local function tray_margin(k)
	if badge_count(k)>0 then return 76 end
	if k.alive and k.mode=="play" and k.hasHook then return 51 end
	return 37
end

local function tray(k,x,y,w,u,common)
	local dye=dyes[k.wslot] or CLAY
	local tile=if w<275*u then .79 else 1
	local stamp=u*tile
	Art.vitals(k,x,y,stamp,false)
	local gear=k.alive and k.mode=="play" and k.hasHook
	if gear then gear_strip(k,x+6*stamp,y-13*stamp,stamp) end
	if badge_count(k)>0 then
		-- Shift up over the tickets only if both travel labels are present.
		local wide=gear and k.wings
		local offset=if wide then 155 elseif gear then 63 else 4
		badges(k,x+offset*stamp,y-(if wide then 33 else 23)*u,u)
	end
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
			inventory_art(it,k,px,py,a)
			if it.n then txt(tostring(it.n),px+17*a,py+5*a,{size=14*a,color=INK,align="right",width=40*a,outline=a,outline_color=STOCK}) end
		end
		local label=if item.kind=="pick" then R.picks[k.pick] elseif item.kind=="blade" then R.blades[k.blade] else short(item.id)
		prompt(label,mid,y+53*u,span,u)
	end
	if k.toast_t>0 and k.toast and not common then
		prompt(k.toast,x+w*.5,y-tray_margin(k)*u,w,u)
	end
end

function M.shared(group,ctx,k)
	local vx,vy,vw,vh=hud.view(k.id)
	local n=#group.members
	local u=math.min(vh/720,vw/math.max(550,250*n))
	local cx=vx+vw*.5
	local step=math.min((vw-16*u)/n,344*u)
	local top=vy+14*u
	local common=k.toast_t>0 and k.toast~=nil
	local margin=0
	for _,member in group.members do
		margin=math.max(margin,tray_margin(member))
		if member.toast_t<=0 or member.toast~=k.toast then common=false end
	end
	-- Leave the occupied part of every tray clear of floating labels.
	local playHeight=vh-margin*u
	neighbours(k,vx,vy,vw,playHeight,u,group.members)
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
	if common then prompt(k.toast,cx,vy+playHeight-98*u,vw-32*u,u) end
	for i,member in group.members do
		local x=cx+(i-1-n*.5)*step+8*u
		marker(member,vx,vy,vw,playHeight,u)
		tray(member,x,vy+vh-98*u,step-16*u,u,common)
	end
end

function M.view(k: any, ctx: any)
	local vx, vy, vw, vh = hud.view(k.id)
	if k.alive and k.mode=="talk" and k.talking then
		local a = math.min(vh/720,vw/520)
		Art.hearts(k,vx+14*a,vy+14*a,a)
		Stories.talk(k,Errands.dialogue(k),vx,vy,vw,vh)
		return
	end
	if k.alive and k.guide and k.journal then
		Stories.journal(k,Errands.journal(k),vx,vy,vw,vh)
		return
	end
	if k.alive and k.mode=="make" then
		if k.gearPage then Wardrobe.draw(k,vx,vy,vw,vh)
		else Book.draw(k,vx,vy,vw,vh) end
		return
	end
	local u = math.min(vh / 720, vw / 520)
	local pad = 14 * u
	local multi = #Keepers.list()>1
	local cx = vx + vw / 2
	neighbours(k,vx,vy,vw,vh,u)
	Art.vitals(k,vx+pad,vy+pad,u,multi)
	local worn=badge_count(k)
	Art.location(ctx.biome,ctx.clock.hour,ctx.night,vx+vw-pad,vy+pad,u)

	local boss,guardian = ctx.boss,ctx.guardian
	local room = vw-(384+64*worn)*u
	local top = vy+pad
	local gear=k.alive and k.mode=="play" and k.hasHook and not k.guide
	local below=if multi then 81 else 61
	if gear then gear_strip(k,vx+pad+6*u,vy+pad+(below+9)*u,u) end
	if room<326*u then top+=(below+(if gear then 28 else 0))*u end
	if boss and not boss.dead then
		top=Art.marquee("The Rootmother",boss.hp/boss.max,nil,cx,vy,top,u)
	end
	if guardian and not guardian.dead and ctx.stage then
		top=Art.marquee(guardian.name,guardian.hp/guardian.maxhp,guardian.phase,cx,vy,top,u)
	end
	-- The marquee cords hang behind the badges on a tall split.
	if worn>0 then badges(k,vx+pad+158*u,vy+pad+23*u,u) end
	if k.alive and not k.guide then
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
			inventory_art(it,k,x,y+(if it.n then -3 else 1)*u,1.08*scale)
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

	if k.guide then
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
