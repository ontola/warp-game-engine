-- Workbench stickers, cut on the same 30-unit sheet as the materials.
-- Fold highlights stay broad enough to read on a shared couch tray.
local M = {}
local ink, cream, gold = "#3c2935", "#fff2bf", "#ffba3a"
local red, umber, ochre = "#df4737", "#8d452d", "#e38c41"
local tiers = {
	{ "#97684a", "#ffe4a0", "#fffad8" },
	{ "#39465c", "#7488a3", "#d5e7ee" },
	{ "#13515a", "#16a993", "#8ff9ca" },
	{ "#702748", "#db4972", "#ffbb98" },
}

local function brad(p,x,y,r)
	p.dot(gold,x,y,r,true)
	p.dot(cream,x-r*.28,y-r*.31,r*.37)
	p.line("#a7572f",x-r*.36,y+r*.48,x+r*.55,y-r*.15,r*.27)
end

local function hook(p)
	-- The loose thread doubles back from the spool into a red bow.
	p.line(ink,-8,-7,4,-10,3.8)
	p.line(red,-8,-7,4,-10,2.1)
	p.cut(red,{-13,-10,-6,-12,-4,-4,-10,-2},true)
	p.line("#ffaf6a",-11,-6,-6,-9,1.3)
	p.line("#ffaf6a",-10,-4,-5,-7,1)
	p.cut(ochre,{-14,-11,-6,-14,-5,-11,-13,-8},true)
	p.cut(ochre,{-12,-2,-4,-5,-3,-2,-11,1},true)
	p.line(cream,-13,-10.7,-7,-13,.8)
	-- The three overlapping planes form a single curled piece of card.
	p.cut("#da722c",{-1,6,2,-9,7,-8,4,5,1,9},true)
	p.cut("#d96b21",{-9,8,-3,9,1,5,4,4,3,10,-2,14,-7,14,-11,11},true)
	p.cut(gold,{-12,10,-13,4,-8,1,-8,6,-6,10,-9,12},true)
	p.cut(gold,{2,-7,6,-7,4,5,0,9,-2,8})
	p.cut(gold,{-11,9,-6,10,-3,12,-9,12})
	p.cut(gold,{-7,10,-1,8,2,6,1,10,-4,12})
	p.cut(cream,{2,-6,4,-6,1,4,-1,6})
	p.cut(cream,{-12,5,-8,1,-10,6,-11,9})
	p.cut(red,{5,-10,13,-8,11,-5,14,-1,7,-3},true)
	p.cut("#ff9556",{6,-9,13,-8,11,-6})
	brad(p,4,-10,3.4)
end

local function wings(p)
	-- Mirror the feather cuts but keep the colder blue inks on the far side.
	for _,side in {-1,1} do
		local function cut(col,xy,rim)
			for i=1,#xy,2 do xy[i]*=side end
			p.cut(col,xy,rim)
		end
		local blue = if side<0 then "#176983" else "#285994"
		local aqua = if side<0 then "#46d5bf" else "#42bfdb"
		cut(blue,{0,5,5,-5,14,-11,14,-5,9,3,5,8,1,10},true)
		cut(aqua,{3,5,7,-4,14,-11,12,-4,7,2})
		cut(cream,{5,-5,14,-11,12,-8,6,-3})
		cut(blue,{1,6,8,1,14,-3,13,2,9,6,3,9},true)
		cut(aqua,{3,6,13,-2,11,2,6,6})
		cut(cream,{2,7,11,5,8,9,3,10},true)
		cut(gold,{.4,6,3,-2,6,-5,7,-2,4,4,2,8},true)
		p.dot(cream,5*side,-1.7,1.05)
	end
	p.cut(red,{-3,5,0,3,3,5,2,11,0,13,-2,11},true)
	brad(p,0,6.6,2.65)
end

