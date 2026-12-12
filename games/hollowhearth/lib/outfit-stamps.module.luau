-- Folded hats and enamel pins in the workbench's 30-unit die-cut space.
-- Use the rank on the hat itself even on tickets that omit the upgrade tier.
local M = {}
local ink, cream, brass, gold, lemon = "#402631", "#fff6d8", "#bd5a27", "#ffc337", "#fff184"
local red, scarlet, garnet = "#dc3241", "#ff7350", "#98223e"
local ice, sky = "#cdfafa", "#69bbd7"
local teal, jade, mint = "#14b7a9", "#12616c", "#79f4cf"

local function shine(p,x,y,r)
	local w=r*.31
	p.cut(cream,{x,y-r,x+w,y-w,x+r,y,x+w,y+w,x,y+r,x-w,y+w,x-r,y,x-w,y-w})
end

local function stud(p,x,y,r)
	local w=r*.46
	p.dot(gold,x,y,r,true)
	p.line(brass,x-w,y+w,x+w,y-w,w)
	p.dot(cream,x-w,y-w,w*.69)
end

local function crown(p,y)
	p.cut(gold,{-7,y-6,-3,y-3,0,y-8,3,y-3,7,y-6,5,y+1,-5,y+1},true)
	p.cut(lemon,{-7,y-6,-3,y-3,0,y-8,-1,y,-5,y})
	p.line(brass,-5,y,5,y,1.3)
	p.cut(red,{0,y-5,1.8,y-3,0,y-1,-1.8,y-3},true)
end

local function lion(p,t)
	-- A red ruff unfolds under the cheek guards. The final mask gets a crown.
	local w=if t==1 then 11 else 13.5
	p.cut(garnet,{-w,0,-8,-7,0,-10,8,-7,w,0,w-2,7,5,11,0,13,-6,11,2-w,7},true)
	for _,s in {-1,1} do
		p.cut(red,{0,-9,6*s,-10,10*s,-7,w*s,-3,(w-2)*s,4,6*s,9,0,11},true)
		if t>=2 then
			p.cut(red,{7*s,-4,13*s,-1,14*s,4,11*s,4,12*s,9,8*s,8,7*s,12,2*s,11,4*s,5},true)
			p.cut(scarlet,{8*s,-2,13*s,0,14*s,4,11*s,2,12*s,9,7*s,5})
		end
		p.dot(gold,7.5*s,-5.7,3.8,true)
		p.dot(garnet,7.5*s,-5.5,2.4)
	end
	p.cut(scarlet,{-8,-4,-5,-9,-1,-11,5,-10,8,-5,1,-1},true)
	p.cut(red,{-7,-3,-2,-9,3,-10,7,-5,0,0})
	p.cut(brass,{-9,-1,-6,-5,0,-7,6,-5,9,-1,7,7,0,11,-7,7},true)
	p.cut(gold,{-9,-1,-6,-5,0,-7,6,-5,8,0,4,5,0,8,-6,5})
	p.cut(lemon,{-9,-1,-6,-5,0,-7,0,-4,-4,-1})
	for _,s in {-1,1} do
		p.cut(ink,{.9*s,1,7.5*s,-1.7,7*s,2,4.7*s,3.4,1*s,3})
		p.cut(cream,{2*s,2,5.7*s,.7,5*s,2.2})
		p.cut(lemon,{1*s,2.5,3*s,4,7*s,3,6*s,7,3*s,8,0,6})
		if t>=2 then p.cut(cream,{3.4*s,6,6*s,5.6,4*s,10},true) end
	end
	p.cut(ink,{-2.8,4,0,3.5,2.8,4,0,6.6})
	p.line(ink,0,6,0,8.5,1.2)
	if t==3 then
		crown(p,-5.8)
		shine(p,6,-8,3)
	else
		stud(p,0,-5,1.9)
	end
end

