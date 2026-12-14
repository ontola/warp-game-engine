-- Thirty-unit cutouts for mod rewards. Keep the gilding and ink constant
-- while tinting each folded face with the mod's enamel colour.
local M = {}
local ink, cream, gold, brass = "#402631", "#fff4cf", "#ffbe34", "#bf642a"
local red, coral = "#da3244", "#ff7762"

local function tint(c, paper, amount)
	local function channel(i)
		local a,b=tonumber(c:sub(i,i+1),16),tonumber(paper:sub(i,i+1),16)
		return math.floor(a+(b-a)*amount+.5)
	end
	return string.format("#%02x%02x%02x",channel(2),channel(4),channel(6))
end

local function gleam(p,x,y,r)
	local w=r*.31
	p.cut(cream,{x,y-r,x+w,y-w,x+r,y,x+w,y+w,x,y+r,x-w,y+w,x-r,y,x-w,y-w})
end

local function pin(p,x,y)
	p.dot(gold,x,y,2.1,true)
	p.line(brass,x-1,y+.9,x+1,y-.9,.8)
	p.dot(cream,x-.9,y-.75,.56)
end

local function compass(p,c,t,light,dark)
	-- A ribbon, then two gold sunbursts, unfold from under the case.
	for _,s in {-1,1} do
		if t>=2 then
			p.cut(red,{2*s,7,8*s,4,12*s,13,8*s,12,6*s,13.8},true)
			p.line(coral,5*s,8,7.5*s,11.8,1.3)
		end
		if t==3 then
			p.cut(gold,{7*s,-5,14*s,-10,13*s,-4,9*s,-1,14*s,-3,13*s,1,8*s,4},true)
			p.line(cream,9*s,-5,12.5*s,-8,1.2)
		end
	end
	p.dot(gold,0,-10.7,3.55,true)
	p.dot(ink,0,-10.7,1.85)
	p.cut(brass,{-10,-3,-5,-8,4,-9,10,-4,11,5,6,11,-4,12,-10,7},true)
	p.dot(gold,0,1,10.6,true)
	p.dot(cream,-.5,.4,9.5)
	p.dot(dark,0,1,8.75,true)
	p.dot(c,0,1.65,7.95)
	p.cut(light,{-7,-.5,-5,-4,0,-6,5,-4,-1,-3})
	for _,s in {-1,1} do
		p.cut(cream,{-1,1+7.5*s,0,1+4.4*s,1,1+7.5*s})
		p.cut(cream,{7.5*s,0,4.4*s,1,7.5*s,2})
	end
	p.cut(ink,{-7.4,8.2,-2.2,-1.2,7.4,-6.5,2.2,3.2})
	p.cut(cream,{-6,6.9,-1.6,-.6,1.6,2.6})
	p.cut(red,{-1.6,-.6,6,-5,1.6,2.6})
	p.cut(coral,{-1.6,-.6,6,-5,0,1})
	pin(p,0,1)
	gleam(p,-7.7,-5.4,if t==3 then 4.5 else 2.8)
	if t==3 then gleam(p,10,5,3.2) end
end

local function feather(p,c,t,light,dark)
	p.cut(dark,{-8,8,-8,2,-6,-2,-5,1,-4,-5,2,-10,11,-13,10,-5,7,0,2,1,5,2,-1,6},true)
	p.cut(c,{-8,7,-8,2,-6,-2,-5,1,-4,-5,2,-10,11,-13,6,-5,1,0})
	p.cut(light,{-4,-1,-3,-5,2,-9,10,-12,2,-6})
	p.cut(c,{-4,5,1,1,5,2,0,5})
	p.cut(c,{2,0,9,-9,7,-2})
	p.line(gold,-12,13,-5,5,2,true)
	p.cut(cream,{-8,8,1,-4,9,-11,2,-3,-7,9})
	if t>=2 then
		p.cut(red,{-5,6,7,7,11,11,5,10,6,13,-6,9},true)
		p.dot(gold,-5,7,3.4,true)
		p.dot(brass,-4.8,7.2,2.3)
		gleam(p,-5,7,2)
	end
	if t==3 then
		p.cut(gold,{-8,6,-13,-3,-11,-10,-9,-5},true)
		p.cut(gold,{4,5,12,-2,11,3,7,5},true)
		gleam(p,7,-9,3.5)
	end
end