local function pick(p,t)
	p.cut(umber,{-13,10,3,-8,7,-5,-8,14,-12,13},true)
	p.line(ochre,-11,10,3,-5,1.8)
	p.line(red,-9,6,-5,10,3.2)
	p.line(cream,-8,5,-4,9,1)
	p.cut(t[1],{-11,-9,-5,-14,2,-14,8,-10,7,-5,1,-7,-5,-8},true)
	p.cut(t[1],{5,-11,11,-7,14,0,13,6,5,-3,2,-7},true)
	p.cut(t[2],{-11,-9,-5,-13,3,-13,8,-9,4,-7,0,-9})
	p.cut(t[2],{4,-7,7,-10,11,-6,13,4})
	p.cut(t[3],{-11,-9,-5,-13,3,-13,0,-11})
	p.cut(t[3],{9,-8,13,-2,13,4})
	brad(p,4.4,-7,2)
end

local function blade(p,t)
	-- The crest on the grip repeats the colour of the folded leaf.
	p.line(ink,-12,12,-4,4,6)
	p.line(umber,-12,12,-4,4,4)
	p.cut(t[1],{-8,2,-1,-7,13,-14,11,-3,1,8},true)
	p.cut(t[2],{-6,3,-1,-6,13,-14,2,0,-2,6})
	p.cut(t[3],{-5,1,-1,-6,13,-14,2,-5})
	p.cut(cream,{1,4,11,-9,9,-3})
	p.cut(ochre,{-12,0,-9,-2,2,9,0,12,-6,8},true)
	p.line(gold,-10,-1,1,10,2)
	p.dot(t[2],-5,5,2.6,true)
	p.dot(t[3],-5.6,4.3,.99)
	p.dot(gold,-12,12,1.75,true)
end

local function idol(p)
	p.cut("#559036",{-1,-5,-9,-6,-12,-12,-4,-11,0,-8},true)
	p.cut("#8ac944",{-2,-5,0,-11,8,-14,7,-8,3,-4},true)
	p.line(cream,0,-6,6,-12,1)
	p.cut(umber,{-7,-2,-10,2,-13,0,-11,6,-8,7,-4,5},true)
	p.cut(umber,{5,2,10,-3,12,-7,13,0,7,6},true)
	p.cut(ochre,{-8,-4,0,-7,7,-4,6,5,3,9,-3,10,-7,5},true)
	p.cut(umber,{-6,4,4,2,6,5,2,8,-4,8})
	p.cut(umber,{3,3,7,-3,6,5})
	p.cut(ochre,{-5,6,-1,8,-5,13,-10,14},true)
	p.cut(ochre,{0,8,5,6,9,13,5,13},true)
	for _,x in {-3.6,2.6} do
		p.dot(ink,x,-.3,2.45)
		p.dot("#a9f568",x-.3,-.6,1.25)
	end
	p.cut(cream,{-2,3,1,3,-.5,5})
end

local function poultice(p)
	p.cut("#55994b",{2,-3,6,-10,13,-11,10,-5,5,-2},true)
	p.line("#c5db4d",4,-4,11,-10,1)
	p.cut(umber,{-5,-13,4,-13,3,-7,-4,-7},true)
	p.line(ochre,-4,-12,3,-12,1.4)
	p.cut("#9ddfc5",{-4,-9,4,-9,5,-5,-4,-5},true)
	p.cut("#23876a",{-10,1,-4,-6,4,-6,10,0,10,8,5,13,-6,13,-10,8},true)
	p.cut("#7bd34d",{-10,1,-4,-6,4,-6,8,-2,6,6,-2,10,-9,7})
	p.cut("#b9f465",{-9,0,-4,-5,3,-5,6,-2,-2,2})
	p.line(red,-6,-6,6,-7,2.8)
	p.line("#ffad6e",-5,-7,3,-7.7,.83)
	p.dot(cream,-6,-1,1.23)
	p.dot("#216b4f",0,4.9,5.75)
	p.line(cream,-4,5,4,5,3)
	p.line(cream,0,1,0,9,3)
end

function M.draw(p,id,tier)
	if id=="hasHook" then hook(p)
	elseif id=="wings" then wings(p)
	elseif id=="pick" then pick(p,tiers[tier] or tiers[1])
	elseif id=="blade" then blade(p,tiers[tier] or tiers[1])
	elseif id==100 then idol(p)
	elseif id==101 then poultice(p) end
end

return M