local function swift(p,t)
	-- A folded cap with a sweeping plume and a wing on its clasp.
	p.cut(jade,{-13,4,-8,-1,-4,-7,2,-9,7,-6,10,3,5,7,-6,8},true)
	p.cut(teal,{-12,3,-4,-7,2,-9,6,-5,8,1,2,-1,-4,3})
	p.cut(mint,{-4,-7,2,-9,5,-6,2,-6,-2,-2})
	p.cut(jade,{-12,2,-4,4,9,-1,13,6,4,10,-8,11,-12,8},true)
	p.cut(teal,{-12,2,-4,4,9,-1,13,6,4,8,-8,9})
	p.cut(gold,{-11,4,-4,5,9,.5,10,2.6,-4,7,-10,6})
	p.cut(mint,{2,7,13,3,14,7,10,9,3,10},true)
	p.cut(teal,{2,8,14,7,10,9,3,10})
	if t>=2 then
		p.cut(sky,{-6,3,-12,-1,-14,-8,-9,-6,-5,-2,-4,2},true)
		p.cut(ice,{-6,3,-12,-1,-14,-8,-10,-3})
		p.cut(red,{-6,4,-3,8,-5,13,-8,11,-12,13,-10,7},true)
		p.line(scarlet,-7,7,-9,11,1.7)
	end
	local h=if t==1 then -10 else -14
	p.cut(sky,{-6,4,-10,-1,-10,-5,-8,-4,-10,h+4,-10,h,-5,h+2,-2,h+6,-2,-2},true)
	p.cut(cream,{-6,4,-10,-1,-10,-5,-8,-4,-10,h+4,-10,h,-5,h+2,-3,h+6})
	p.cut(ice,{-6,1,-8,h+3,-5,h+5,-3,-3})
	p.line(jade,-5,4,-7.7,h+5,1)
	if t==3 then
		p.cut(gold,{-6,4,1,-1,6,-1,4,2,1,3,4,3,2,6,-5,8},true)
		p.cut(lemon,{-6,4,1,-1,6,-1,2,1})
		shine(p,4,-1,3.6)
	end
	stud(p,-5.6,4,2.45)
end

local function crystal(p,x,y,w,h)
	p.cut("#ff318f",{x,y-h,x+w,y,x,y+h,x-w,y},true)
	p.cut("#ff92df",{x,y-h,x,y+h,x-w,y})
	p.cut("#fff0fc",{x,y-h,x-w*.4,y,x-w,y})
	p.cut("#a82f98",{x+w,y,x,y+h,x+w*.24,y+h*.24})
end

local function prism(p,t)
	local plum, violet, lilac="#493074","#7942c8","#c2a6ff"
	for _,s in {-1,1} do
		p.cut(violet,{0,5,6*s,-1,13*s,-6,12*s,4,8*s,9,0,11},true)
		p.cut(lilac,{7*s,2,13*s,-6,10*s,3})
		if t>=2 then
			p.cut(plum,{1*s,4,3*s,-4,8*s,-11,10*s,-3,8*s,4},true)
			crystal(p,7*s,-3,2.55,5.4)
		end
		if t==3 then
			p.line(gold,9*s,-5,11*s,-11,1.6,true)
			p.cut(gold,{11*s,-14,12*s,-12,14*s,-11.5,12*s,-10,11*s,-7,10*s,-10,8*s,-11,10*s,-12},true)
			p.dot(cream,11*s,-11,1)
		end
	end
	p.cut(violet,{-12,1,0,4,12,1,10,8,0,13,-10,8},true)
	p.cut(plum,{-11,5,0,8,11,5,10,8,0,13,-10,8})
	for _,s in {-1,1} do
		p.line(gold,0,10,10.5*s,5.6,1.8)
		p.dot(cream,8.6*s,3.7,1)
	end
	local h=if t==1 then 7 elseif t==2 then 8.5 else 10
	p.cut(gold,{0,6-2*h,6.6,6-h,0,11,-6.6,6-h},true)
	crystal(p,0,7-h,5,h)
	shine(p,-2,4-h,if t==3 then 3.8 else 2.4)
	if t==3 then shine(p,6,7,3.2) end
end

