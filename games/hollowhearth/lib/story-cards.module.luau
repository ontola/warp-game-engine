-- A speech card at the foot of the stage, and the same three portraits
-- thumbtacked into a Keeper's journal. All positions are viewport local.
local Items = require("lib/item-art")
local Mods = require("lib/mod-content")
local M = {}
local ink,edge,paper,milk,gold = "#402433","#824428","#ffe2a8","#fff1c8","#ffbe36"
local green,red = "#15614f","#a23731"
local colors = {
	bram = {"#226167","#61b7a0","#addeb1"},
	pip  = {"#9c3938","#ed7644","#ffb65c"},
	lumi = {"#5c408d","#9b76ce","#ccb7f6"},
	fox = {"#17577f","#37a9c5","#95e4db"},
	frog = {"#416636","#a8c345","#e4f19e"},
	rabbit = {"#983a55","#e67884","#ffcfba"},
	challenge = {"#743773","#bc74b1","#f5b5cf"},
	recipe = {"#226167","#61b7a0","#addeb1"},
	region = {"#77452b","#dd956a","#ffd58d"},
}

local function sheet(x0,y0,u)
	local p={}
	function p.cut(color,x,y,shape)
		local pts={}
		for i=1,#shape,2 do
			pts[i],pts[i+1]=x0+(x+shape[i])*u,y0+(y+shape[i+1])*u
		end
		hud.polygon(pts,color)
	end
	function p.dot(c,x,y,r) hud.circle(x0+x*u,y0+y*u,r*u,c) end
	function p.rock(x,y,angle)
		if angle then hud.tilt(x0+x*u,y0+y*u,angle) else hud.tilt() end
	end
	function p.text(str,x,y,w,size,c,align)
		local px=size*u
		px*=math.min(1,w*u/math.max(1,hud.measure(str,px)))
		hud.text(str,x0+x*u,y0+y*u+.6*(size*u-px),{width=w*u,size=px,color=c,align=align or "center"})
	end
	function p.art(id,tier,x,y,scale,angle)
		Items.draw(id,tier,x0+x*u,y0+y*u,scale*u,angle)
	end
	return p
end

local function board(p,w,h,color)
	local shape={0,10,16,1,w*.68,3,w-7,0,w,11,w-3,h-10,w-15,h,8,h-2,1,h-14}
	p.cut({.08,.02,.05,.48},6,15,shape)
	p.cut(ink,1,10,shape)
	p.cut("#b26237",0,7,shape)
	for x=16,w-19,15 do
		p.cut(edge,x,h-3,{-4,0,9,0,4,9,1,9})
		p.cut("#ffbc60",x+8,h-3,{-3,8,2,0,5,0,0,8})
	end
	p.cut("#ffc472",0,3,shape)
	p.cut(color,0,0,shape)
	p.cut("#ffe6a9",6,4,{0,4,10,0,w*.5,1,36,3})
	for i=1,38 do
		local x,y=10+(i*137.1)%(w-30),9+(i*67.3)%(h-20)
		p.cut({.44,.19,.09,.16},x,y,{0,0,5+i%5,-1,6,1,0,2})
	end
end

local function tape(p,x,y,a)
	p.rock(x,y,a)
	p.cut("#eab465",x,y+2,{-33,-8,29,-10,32,8,-30,10})
	p.cut("#ffe39b",x,y,{-34,-9,32,-10,29,-3,33,1,30,8,-32,9,-28,4,-33,1,-29,-3})
	p.cut("#fff4d3",x,y,{-28,-7,26,-8,23,-6,-26,-5})
	p.rock()
end

local function badge(p,x,y,w,h,color,title,size,tilt)
	p.rock(x+w/2,y+h/2,tilt)
	local shape={0,3,w-6,0,w,6,w-3,h-1,4,h}
	p.cut(ink,x+1,y+3,shape)
	p.cut(color,x,y,shape)
	p.text(title,x+7,y+h*.5-size*.62,w-14,size,milk)
	p.rock()
end

local function star(p,x,y,r,fill)
	local shape={}
	for i=0,9 do
		local a=i*.2*math.pi-1.6
		local d=if i%2==0 then r else .49*r
		table.insert(shape,d*math.cos(a))
		table.insert(shape,d*math.sin(a))
	end
	p.cut(ink,x,y+1.6,shape)
	p.cut(fill,x,y,shape)
