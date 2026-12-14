-- Tiny companion portraits for the workbench's 30-unit die cuts. The
-- additions at each rank reach past the old silhouette, even in a tray.
local M = {}
local ink, cream, gold = "#402631", "#fff3c9", "#ffba32"
local teal, mint, red = "#157980", "#66debf", "#e33e39"
local lilac, plum = "#ba91ee", "#635190"

local function glint(p,x,y,r)
	local w=r*.31
	p.cut(cream,{x,y-r, x+w,y-w, x+r,y, x+w,y+w,
		x,y+r, x-w,y+w, x-r,y, x-w,y-w})
end

local function mitt(p,t)
	-- A single soft cap gives way to folded knuckle pads.
	local russet, tangerine = "#b44927", "#f8872b"
	if t==1 then
		p.cut(tangerine,{-6,-2,-4,-10,0,-13,6,-12,10,-8,8,2},true)
		p.cut("#ffbe58",{-5,-5,-3,-10,1,-12,5,-11,0,-9})
	else
		local count=if t==2 then 2 else 3
		local width=if t==2 then 7 else 5
		for i=1,count do
			local x=-7+(i-1)*width
			local y=if i==2 then -14 else -11
			p.cut(tangerine,{x,-2,x+2,y+2,x+4,y,x+width+1,y+1,x+width+2,y+4,x+width,0},true)
			p.line(if t==3 then gold else "#ffbd56",x+2.2,y+4,x+width+.6,y+5,2.4)
		end
	end
	p.cut(russet,{-7,-6,9,-3,8,4,4,10,-6,8,-9,4},true)
	p.cut(tangerine,{-7,-7,9,-4,4,4,-3,6,-8,1})
	p.cut(tangerine,{-13,-4,-10,-6,-5,-2,-3,5,-7,6,-12,1},true)
	p.line("#ffcf72",-12,-3,-9,1,1.7)
	if t==2 then
		p.cut("#ffd882",{-2,-4,6,-2,3,3,-3,1},true)
	elseif t==3 then
		p.cut(gold,{-5,-4,2,-6,8,-1,4,5,-2,4},true)
		p.dot(russet,1.4,-.4,3.8)
		glint(p,1.4,-.4,3.4)
	end
	p.cut(teal,{-10,5,6,8,5,14,-11,11},true)
	p.line(mint,-9,6.3,5,9,1.6)
	for i=0,t-1 do p.dot(gold,2.5-i*4,11-i*.8,1.05) end
end

local function boot(p,t)
	-- A single folded heel tab opens into a three-feather courier wing.
	local sole=if t==3 then gold else "#964738"
	p.cut(sole,{-10,6,12,5,14,9,10,12,-9,13},true)
	p.cut("#ad2f3c",{-9,-9,2,-9,4,1,8,7,3,10,-10,9},true)
	p.cut(red,{-8,-9,1,-7,2,2,-7,6})
	p.cut(red,{-6,4,2,-2,11,0,14,4,13,8,-2,9},true)
	p.cut("#ff8052",{3,0,10,1,12,3,5,3})
	p.cut(sole,{-11,-11,2,-13,4,-8,-10,-6},true)
	p.line(cream,-9,-10,2,-11.6,1.5)
	for i=0,1 do p.line(cream,-2+i,-4+3*i,2+i,-5+3*i,1.6) end
	if t>=2 then
		p.cut(if t==3 then gold else mint,{-5,4,-12,6,-14,2,-6,0},true)
	end
	p.cut(cream,{-4,4,-12,-1,-14,-6,-5,-3,-2,1},true)
	if t==3 then
		p.cut(gold,{-3,1,-10,-6,-9,-13,-3,-8,-1,-2},true)
		p.line(cream,-8,-10,-4,-4,1.7)
		glint(p,9,-8,3.7)
	end
	p.dot(gold,-4,2,2.2,true)
	p.dot(cream,-4.7,1.3,.8)
end

local function lantern(p,t)
	-- Papery moth wings spread around the same little amber light.
	p.dot(teal,0,-10,4,true)
	p.dot(ink,0,-10,2.2)
	for _,s in {-1,1} do
		if t==3 then
			p.cut(teal,{5*s,0,11*s,2,14*s,8,10*s,11,5*s,6},true)
			p.dot(mint,10*s,6.5,1.7)
			p.line(plum,3*s,-7,9*s,-13,1.4,true)
			p.dot(gold,9*s,-13,1.4,true)
		end
		local w=if t==1 then 10 elseif t==2 then 13 else 14
		local h=if t==1 then 3 elseif t==2 then 7 else 9
		p.cut(plum,{4*s,-1, w*s,-h, (w-1)*s,1, 7*s,5, 4*s,5},true)
		p.cut(lilac,{5*s,1,w*s,-h,(w-2)*s,-.5,6*s,3})
		if t>=2 then p.dot(cream,(w-3)*s,-2,1.25) end
	end
	p.cut(teal,{-7,-5,7,-5,6,8,0,12,-6,8},true)
	p.cut("#e96a26",{-5,-4,5,-4,4,7,0,10,-4,7},true)
	p.cut(gold,{-5,-4,4,-4,4,2,0,8,-4,6})
	p.cut(lilac,{-8,-4,-4,-9,4,-9,8,-4,1,-3},true)
	p.line(mint,-4,-8,4,-8,1.5)
	glint(p,0,2,if t==3 then 4.7 else 3.4)
	p.cut(teal,{-6,8,6,8,5,11,-5,11},true)
	if t>=2 then p.dot(gold,0,12,1.8,true) end
end

local function mail(p)
	p.cut("#ecd5a1",{-14,-9,13,-10,14,9,-13,10},true)
	p.cut("#fffdf1",{-13,9,-1,-2,14,8})
	p.line("#b88a6b",-13,9,-2,-1,1)
	p.line("#b88a6b",13,8,2,0,1)
	p.cut(cream,{-14,-9,13,-10,1,2,-2,2},true)
	p.cut("#fffdf1",{-13,-9,12,-10,-2,-2})
	p.dot("#a62a35",0,2,4.7,true)
	p.dot(red,-.5,1.3,4)
	glint(p,-.6,1.4,2.5)
end

function M.draw(p,id,tier)
	if id=="mitt" then mitt(p,tier or 1)
	elseif id=="boot" then boot(p,tier or 1)
	elseif id=="lantern" then lantern(p,tier or 1)
	elseif id=="mail" then mail(p) end
end

return M