local function acorn(p,c,t,light,dark)
	p.line(brass,-1,-5,2,-13,2.8,true)
	if t>=2 then
		p.cut("#52965b",{2,-9,7,-13,13,-12,10,-8,6,-7},true)
		p.line("#cce686",3,-9,10,-11,1.2)
	end
	p.cut(dark,{-10,-1,9,-3,8,6,5,11,1,12,-1,13.8,-3,11,-7,9,-10,5},true)
	p.cut(c,{-10,-1,7,-2,6,6,2,10,-3,10,-8,7})
	p.cut(light,{-9,0,-5,1,-4,6,-7,5})
	p.cut(brass,{-11,0,-10,-5,-5,-9,3,-10,9,-7,11,-2,8,1,-5,3},true)
	p.cut(gold,{-11,-1,-9,-5,-5,-8,3,-9,8,-7,10,-4,5,-2,-6,1})
	for i=-1,1 do
		p.line(brass,i*5-2,-5-i,i*5,-3-i,1.6)
		p.line(cream,i*5,-3-i,i*5+2,-6-i,1.4)
	end
	if t==3 then
		p.cut(gold,{-2,-9,-8,-14,-13,-12,-10,-8,-7,-7},true)
		p.line(cream,-4,-9,-10,-11.5,1.3)
		pin(p,.4,1.5)
		gleam(p,9,1,3.8)
	end
end

local function heart(p,c,t,light,dark)
	if t>=2 then
		for _,s in {-1,1} do
			p.cut(cream,{8*s,-1,14*s,-4,13*s,1,11*s,3,14*s,3,11*s,6,5*s,6},true)
		end
	end
	p.cut(dark,{-11,-3,-9,-8,-5,-10,0,-6,5,-10,10,-8,11,-3,9,3,0,12,-9,3},true)
	p.cut(c,{-11,-3,-9,-8,-5,-10,0,-6,5,-10,10,-8,11,-3,7,1,-7,2})
	p.cut(c,{-7,1,7,0,0,12})
	p.cut(light,{-11,-3,-9,-8,-5,-10,0,-6,0,12,-7,2})
	p.line(cream,-8,-5,-5,-7.3,1.6)
	if t==3 then
		p.cut(gold,{-6,-13,-2,-10,0,-14,2,-10,6,-13,4,-6,-4,-6},true)
		pin(p,0,-7.4)
		gleam(p,4,0,3.8)
	end
end

local function bell(p,c,t,light,dark)
	p.dot(gold,0,-10.3,3.2,true)
	p.dot(ink,0,-10.3,1.65)
	p.dot(brass,0,10,3.8,true)
	p.dot(gold,-.7,9.4,3.1)
	p.cut(dark,{-11,6,-8,1,-7,-5,-3,-9,3,-9,7,-5,8,1,11,6,0,8},true)
	p.cut(c,{-10,5,-8,1,-7,-5,-3,-9,2,-8,4,-4,5,2,7,5})
	p.cut(light,{-7,3,-6,-4,-3,-7,-3,-2,-5,3})
	p.cut(brass,{-11,5,11,4,12,9,-12,10},true)
	p.line(gold,-11,6.3,11,5.6,2.5)
	if t>=2 then
		for _,s in {-1,1} do
			p.cut(red,{0,-8,8*s,-13,9*s,-7,6*s,-5},true)
			p.line(coral,3*s,-8,7*s,-10,1.6)
		end
		pin(p,0,-8)
	end
	if t==3 then
		for _,s in {-1,1} do p.line(gold,11*s,-2,13*s,-5,1.7,true) end
		gleam(p,1,0,4)
	end
end

local function moon(p,c,t,light,dark)
	-- Ink the inside of the crescent separately so the die-cut recess
	-- stays legible against a pale ticket.
	p.cut(ink,{-1,-13,-5,-7,-5,-2,0,3,5,4,12,1,5,6,-2,5,-7,-2,-7,-7})
	p.cut(dark,{-1,-13,-6,-7,-6,-2,-1,4,5,5,12,1,10,8,4,12,-4,12,-11,6,-13,-2,-9,-10},true)
	p.cut(c,{-1,-13,-6,-7,-6,-2,-1,4,5,5,12,1,8,7,3,10,-4,9,-10,4,-12,-4,-9,-10})
	p.cut(light,{-1,-13,-9,-9,-12,-4,-10,4,-8,5,-10,-3,-8,-8})
	p.dot(dark,-7,4,1.55)
	p.dot(dark,-4.7,6.2,.95)
	if t>=2 then
		p.dot(gold,5,-11.4,1.6,true)
		p.cut(gold,{5,-10,7,-6,11,-6,8,-3,9,1,5,-1,1,1,2,-3,-1,-6,3,-6},true)
		gleam(p,5,-4,2.7)
	end
	if t==3 then
		p.cut(gold,{-9,8,-3,10,4,10,10,7,8,11,2,13,-5,12},true)
		gleam(p,-10,-5,3.5)
		gleam(p,10,7,3.6)
	end
end

local designs={compass=compass, feather=feather, acorn=acorn, heart=heart, bell=bell, moon=moon}
function M.draw(p,icon,color,rank)
	designs[icon](p,color,rank,tint(color,cream,.46),tint(color,ink,.47))
end

return M