end

-- Owned ranks are gilded. An unclaimed reward shows its prospective
-- rank on the label, leaving the corresponding star an empty cut.
local function ranks(p,x,y,owned,spacing,count)
	count=count or 3
	for i=1,count do
		local at=x+spacing*(i-(count+1)*.5)
		star(p,at,y,spacing*.52,if i<=owned then gold else "#a76c47")
		if i<=owned then p.dot(milk,at-2,y-3,1.8) end
	end
end

local function portrait(p,c,x,y,r)
	local dye=colors[c.face]
	local shape={}
	for i=0,27 do
		local a=i*math.pi/14
		local d=r*(if i%2==0 then 1 else .88)
		table.insert(shape,d*math.cos(a))
		table.insert(shape,d*math.sin(a))
	end
	p.cut(edge,x+1,y+4,shape)
	p.cut(dye[1],x,y,shape)
	p.dot(dye[2],x,y,r*.84)
	p.dot(dye[3],x-2,y-2,r*.76)
	p.art(c.picture or c.face,1,x,y-4,r*.052,-5)
	badge(p,x-r*.86,y+r*.53,r*1.72,r*.53,dye[1],c.name,r*.41,-4)
end

local function goal(p,c,x,y,w,size)
	local counted=c.target>1
	local pad=if counted then 74 else 0
	p.text(c.goal,x,y,w-pad,size,if c.ready or c.done then green else ink,"left")
	if counted then
		local have=math.clamp(c.count,0,c.target)
		p.text(`{have} / {c.target}`,x+w-70,y,70,size,if have==c.target then green else edge,"right")
		local length=(w-2)*have/c.target
		p.cut("#d39e62",x,y+size*1.36,{0,0,w,-1,w-2,3,2,4})
		if length>0 then p.cut(colors[c.face][1],x,y+size*1.36,{0,0,length,-1,length,4,1,5}) end
	end
end

-- A separate ticket can mount vertically beside a speech or lie flat
-- beneath it. The item illustration and rank always travel together.
local function reward(p,c,x,y,w,h,upright)
	if not c.item then return end
	local dye=colors[c.face]
	local shape={0,4,w-8,0,w,8,w-3,h-6,w-13,h,2,h-2}
	p.cut("#a45c34",x+1,y+4,shape)
	p.cut("#ffd080",x,y,shape)
	local r=if upright then 45 else h*.45
	local cx,cy=if upright then x+w*.5 else x+r+11,if upright then y+52 else y+h*.5
	p.dot(dye[1],cx,cy+2,r)
	p.dot(dye[2],cx,cy,r-2)
	p.art(c.item,c.rank,cx,cy,r*.053,8)
	star(p,cx+r*.79,cy-r*.62,r*.21,milk)
	local left=if upright then x+8 else cx+r+8
	local space=if upright then w-16 else x+w-left-8
	local row=if upright then y+97 else y+math.max(4,(h-86)*.5)
	local label=c.label.."  "..({"I","II","III"})[c.rank]
	local size=if upright then 22 else math.min(24,h*.32)
	p.text(label,left,row,space,size,ink)
	p.text(c.effect,left,row+size*1.23,space,size*.84,dye[1])
	local large=h>95
	ranks(p,left+space*.5,y+h-(if large then 19 else 14),c.owned or c.rank,if large then 24 else 20,c.maxRank)
end

local function button(p,k,key,label,x,y,color)
	p.dot(ink,x,y+2,15)
	p.dot(color,x,y,14)
	p.text(hud.key(k.id,key) or key,x-13,y-12,26,20,milk)
	p.text(label,x+20,y-13,78,21,ink,"left")
end

