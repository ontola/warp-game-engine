-- A Keeper's costume board. Three shelves of hats, then a row of pin
-- badges. On a narrow stage the inspection card goes below the shelves.
local Book = require("lib/make-book")
local Paper = require("lib/paper-hud")
local Outfits = require("lib/outfits")
local Stores = require("lib/stores")
local Keepers = require("lib/keepers")

local M = {}
local ink,kraft,edge = "#432836","#d79251","#8c4c30"
local milk,gold,red,green = "#fff4d3","#ffc139","#ad3841","#176452"
local night,sea = "#203d4b","#305865"
local labels = {"Hat I","Hat II","Hat III","Pins"}
local roles = {
	lion="Melee",swift="Archery",prism="Magic",hive="Companion",
	spring="Double jump",spool="Roll",bud="Healing",shell="Defense",comet="Impact",clock="Mana",
}
local legend = {"Worn","Owned","Make","Locked"}

local function title(p,x,y)
	p.rotate(x,y,-3)
	local flag={-97,-25,88,-27,101,-19,94,0,100,23,-90,26,-100,16,-92,2}
	p.cut(ink,x+1,y+5,flag)
	p.cut(red,x,y,flag)
	p.line("#f57b57",x-93,y-23,x+85,y-25,3)
	p.line("#882d39",x-81,y+22,x+96,y+20,3)
	-- A bent wire hanger and a scrap of ribbon.
	p.dot(gold,x-66,y-10,7)
	p.dot(red,x-66,y-10,4)
	p.line(red,x-74,y-8,x-68,y-7,5)
	p.line(gold,x-66,y-5,x-66,y,3)
	for _,s in {-1,1} do
		p.line(gold,x-66,y-1,x-66+s*19,y+10,3.5)
		p.cut(milk,x-66,y,{0,0,s*7,-4,s*6,4})
	end
	p.line(gold,x-86,y+10,x-46,y+10,4)
	p.rotate()
	for i,a in {-7,4,-3,6} do
		local cx=x-25+(i-1)*32
		p.rotate(cx,y,a)
		p.text(string.sub("GEAR",i,i),cx-17,y-25-i%2*4,34,45,if i==3 then gold else milk)
		p.rotate()
	end
end

local function slot(p,x,y,w,index,label,small)
	local item=Outfits.list[index]
	local tag={0,-15,12,-23,w-3,-25,w,19,w-5,23,12,22,1,16}
	p.cut(edge,x+1,y+4,tag)
	p.cut("#ffdf9e",x,y,tag)
	p.dot(edge,x+10,y,4)
	p.dot(kraft,x+10,y,2.5)
	p.dot(ink,x+37,y+1,19)
	p.dot(if item then milk else "#bf884f",x+37,y,18)
	if item then
		p.art(item.id,item.tier,x+37,y,1.08,-5)
	else
		p.line(edge,x+30,y,x+44,y,3)
	end
	if small then
		p.text(label,x+57,y-12,w-61,20,ink)
	else
		p.text(label,x+66,y-22,w-72,16,edge,"left")
		p.text(if item then item.name else "Empty",x+66,y-5,w-75,21,ink,"left")
	end
end

local function badge(p,x,y,kind)
	if kind=="lock" then
		p.dot(ink,x,y-4,6)
		p.dot("#f5d399",x,y-4,3)
		p.cut(ink,x,y,{-8,-4,8,-5,8,7,-7,8})
		p.dot(gold,x,y,2)
		p.line(gold,x,y,x,y+4,1.8)
	else
		p.dot(ink,x,y+1,10)
		p.dot(if kind=="worn" then green else sea,x,y,9)
		if kind=="worn" then
			p.line(milk,x-5,y,x-1,y+4,3)
			p.line(milk,x-2,y+4,x+5,y-4,3)
		elseif kind=="owned" then
			Book.sparkle(p,x,y,8,milk)
		else
			p.dot("#c5f469",x,y,4.5)
		end
	end
end

