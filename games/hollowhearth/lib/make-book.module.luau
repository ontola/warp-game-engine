-- Two leaves of corrugated board. When a personal view is tall, swing
-- the binding around to the bottom and turn the recipe card sideways.
local R = require("content/recipes")
local T = require("content/tiles")
local Keepers = require("lib/keepers")
local Stores = require("lib/stores")
local Items = require("lib/item-art")
local Mods = require("lib/mod-content")
local Paper = require("lib/paper-hud")

local M = {}
local ink,edge,kraft = "#452831","#81452b","#c9864d"
local milk,gold,red,green = "#fff1c8","#ffbe39","#a03831","#206459"
local pageColors = {"#f4d197","#ffdfa3","#f5d399","#ffd896"}
local function press(ox,oy,u)
	local p={}
	function p.cut(color,x,y,points)
		local pts={}
		for i=1,#points,2 do
			pts[i],pts[i+1]=ox+(x+points[i])*u,oy+(y+points[i+1])*u
		end
		hud.polygon(pts,color)
	end
	function p.dot(c,x,y,r) hud.circle(ox+x*u,oy+y*u,r*u,c) end
	function p.line(c,x,y,a,b,w)
		local dx,dy=a-x,b-y
		local d=.5*w/math.max(.01,math.sqrt(dx*dx+dy*dy))
		local h,v=dy*d,-dx*d
		p.cut(c,x,y,{h,v,dx+h,dy+v,dx-h,dy-v,-h,-v})
	end
	function p.text(str,x,y,width,size,c,align)
		local px=size*u
		px*=math.min(1,width*u/math.max(1,hud.measure(str,px)))
		hud.text(str,ox+x*u,oy+(y+.6*size)*u-.6*px,{size=px,width=width*u,color=c,align=align or "center"})
	end
	function p.rotate(x,y,a)
		if a then hud.tilt(ox+x*u,oy+y*u,a) else hud.tilt() end
	end
	function p.art(id,tier,x,y,scale,angle)
		Items.draw(id,tier,ox+x*u,oy+y*u,u*scale,angle)
	end
	return p
end

local function board(p,x,y,w,h,stock)
	local outline={0,6,14,0,w*.63,3,w-7,1,w,13,w-3,h*.58,w,h-17,w-10,h,w*.36,h-1,15,h+1,2,h-12}
	p.cut({.07,.02,.02,.52},x+6,y+16,outline)
	p.cut(ink,x+2,y+11,outline)
	p.cut("#a86236",x,y+8,outline)
	-- The wavy inner ply catches the light along the sawn edge.
	for i=15,w-20,14 do
		p.cut("#6f3a29",x+i,y+h,{-2,-2,10,-2,5,7,2,7})
		p.line("#e4a95c",x+i+8,y+h+7,x+i+12,y+h-1,2)
	end
	p.cut("#ffcf83",x,y+3,outline)
	p.cut(stock,x,y,outline)
	p.line("#edaf65",x+17,y+2,x+w*.63,y+5,3)
	p.line("#98512e",x+w-6,y+11,x+w-8,y+h*.54,2)
	-- Fibres stay in place across frames.
	for i=1,92 do
		local fx,fy=x+11+(i*61.18)%(w-29),y+9+(i*83.49)%(h-18)
		p.line(if i%3==0 then "#e3a766" else "#b87746",fx,fy,fx+3+i%9,fy-i%3,1+i%2)
	end
end

local function tape(p,x,y,a)
	p.rotate(x,y,a)
	p.cut("#edd080",x,y,{-36,-10,35,-9,32,-4,36,0,33,4,36,9,-35,11,-32,4,-36,0,-33,-5})
	p.line("#ffe3a2",x-31,y-7,x+31,y-8,2)
	p.line("#d9ac64",x-32,y+9,x+32,y+7,2)
	p.rotate()
end

local function clasp(p,x,y,vertical)
	if vertical then p.rotate(x,y,90) end
	for _,s in {-1,1} do
		p.dot(edge,x+s*23,y+2,11)
		p.dot("#f0af58",x+s*23,y,10)
		p.dot(ink,x+s*23,y,7)
	end
	p.line(ink,x-23,y+2,x+23,y+2,10)
	p.line("#c16f34",x-23,y-1,x+23,y-1,8)
	p.line("#ffd16d",x-23,y-3,x+23,y-3,5)
	p.line(milk,x-14,y-4,x+9,y-4,2)
	if vertical then p.rotate() end