function M.talk(k,c,vx,vy,vw,vh)
	local narrow=vw/vh<1.36
	local h=if narrow then 242 else 207
	local u=math.min(vh*.385/(h+38),vw/(if narrow then 594 else 850))
	local w=math.min(vw/u-40,if narrow then 895 else 1230)
	local p=sheet(vx+(vw-w*u)*.5,vy+vh-(h+23)*u,u)
	local dye=colors[c.face]
	-- A folded lip points up into the set. Keep the two puppets exposed.
	p.cut(edge,w*.41,0,{-26,6,-13,-23,34,8})
	p.cut(milk,w*.41,0,{-25,7,-12,-19,26,5})
	board(p,w,h,milk)
	local r=if narrow then 52 else 81
	portrait(p,c,r+16,if narrow then 65 else 96,r)
	local x=2*r+29
	local span=w-x-(if narrow then 19 else 249)
	p.text(c.title,x,if narrow then 7 else 11,span,if narrow then 29 else 35,dye[1],"left")
	p.text(c.quote,x,if narrow then 46 else 59,span,if narrow then 21 else 25,ink,"left")
	local row=if narrow then 85 else 110
	p.cut("#dcb276",x,row-10,{0,0,span,-1,span-3,1,1,2})
	goal(p,c,x,row,span,if narrow then 21 else 23)
	local controls=if narrow then w-211 else x+15
	local cy=if narrow then 187 else 176
	if narrow then
		reward(p,c,16,137,w-248,91,false)
	else
		reward(p,c,w-231,11,214,181,true)
	end
	tape(p,w-24,8,29)
	if c.action then
		button(p,k,"A",c.action,controls,cy,green)
		controls+=112
	end
	button(p,k,"B","Close",controls,cy,red)
end

local function entry(p,c,y,w,h,narrow)
	local dye=colors[c.face]
	local shape={0,6,12,1,w*.71,3,w-9,1,w,10,w-3,h-5,w*.31,h,4,h-3}
	p.cut(edge,3,y+6,shape)
	p.cut(dye[1],0,y+3,shape)
	p.cut(paper,0,y,shape)
	local col=if narrow then 131 else 147
	p.cut(dye[2],2,y+2,{0,6,col-9,0,col,h*.45,col-6,h-6,3,h-6})
	p.cut(dye[3],4,y+2,{0,4,col-8,0,col-7,7,29,25})
	portrait(p,c,col*.5,y+h*.5-5,if narrow then 57 else 62)
	local x=col+17
	local segment=if narrow or not c.item then w-x-18 else w-x-325
	local size=if narrow then 29 else 33
	p.text(c.title,x,y+9,segment-126,size,dye[1],"left")
	local status=if c.done or c.ready then green else dye[1]
	badge(p,x+segment-114,y+13,114,31,status,c.stamp,21,3)
	goal(p,c,x,y+(if narrow then 49 else 57),segment,if narrow then 22 else 25)
	p.text(c.note,x,y+(if narrow then 86 else 104),segment,21,edge,"left")
	if narrow then
		reward(p,c,col+7,y+116,w-col-18,h-126,false)
	else
		reward(p,c,w-301,y+10,286,h-22,false)
	end
end

function M.journal(k,rows,vx,vy,vw,vh)
	hud.box(vx,vy,vw,vh,{.07,.03,.08,.78})
	local narrow=vw/vh<1.34
	local h=if narrow then 810 else 613
	local u=math.min(vh/(h+48),vw/(if narrow then 635 else 980))
	local w=math.min(vw/u-50,if narrow then 910 else 1270)
	local ox,oy=vx+(vw-w*u)*.5,vy+(vh-h*u)*.5-5*u
	local p=sheet(ox,oy,u)
	board(p,w,h,"#c57b43")
	local page=k.bookPage or 1
	local title=if page==1 then "JOURNAL" elseif Mods.pages==3 then "MODS" else `MODS  {page-1} / {Mods.pages-2}`
	badge(p,29,11,258,58,"#24565c",title,43,-2)
	star(p,45,19,14,gold)
	star(p,272,60,11,milk)
	tape(p,w-36,10,26)
	badge(p,w-242,17,197,40,ink,k.name,24,2)
	local step=(h-142)/3
	local row=sheet(ox+19*u,oy,u)
	for i,c in rows do
		local y=82+(i-1)*step
		entry(row,c,y,w-38,step-13,narrow)
		local x=if i%2==0 then w-40 else 42
		tape(p,x,y+4,if i%2==0 then 29 else -24)
	end
	p.cut(ink,23,h-52,{0,2,w-47,0,w-51,42,3,39})
	local flip="LB or RB   Map"
	if Mods.pages>2 then
		local prev=if page==1 then "Map" elseif page==2 then "Journal" else "Prev"
		local nextPage=if page==1 then "Mods" elseif page==Mods.pages-1 then "Map" else "Next"
		flip="LB  "..prev.."    /    RB  "..nextPage
	end
	p.text("Release RIGHT to close   /   "..flip,35,h-47,w-70,23,milk)
end

return M