local function hive(p,t)
	local honey, toffee="#ffcb2b","#ee8425"
	for _,s in {-1,1} do
		if t>=2 then
			p.cut(sky,{8*s,4,8*s,-2,11*s,-6,14*s,-5,14*s,-1,12*s,3},true)
			p.cut(ice,{8*s,3,8*s,-2,11*s,-6,14*s,-5,13*s,-2})
			if t==3 then
				p.cut(ice,{8*s,4,12*s,1,14*s,3,13*s,6,8*s,7},true)
			end
		end
		p.line(ink,4*s,-4,9.5*s,-11,1.8)
		p.dot(honey,9.5*s,-11.5,2,true)
		p.dot(cream,9.5*s-.65,-12,.75)
		p.cut(toffee,{5*s,4,10*s,2,10*s,10,8*s,12,5*s,11},true)
	end
	p.cut(toffee,{-10,2,-8,-4,-4,-7,3,-8,8,-4,10,2,10,6,2,8,-10,6},true)
	p.cut(honey,{-10,2,-8,-4,-4,-7,3,-8,8,-4,9,2,6,5,-6,6})
	p.cut(lemon,{-8,-3,-4,-7,1,-7,-3,-4,-8,2})
	p.cut(ink,{-9.5,0,-8,-3.6,-1,-5,8,-3.7,9.5,0,0,-1.7})
	p.cut(ink,{-10,2,0,1.2,10,2,10,5,0,4,-10,5})
	p.cut(honey,{-11,5,0,4,11,5,11,8,0,7,-11,8},true)
	p.line(lemon,-9,6,1,5.3,1.2)
	for _,s in {-1,1} do stud(p,8*s,8,1.65) end
	if t>=2 then
		p.cut(brass,{-4,4,-2,1,2,1,4,4,2,8,-2,8},true)
		p.cut(gold,{-4,4,-2,1,2,1,4,4,2,6,-2,6})
		shine(p,0,4,2.6)
	end
	if t==3 then crown(p,-6) end
end

local function spring(p)
	-- The wire loops behind the toe and pops forward under the heel.
	for i=0,1 do
		local y=5+i*4
		p.line("#5086ac",4,y,-6,y+2,1.6,true)
	end
	for i=0,1 do
		local y=3+i*4
		p.line(ice,-6,y,4,y+2,1.6,true)
	end
	p.cut(brass,{-7,10,6,9,8,12,-9,13},true)
	p.line(gold,-7,11,6,10.4,1.5)
	p.cut(garnet,{-10,-8,0,-10,2,-5,9,-5,12,-2,12,2,-10,3},true)
	p.cut("#eb276e",{-10,-8,0,-10,2,-5,9,-5,12,-2,11,0,-10,1})
	p.cut("#ff7799",{-8,-7,0,-8,-2,-2,-8,0})
	p.cut("#ff8098",{4,-5,9,-5,12,-2,5,-2})
	p.cut(gold,{-12,-12,1,-13,2,-9,-11,-7},true)
	p.line(lemon,-11,-11,0,-12,1.6)
	for i=0,1 do p.line(cream,-3+i,-5+i*2.7,.5+i,-6+i*2.7,1.4) end
	p.line(gold,-10,2,12,1,1.5)
	stud(p,-7,-2.4,1.9)
	shine(p,9,-8,3.8)
end

local function spool(p)
	for _,s in {-1,1} do
		p.cut(sky,{5*s,2,7*s,-7,14*s,-11,14*s,-6,12*s,-4,14*s,-4,13*s,0,10*s,2},true)
		p.cut(cream,{6*s,1,7*s,-7,14*s,-11,13*s,-7})
		p.cut(ice,{7*s,1,14*s,-4,13*s,-1})
	end
	p.cut(teal,{-7,7,-1,8,6,10,12,6,13,9,6,13,0,12,-7,10},true)
	p.line(mint,6,11,12,7.5,1.3)
	p.dot(jade,0,1,9.25,true)
	p.dot(teal,-.4,.4,8.35)
	-- Three crossed bundles leave the darker paper between the strands.
	for i=0,2 do
		p.line(jade,1+i*3,-7+i*2,-8+i*2,1+i*3,2.8)
		p.line(mint,1+i*3,-7+i*2,-8+i*2,1+i*3,1.65)
	end
	p.cut(jade,{-8,-4,-3,-7,4,-3,9,0,8,5,4,9,-4,3},true)
	for i=0,2 do
		p.line(if i==1 then mint else teal,-3-i*2.7,-6+i*2.4,8-i*1.6,1+i*3,2)
	end
	shine(p,-3,-4,3.2)
end

local function bud(p)
	local green, lime, pine="#63c64c","#caf66f","#177859"
	p.line(pine,0,-2,1,-7,2.3,true)
	p.cut(pine,{0,-6,-5,-12,-12,-12,-10,-7,-6,-5},true)
	p.cut(green,{0,-6,-5,-12,-12,-12,-7,-9})
	p.line(lime,-8,-11,-4,-9,1.4)
	p.cut(green,{0,-6,2,-11,7,-14,13,-13,10,-8,6,-6},true)
	p.cut(lime,{0,-6,2,-11,7,-14,13,-13,6,-10})
	p.line(pine,0,-6,8,-11,1.1)
	p.cut(garnet,{-11,0,-9,-4,-5,-5,0,-2,5,-5,9,-4,11,0,9,5,0,13,-9,5},true)
	p.cut(red,{-11,0,-9,-4,-5,-5,0,-2,5,-5,9,-4,10,0,5,6,0,11,-7,6})
	p.cut(scarlet,{-11,0,-9,-4,-5,-5,0,-2,0,11,-8,5})
	p.line(cream,-9,0,-6,-3,1.7)
	shine(p,4.5,1.5,3.3)