local function stamp(p,k,i,x,y,w,h,pop)
	local item=Outfits.list[i]
	local on=i==k.look
	local _,ready=Outfits.status(k,i)
	local worn,owned=Outfits.worn(k,i),Outfits.owned(k,i)
	local pin=item.type=="pin"
	local a=(i*17)%7-3
	local dx,dy=w*.5,h*.5
	local shape=if pin then
		{-dx,-dy*.5,-dx*.48,-dy,dx*.55,-dy+1,dx,-dy*.5,dx,dy*.53,dx*.5,dy,-dx*.55,dy-1,-dx,dy*.5}
		else {-dx,-dy+4,-dx*.45,-dy,dx-6,-dy+1,dx,-dy+7,dx-1,dy-10,dx-11,dy,-dx+3,dy-1,-dx,dy*.3}
	p.rotate(x,y,a)
	p.cut(night,x+1,y+5,shape)
	if on then
		local rim={}
		for j=1,#shape,2 do
			rim[j],rim[j+1]=shape[j]*(1+5/dx),shape[j+1]*(1+5/dy)
		end
		p.cut("#87373a",x,y+4,rim)
		p.cut("#fffcdf",x,y,rim)
	end
	p.cut(if on then "#d76b29" else "#976038",x,y+3,shape)
	p.cut(if on then gold elseif worn then "#ace8bf" elseif ready then "#ffe3aa" else "#dbbd90",x,y,shape)
	if not pin then
		-- The coloured spine is continuous up a family of hats.
		p.cut(item.color,x-dx,y,{1,-dy+5,10,-dy+4,12,dy-1,4,dy-1})
		p.cut("#fff0be",x+dx,y+dy,{-13,0,-1,-11,-3,-4})
		p.line(milk,x-dx+12,y-dy+4,x+6,y-dy+1,1.6)
	end
	p.rotate()
	local scale=math.min(w,h)*(if pin then .026 else .029)
	p.art(item.id,item.tier,x,y,scale*(if on then 1.07+pop else 1),a)
	local state=if worn then "worn" elseif owned then "owned" elseif ready then "ready" else "lock"
	badge(p,x-dx+7,y-dy+6,state)
	if on then
		Book.sparkle(p,x+dx-4,y-dy+5,13,milk)
		Book.sparkle(p,x-dx+4,y+dy-5,8,milk)
		p.cut(red,x,y-dy,{-16,-4,13,-8,16,2,-13,6})
		p.line("#ff956e",x-13,y-dy-2,x+11,y-dy-6,2)
	end
end

local function shelves(p,k,top,step,pop)
	local h=step*4+12
	local shape={0,6,9,0,530,2,536,10,533,h-8,526,h,4,h-1}
	p.cut(edge,21,top+5,shape)
	p.cut(night,20,top,shape)
	p.cut(sea,20,top+3,shape)
	for row=1,4 do
		local pin=row==4
		local y=top+6+step*(row-.5)
		if row>1 then
			p.line(night,29,y-step*.5,545,y-step*.5,3)
			p.line("#547a79",27,y-step*.5+2,538,y-step*.5+2,1.5)
		end
		local ribbon={0,-15,76,-17,69,-1,76,15,2,16}
		p.cut(night,15,y+4,ribbon)
		p.cut(if pin then gold else red,15,y,ribbon)
		p.text(labels[row],19,y-13,61,21,if pin then ink else milk)
		local cols=if pin then 6 else 4
		local pitch=456/cols
		for col=1,cols do
			local i=(row-1)*4+col
			local x=92+pitch*(col-.5)
			stamp(p,k,i,x,y,pitch-16,step-17,pop)
		end
	end
	local y=top+h+22
	p.text((hud.key(k.id,"move") or "D-pad").."   Choose",25,y-12,128,20,ink,"left")
	for j,kind in {"worn","owned","ready","lock"} do
		local x=166+(j-1)*100
		badge(p,x,y,kind)
		p.text(legend[j],x+16,y-12,73,20,ink,"left")
	end
end

-- A pleated paper rosette with alternating light and dark folds.
local function portrait(p,item,x,y,r,pop)
	local points={}
	for i=0,27 do
		local a=i*math.pi/14
		local d=if i%2==0 then r+2 else r-10
		points[2*i+1],points[2*i+2]=d*math.cos(a),d*math.sin(a)
	end
	p.cut("#c78d53",x+2,y+5,points)
	p.cut(item.color,x,y,points)
	for i=1,#points,4 do
		p.cut({.16,.05,.07,.29},x,y,{0,0,points[i],points[i+1],points[i+2],points[i+3]})
	end
	p.dot(ink,x,y+2,r-14)
	p.dot(night,x,y,r-14)
	Book.sparkle(p,x-r*.78,y-r*.41,11,milk)
	Book.sparkle(p,x+r*.80,y+r*.25,12,gold)
	Book.sparkle(p,x+r*.63,y+r*.48,6,milk)
	p.art(item.id,item.tier,x,y,.048*r*(1+pop),-5+pop*80)
end