end

local function sparkle(p,x,y,r,c)
	p.cut(c,x,y,{0,-r,.25*r,-.23*r,.8*r,0,.2*r,.23*r,0,r,-.2*r,.23*r,-.8*r,0,-.25*r,-.23*r})
end

-- A bookmark sticks out above the board, clear of the hearts and stamps.
local function tab(p,k,x,label,color)
	local shape={0,7,3,-23,14,-30,169,-32,177,-26,181,6}
	p.cut(ink,x+2,1,shape)
	p.cut(color,x,0,shape)
	p.line({1,.94,.71,.55},x+14,-28,x+167,-30,2)
	p.cut(milk,x+10,-25,{1,2,88,0,90,20,0,21})
	p.text((hud.key(k.id,"LB") or "LB").." / "..(hud.key(k.id,"RB") or "RB"),x+14,-26,80,19,ink)
	p.text(label,x+104,-28,67,22,milk)
end

-- Both pages are made with the same paper and tools.
M.press,M.board,M.tape,M.sparkle,M.tab=press,board,tape,sparkle,tab

local function banner(p,k,w,small)
	local y=if small then 39 else 49
	p.rotate(132,y,-3)
	p.cut(ink,23,y+5,{0,-24,208,-30,225,-21,216,1,222,21,5,27,10,9})
	p.cut("#205957",23,y,{0,-24,208,-30,225,-21,216,1,222,21,5,27,10,9})
	p.line("#337569",44,y-19,228,y-26,3)
	p.line("#164746",68,y+22,222,y+16,4)
	-- Crossed scissors with two thumb loops.
	for _,s in {-1,1} do
		p.cut(if s==1 then "#a1c9c4" else milk,66,y,{-8,-4*s,19,-16*s,14,-4*s,0,3*s})
		p.dot("#ff8951",50,y+s*10,9)
		p.dot("#205957",50,y+s*10,4)
	end
	p.dot(ink,65,y,5)
	p.dot(gold,65,y,3)
	p.rotate()
	for i,a in {-5,3,-4,4} do
		local x=98+(i-1)*33
		p.rotate(x+13,y,a)
		p.text(string.sub("MAKE",i,i),x-1,y-27-(i%2)*2,35,46,if i==2 then "#ffce62" else milk)
		p.rotate()
	end
	p.rotate(w-114,y,2)
	p.cut("#f4cd8a",w-114,y,{-78,-17,73,-19,79,14,-72,18})
	p.dot(edge,w-178,y+1,6)
	p.dot(gold,w-178,y,4.5)
	p.dot(milk,w-179,y-1,2)
	p.text(k.name,w-165,y-14,115,22,ink)
	p.rotate()
end

local function swatch(p,x,y,size,angle,i,on,ready,owned)
	p.rotate(x,y,angle)
	local l=size*.5
	local shape={-l,-l+3,-l*.18,-l,l-4,-l+2,l,-l+10,l-1,l-4,l-12,l,-l+3,l-1,-l,l*.37}
	p.cut("#874a2d",x+2,y+5,shape)
	if on then
		local b=l+5
		p.cut("#923527",x-1,y+3,{-b-2,-b-3,b-4,-b-2,b+3,-b+6,b+1,b,-b+2,b+2})
		p.cut("#fffade",x,y,{-b,-b,b-4,-b,b,-b+6,b,b-2,-b+2,b})
	end
	p.cut(if on then "#d17429" else "#c28b56",x,y+2,shape)
	p.cut(if on then "#ffbf37" else pageColors[i%4+1],x,y,shape)
	p.line(if on then "#ffe17e" else "#ffedbb",x-l+3,y-l+4,x-2,y-l+1,2)
	p.cut(if on then "#ffe398" else "#fff0bc",x+l,y+l,{-14,-1,0,-13,-2,-4})
	p.rotate()
	local id,tier=Items.product(R.recipes[i])
	p.art(id,tier,x,y,.026*size,angle)
	if on then
		p.rotate(x,y-l,-7)
		p.cut(red,x,y-l,{-16,-4,16,-6,14,4,-14,6})
		p.line("#fb8461",x-14,y-l-2,x+14,y-l-4,2)
		p.rotate()
		sparkle(p,x+l-4,y-l+5,12,milk)
		sparkle(p,x-l+4,y+l-3,8,milk)
	end
	if owned or ready then
		local bx,by=x-l+6,y-l+7
		p.dot(ink,bx,by+1,10)
		p.dot(if owned then "#316877" else "#368158",bx,by,9)
		if owned then
			p.line(milk,bx-5,by,bx-1,by+4,3)
			p.line(milk,bx-2,by+4,bx+5,by-4,3)
		else p.dot("#e0ff88",bx,by,4) end
	end