end

local function shell(p)
	local navy, blue, cornflower="#263888","#335cea","#709dff"
	for _,s in {-1,1} do
		p.cut(blue,{0,10,7*s,-4,12*s,-4,14*s,0,12*s,6,6*s,9},true)
		p.cut(cornflower,{0,10,12*s,-4,14*s,0})
		p.cut(navy,{0,9,1*s,-8,6*s,-10,10*s,-8,11*s,-3,6*s,5},true)
		p.cut(blue,{0,9,1*s,-8,6*s,-10,10*s,-8})
		p.cut(sky,{0,9,1*s,-8,6*s,-10})
	end
	p.cut(blue,{-2,7,-5,-8,-3,-12,1,-13,4,-11,5,-7,2,7},true)
	p.cut(cornflower,{-2,7,-5,-8,-3,-12,1,-13,0,7})
	p.line(ice,-2,1,-3,-9,1.5)
	p.cut(navy,{-11,5,-5,3,7,3,11,5,6,11,-5,11},true)
	p.dot("#ad90e8",0,3,5.75,true)
	p.dot("#ffdbed",-.7,2.25,4.9)
	p.dot(cream,-1.7,1.5,3.7)
	p.cut(blue,{-11,5,-1,9,11,5,7,10,1,13,-6,11},true)
	for _,s in {-1,1} do p.line(cornflower,1*s,10,8*s,7.8,1.6) end
	stud(p,0,10.5,1.8)
	shine(p,4,-2,3.6)
end

local function comet(p)
	local fire="#ff7921"
	p.cut(red,{-12,1,-3,-10,-3,-6,5,-12,13,-13,10,-4,3,3,10,1,1,11,-8,11},true)
	p.cut(fire,{-11,2,1,-6,0,-3,11,-11,5,-1,1,1,5,2,-6,11})
	p.cut(lemon,{-7,1,8,-8,2,0,0,5,-6,8})
	p.dot(garnet,-5,5,8,true)
	p.dot(fire,-4.6,4.5,7.3)
	p.cut(gold,{-11,4,-8,-2,-4,-3,1,-1,2,4,0,8,-5,10,-8,8})
	p.cut(lemon,{-10,3,-8,-2,-4,-3,1,-1,-5,2,-8,6})
	p.dot(fire,-2,6,2.1)
	p.dot(fire,-7,7,1.2)
	shine(p,-6,1,4.1)
	shine(p,10,8,3.6)
end

local function clock(p)
	for _,s in {-1,1} do
		p.line(brass,8*s,-10,8*s,10,2.6,true)
		p.line(gold,8*s-.5,-9,8*s-.5,8,1.2)
	end
	p.cut(jade,{-7,-9,7,-9,6,-4,1,0,6,4,7,10,-7,10,-6,4,-1,0,-6,-4},true)
	for _,s in {-1,1} do
		p.cut(ice,{-6,9*s,6,9*s,5,4*s,0,0,-5,4*s})
		p.cut(sky,{3,9*s,6,9*s,5,4*s,0,0,3,5*s})
		p.cut(brass,{-11,9*s,-9,12*s,8,13*s,11,9*s,10,8*s,-10,8*s},true)
		p.line(gold,-10,9.5*s,10,9.6*s,2.2)
		p.line(lemon,-8,9*s,2,9*s,1.2)
	end
	p.cut("#2574df",{-5,-5,5,-5,0,0})
	p.cut("#2574df",{-6,8,0,3,6,8})
	p.line("#20ccff",0,-2,0,5,1.4)
	p.cut("#20ccff",{-6,8,0,3,1,6})
	p.line(cream,-4,-5,0,-5,1.3)
	shine(p,4,2,3)
end

local hats = {lion=lion,swift=swift,prism=prism,hive=hive}
local pins = {spring=spring,spool=spool,bud=bud,shell=shell,comet=comet,clock=clock}

function M.draw(p,id,tier)
	local pin=pins[id]
	if pin then pin(p) return end
	local hat=hats[id:sub(1,-2)]
	if hat then hat(p,tonumber(id:sub(-1)) or tier or 1) end
end

return M