local function costs(p,k,item,x,y,w)
	local ids={}
	for id in item.cost do table.insert(ids,id) end
	table.sort(ids)
	local width=math.min(180,w/math.max(1,#ids))
	for i,id in ids do
		local at=x+(w-width*#ids)*.5+(i-1)*width
		local have,need=Stores.count(k,id),item.cost[id]
		p.art(id,1,at+16,y,.95,-6)
		p.text(Keepers.item_name(id),at+35,y-12,width-98,20,ink,"left")
		p.text(have.." / "..need,at+width-59,y-12,54,20,if have<need then red else green,"right")
	end
end

local function button(p,k,key,x,y,color)
	p.dot(ink,x,y+2,15)
	p.dot(color,x,y,14)
	p.text(hud.key(k.id,key) or key,x-13,y-12,26,20,milk)
end

local function card(p,k,x,y,w,h,small,pop)
	local item=Outfits.list[k.look]
	local action,ready,hint=Outfits.status(k,k.look)
	local shape={2,6,w*.34,1,w-13,3,w,15,w-3,h-10,w-10,h-2,14,h,1,h-8}
	p.cut(edge,x+1,y+6,shape)
	p.cut("#ffedc5",x,y,shape)
	local sx=if small then x+181 else x+15
	local sw=x+w-15-sx
	p.text(item.name,sx,y+8,sw,31,ink)
	portrait(p,item,if small then x+94 else x+w*.5,y+(if small then 99 else 128),76,pop)
	Book.tape(p,x+19,y+(if small then 22 else 9),-31)
	Book.tape(p,x+w-15,y+(if small then 22 else 8),34)
	local start=y+(if small then 44 else 215)
	for i,line in item.lines do
		p.text(line,sx,start+(i-1)*(if small then 22 else 24),sw,21,ink)
	end
	local row=y+h-101
	p.line("#deb37a",sx+3,row-20,sx+sw-2,row-22,1.5)
	if not Outfits.owned(k,k.look) and hint~="First hat is free" then
		costs(p,k,item,sx,row,sw)
	else
		local cx=sx+sw*.5
		local slotName=if item.type=="hat" then labels[item.tier] else "Pin"
		p.cut(sea,cx,row,{-104,-12,105,-14,98,0,103,13,-104,14,-98,1})
		for _,s in {-1,1} do Book.sparkle(p,cx+s*87,row,7,gold) end
		p.text(slotName.."   /   "..roles[item.family],cx-75,row-12,150,20,milk)
	end
	p.text(hint,sx,row+17,sw,20,if ready then green else edge)
	local cy=y+h-28
	local strip={0,-19,w-37,-21,w-23,-14,w-27,19,4,20}
	p.cut("#cc935a",x+12,cy+3,strip)
	p.cut(if ready then green else red,x+12,cy,strip)
	button(p,k,"B",x+w-99,cy,red)
	p.text("Close",x+w-79,cy-13,62,21,milk)
	p.line("#ebb780",x+w-126,cy-13,x+w-127,cy+13,2)
	if ready then
		button(p,k,"A",x+38,cy,"#31875d")
		p.text(action,x+60,cy-14,w-194,23,milk,"left")
	else
		badge(p,x+37,cy,"lock")
		p.text(action,x+56,cy-13,w-193,21,milk,"left")
	end
end

function M.draw(k,vx,vy,vw,vh)
	local small=vw/vh<1.28
	local w,h=if small then 576 else 992,if small then 686 else 540
	local u=math.min(vw/(w+52),vh/(h+74))
	local ox,oy=vx+(vw-w*u)*.5,vy+(vh-h*u)*.5
	local p=Book.press(ox,oy,u)
	local pop=.075*math.max(0,1-k.menuAge/.16)
	local y=if small then 42 else 48
	hud.box(vx,vy,vw,vh,{.07,.03,.075,.53})
	Book.tab(p,k,w-206,"Make","#205957")
	Book.board(p,0,0,w,h,kraft)
	title(p,117,y)
	local cx=if small then 287 else 327
	p.text(k.name,cx-62,y-28,124,23,ink)
	Paper.hearts(k,ox+(cx-61)*u,oy+y*u,.8*u)
	local width=if small then 94 else 255
	slot(p,w-29-2*width,y,width,k.hat,"Hat",small)
	slot(p,w-20-width,y,width,k.pin,"Pin",small)
	shelves(p,k,if small then 82 else 94,if small then 74 else 94,pop)
	if small then card(p,k,20,426,536,239,true,pop)
	else card(p,k,574,94,397,424,false,pop) end
end

return M