end

local function portrait(p,r,x,y,pop)
	local id,tier=Items.product(r)
	local pts={}
	for i=0,29 do
		local a=i*math.pi/15
		local d=(if i%2==0 then 87 else 72)+i*13%9
		table.insert(pts,math.cos(a)*d)
		table.insert(pts,math.sin(a)*d*.89)
	end
	p.cut("#c59861",x+2,y+5,pts)
	p.cut(if id=="wings" or tier==3 then "#854557" else "#285660",x,y,pts)
	sparkle(p,x-62,y-34,12,"#ffdd76")
	sparkle(p,x+62,y+19,14,milk)
	sparkle(p,x+49,y+39,7,gold)
	sparkle(p,x-46,y+42,6,milk)
	p.art(id,tier,x,y,4.36*(1+pop),-4+90*pop)
end

local function card(p,k,r,x,y,w,h,small,pop)
	local shape={0,5,w-13,0,w,12,w-3,h-14,w-15,h-2,11,h,2,h-7}
	p.cut(edge,x+2,y+6,shape)
	p.cut("#ffedc5",x,y,shape)
	local sx=if small then x+212 else x+15
	local row=if small then y+61 else y+247
	local sw=x+w-sx-15
	local name=r.name..(if (r.gives.count or 1)>1 then "  x"..r.gives.count else "")
	local charm=Mods.items[r.gives.charm]
	local rank=if charm then math.min(charm.rank+1,#charm.effects) else 0
	if charm and #charm.effects>1 then name..="  "..string.rep("I",rank) end
	p.text(name,sx,y+(if small then 9 else 13),sw,32,ink)
	portrait(p,r,if small then x+106 else x+w*.5,if small then y+96 else y+146,pop)
	tape(p,x+18,y+9,-32)
	tape(p,x+w-15,y+h-11,-38)
	local costs={}
	for id in r.cost do table.insert(costs,id) end
	table.sort(costs)
	for i,id in costs do
		local cy=row+(i-1)*40
		local have,need=Stores.count(k,id),r.cost[id]
		p.line("#e2ba82",sx+6,cy-4,sx+sw-3,cy-6,1.5)
		p.art(id,1,sx+23,cy+14,1.08,-5)
		p.text(Keepers.item_name(id),sx+49,cy+1,sw-143,22,ink,"left")
		p.text(tostring(have).." / "..need,sx+sw-89,cy+1,81,22,if have<need then red else green,"right")
	end
	local gear=r.gives.gear
	local line1,line2
	if gear=="hasHook" then
		local lt=hud.key(k.id,"LT") or "LT"
		line1="Hold "..lt.." with a tool to hook."
		line2="Swing sideways, reel up or down."
	elseif gear=="wings" then
		line1="Jump, then hold "..(hud.key(k.id,"A") or "A").." again to fly."
		line2="Land to wind the wings back up."
	elseif charm then
		line1=if rank>charm.rank and charm.rank>0 then "Next   "..charm.effects[rank] else charm.effects[rank]
		line2=if charm.rank==0 then "For the whole party" else `Party rank   {charm.rank} / {#charm.effects}`
	end
	if line1 then
		local t=if small then row+74 else row+97
		p.text(line1,sx,t,sw,19,ink)
		p.text(line2,sx,t+23,sw,18,"#835137")
	elseif not small then
		p.text(if Stores.near(k) then "Backpack + Hearth supplies" else "Backpack supplies",sx,y+376,sw,18,"#815035")
	end
end

local function footer(p,k,x,y,w,status,color,active)
	-- A torn strip of stock across the bottom of the index.
	local shape={0,1,w-16,-3,w,8,w-5,41,w*.3,43,9,41}
	p.cut(edge,x,y+4,shape)
	p.cut("#ffe6af",x,y,shape)
	local function button(at,key,title)
		p.dot(ink,at,y+22,15)
		p.dot(if key=="B" then red else green,at,y+20,14)
		p.text(hud.key(k.id,key) or key,at-13,y+8,26,20,milk)
		p.text(title,at+21,y+7,70,21,ink,"left")
	end
	button(x+27,"B","Close")
	if active then button(x+140,"A","Make") end
	local at=if active then 222 else 114
	p.line("#bd854b",x+at,y+5,x+at-2,y+35,2)
	-- The eighteenth stamp takes the spot normally used by the counter.
	if #R.recipes>=3*R.columns then
		w-=88
		p.line("#bd854b",x+w,y+5,x+w-2,y+35,2)
		p.text(k.menu.." / "..#R.recipes,x+w+6,y+7,72,21,edge)
	end
	p.text(status,x+at+10,y+7,w-at-26,21,color)
end

function M.draw(k,vx,vy,vw,vh)
	local small=vw/vh<1.28
	local w,h=if small then 576 else 1000,if small then 638 else 486
	local u=math.min(vw/(w+68),vh/(h+88))
	local p=press(vx+(vw-w*u)*.5,vy+(vh-h*u)*.5-6*u,u)
	local bench=Keepers.station_near(k,T.BENCH)
	local pop=.072*math.max(0,1-k.menuAge/.16)
	local left=if small then w else 610
	hud.box(vx,vy,vw,vh,{.07,.03,.075,.49})
	tab(p,k,left-206,"Gear","#ad3841")
	board(p,0,0,left,if small then 329 else h,kraft)
	if small then
		board(p,0,347,w,h-347,"#db9d5b")
	else
		board(p,627,0,w-627,h,"#db9d5b")
	end
	banner(p,k,left,small)
	Paper.hearts(k,vx+(vw-w*u)*.5+(if small then 249 else 260)*u,vy+(vh-h*u)*.5+(if small then 20 else 27)*u,.84*u)
	local r=R.recipes[k.menu]
	local upgrading=r.gives.charm and Mods.items[r.gives.charm].rank>0
	local status,color,active=if upgrading then "Ready to upgrade" else "Ready to make",green,true
	-- Keep the selected row in the middle when there are more on both sides.
	local rows=math.ceil(#R.recipes/R.columns)
	local first=math.clamp((k.menu-1)//R.columns-1,0,math.max(0,rows-3))
	local offset=first*R.columns
	for i=offset+1,math.min(#R.recipes,offset+3*R.columns) do
		local recipe=R.recipes[i]
		local reason,owned=Keepers.recipeStatus(k,recipe,bench)
		local on=i==k.menu
		local x=(if small then 62 else 68)+(i-1)%R.columns*(if small then 90 else 93)
		local y=(if small then 117 else 143)+(i-1-offset)//R.columns*(if small then 79 else 99)
		local size=if small then 65 else 78
		swatch(p,x,y,if on then size*(1.055+pop) else size,(i*17)%9-4,i,on,not reason,owned)
		if on and reason then
			status,color,active=reason,if owned then green else red,false
		end
	end
	if #R.recipes<3*R.columns then
		local ix,iy=if small then 512 else 533,if small then 275 else 341
		p.rotate(ix,iy,-6)
		p.text(k.menu.." / "..#R.recipes,ix-43,iy-15,86,24,"#613829")
		p.line("#965831",ix-34,iy+17,ix+35,iy+14,3)
		p.rotate()
	elseif rows>3 then
		local x=left-14
		p.line(edge,x,94,x,if small then 312 else 388,3)
		local dy=(if small then 218 else 294)/rows
		p.line(milk,x,94+dy*first,x,94+dy*(first+3),6)
	end
	if small then
		card(p,k,r,24,368,528,188,true,pop)
		for _,x in {90,288,486} do clasp(p,x,340,true) end
	else
		card(p,k,r,656,30,320,424,false,pop)
		for _,y in {90,244,395} do clasp(p,618,y,false) end
	end
	-- Keep the acknowledgement on the strip, never over the ingredients.
	if k.made==k.menu and k.toast_t>1 and not r.gives.gear and not r.gives.charm then
		status,color="Made "..r.name,green
	end
	footer(p,k,25,if small then 577 else 418,left-55,status,color,active)
end
return M
