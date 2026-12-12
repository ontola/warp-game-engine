-- Tiny gouache cutouts for the inventory and the craft book.
-- The crest fills most of the card. Only the wrapped twig is shared.
local M = {}
local ink, cream, honey, bark = "#422d3a", "#fff2c6", "#f7b939", "#975536"
local wrap = {
	[110]="#c261c9", [111]="#f85758", [112]="#f75a27", [113]="#23ae80", [114]="#2a98cf",
	[121]="#98bd3d", [122]="#808af2", [123]="#e05a39", [124]="#a16fdb",
	[125]="#699532", [126]="#3da8b9", [127]="#c63f40", [128]="#4172a8",
}

local function twig(p, color)
	p.cut(bark, {-14,11, 1,-4, 5,-1, -11,14, -14,13}, true)
	p.line("#e4a462",-12,11,1,-2,1.3)
	p.line(color,-11,6,-6,11,3.8,true)
	p.line(cream,-11,5,-8,8,1)
	p.line(honey,-4,-1,1,4,3.3,true)
end

local function star(p,x,y,r,color)
	p.cut(color,{x-r,y, x-.26*r,y-.26*r, x,y-r, x+.26*r,y-.26*r,
		x+r,y, x+.26*r,y+.26*r, x,y+r, x-.26*r,y+.26*r})
end

function M.draw(p,id)
	local cut,line,dot = p.cut,p.line,p.dot
	if wrap[id] then twig(p,wrap[id]) end
	if id==110 then -- Spark, a cut-glass sun with one long ray
		cut("#f99c1b",{-5,-5, 1,-8, 3,-15, 7,-9, 14,-10, 11,-4, 14,2,
			7,1, 3,6, 1,0},true)
		cut("#ffe551",{-5,-5, 1,-8, 3,-15, 7,-9, 14,-10, 5,-4})
		star(p,5,-5,6,cream)
		dot("#e2a72c",-7,-11,1.5,true)
		star(p,10,7,3,"#f69132")
	elseif id==111 then -- Bomb, an inky plum with a comic flare
		cut("#ee4858",{6,-9, 7,-14, 10,-12, 14,-14, 13,-10, 15,-7, 9,-7},true)
		star(p,11,-10,3,"#ffdf55")
		dot("#392c53",4,-4,8.5,true)
		cut("#685786",{-4,-5, -2,-10, 3,-12, 8,-11, 4,-6, 0,-3})
		cut("#9b87cf",{1,-10, 5,-11, 2,-7, -2,-6})
		dot(cream,0,-8,1.5)
		star(p,6,-2,3.5,"#f6796c")
	elseif id==112 then -- Fire, three nested tongues of tissue
		cut("#c93529",{-4,-4, -2,-11, 5,-4, 5,2, 0,2},true)
		cut("#e04721",{1,0, 3,-7, 7,-15, 11,-6, 9,1, 4,3},true)
		cut("#dc371b",{5,2, 7,-4, 14,-10, 12,-1, 7,3},true)
		cut("#ff7820",{-2,-6, 12,-6, 9,0, 3,3})
		cut("#ff9822",{1,0, 7,-11, 9,-3, 5,2})
		cut("#ffd741",{0,-3, 6,-6, 8,-2, 6,2, 2,2})
		cut(cream,{2,0, 5,-3, 5,2})
		cut("#ffab28",{11,4, 15,0, 14,4, 12,6},true)
	elseif id==113 then -- Burrowing, a striped, mint-green auger crystal
		cut("#158971",{-4,-4, 2,-10, 14,-14, 10,-2, 4,4, 0,3},true)
		cut("#68e2ac",{-4,-4, 2,-10, 14,-14, 1,0})
		cut("#fff2ac",{5,-10, 13,-13, 6,-8})
		line("#365456",2,-9,9,-2,2.4)
		line("#365456",-2,-5,5,2,2.7)
		line("#c9f49c",-3,-4,2,1,1.2)
		cut("#9c663c",{8,7, 11,3, 14,6, 11,9},true)
	elseif id==114 then -- Tide, a bright blue teardrop
		cut("#1b68bc",{-3,-4, 0,-9, 9,-14, 9,-10, 13,-4, 12,1, 7,5, 1,4},true)
		cut("#1fc4ef",{-3,-4, 0,-9, 9,-14, 5,-6, 7,-1, 4,3, 0,2})
		cut("#b3f6f1",{-1,-5, 1,-8, 6,-11, 2,-5, 0,-2})
		dot(cream,2,0,1.2)
		dot("#44cdec",12,8,2.1,true)
		dot(cream,11.5,7.5,.9)
	elseif id==115 then -- Flintlock, a navy and copper stage prop
		cut(bark,{-14,10, -10,1, -4,-3, 0,1, -5,7, -8,14},true)
		cut("#25476c",{-9,0, -7,-5, 12,-12, 14,-5, -2,2},true)
		line("#72b8c5",-6,-4,12,-10,2.4)
		line(honey,10,-11,13,-4,3.4,true)
		dot("#b95237",-6,1,4.2,true)
		dot(honey,-6,1,2.5)
		dot(cream,-7,0,1)
		line("#d79250",-12,10,-10,6,1.4)
		star(p,6,4,3,honey)
	elseif id==116 then -- Bow, an arched strip of cherry wood
		line(ink,-13,-10,11,13,1.4)
		cut("#b13c38",{-14,-11, -2,-13, 8,-10, 11,-5, 0,-7},true)
		cut("#be4935",{7,-9, 12,-4, 14,5, 11,14, 8,3},true)
		line("#fa8a37",-9,-11,3,-10,2)
		line("#ffb03f",10,-5,12,5,2)
		line(honey,6,-9,10,-5,4,true)
		line("#fcebb4",-11,11,7,-7,1.6,true)
		cut("#3ea4ae",{-14,8, -9,4, -5,8, -10,14},true)
		line("#bdf3db",-13,12,-7,6,1.4)
		cut("#e9f4d0",{6,-10, 14,-14, 10,-6},true)
	elseif id==117 then -- Arrows, a pair with different folded tails
		for i=0,1 do
			local x,y=i*6,i*5
			line("#c48546",x-12,y+7,x+4,y-10,2.7,true)
			cut("#9ccdcc",{x-1,y-10, x+8,y-14, x+5,y-5},true)
			cut(cream,{x-1,y-10, x+8,y-14, x+2,y-8})
			cut(if i==0 then "#e04a40" else "#078984",
				{x-15,y+4, x-10,y, x-6,y+5, x-10,y+10, x-13,y+8},true)
			line(cream,x-13,y+8,x-8,y+3,1.1)
		end
	elseif id==121 then -- Orchard Waltz
		dot("#bd252f",2,-4,6.6,true)
		dot("#f34732",8,-4,6.4,true)
		dot("#ed4232",3,-4,6)
		cut("#ff8052",{-3,-6, 1,-10, 5,-8, 0,-4})
		line(cream,-1,-5,1,-7,1.7)
		line(ink,5,-7,3,-14,2)
		cut("#67a844",{5,-10, 7,-14, 14,-14, 11,-10},true)
		line("#d1ed6f",6,-11,11,-13,1)
	elseif id==122 then -- Storm Ribbon
		cut("#6966bb",{-6,-5, -4,-12, 7,-9, 12,-2, 8,3, 1,2},true)
		cut("#9d9cf3",{-5,-7, -4,-12, 6,-9, -1,-4})
		cut("#ffde41",{-5,-2, 4,-14, 14,-14, 5,-3},true)
		cut("#ffde41",{2,-7, 14,-7, 0,6},true)
		cut(cream,{-4,-3, 5,-13, 8,-13, 2,-5})
		star(p,12,2,2.5,"#fff6b0")
	elseif id==123 then -- Ticket Punch
		cut("#dd553d",{-7,-6, -6,-10, 10,-14, 13,-12, 15,-4, 13,-1, -2,3, -5,1},true)
		cut("#ffbd4c",{-6,-8, 11,-13, 14,-4, -3,1})
		cut("#98303c",{-4,-6, 4,-8, 6,-3, -2,-1})
		star(p,1,-5,3.4,cream)
		for j=0,2 do dot(ink,7+j,-10+j*3,1) end
		line(cream,10,-10,12,-6,1.7)
	elseif id==124 then -- Mooncap Bloom
		cut("#efdba8",{-1,2, 2,-7, 8,-6, 10,3, 5,6},true)
		cut("#c586ac",{5,-5, 8,-5, 9,3, 6,4})
		cut("#673a9d",{-6,-4, -2,-10, 3,-14, 9,-12, 15,-4, 11,-1, 0,0},true)
		cut("#ae60dd",{-6,-4, -2,-10, 3,-14, 9,-12, 13,-6, 4,-4})
		line("#f9a5d6",-4,-4,11,-5,1.6)
		dot(cream,2,-10,2)
		dot(cream,8,-8,1.45)
		dot(cream,-1,-7,1)
	elseif id==125 then -- Carrot Chorus
		cut("#398e50",{5,-8, 2,-14, 6,-15, 9,-9},true)
		cut("#91bf32",{8,-6, 10,-14, 14,-14, 11,-7},true)
		cut("#5ba040",{9,-7, 15,-10, 14,-5, 8,-3},true)
		cut("#f2681a",{-3,4, -1,-5, 3,-10, 8,-9, 11,-3, 8,1},true)
		cut("#ffad31",{-3,4, -1,-5, 3,-10, 6,-8, 2,-1})
		line("#ac432c",2,-6,5,-4,1.6)
		line("#ac432c",4,1,6,-1,1.5)
	elseif id==126 then -- Whalesong Bubble
		dot("#17899b",4,-5,8.7,true)
		dot("#70e3de",4,-5,7.5)
		dot("#57bdd7",5,-4,5.6)
		cut("#c1f5ee",{-3,-4, 0,-9, 6,-11, 2,-7})
		dot(cream,0,-8,2)
		dot("#fdb6d2",8,-2,1.8)
		dot("#8cebe6",12,5,2.6,true)
		dot(cream,11,4,1)
		dot("#51c9c7",5,7,1.6,true)
	elseif id==127 then -- Dragon Sigh
		for i=0,2 do
			local x,y=({-4,9,15})[i+1],({-13,-15,-2})[i+1]
			local u,v=x*.65,y*.65
			cut("#c62c41",{0,2, u-3,v-3, x,y, u+3,v+3},true)
			cut("#ff923a",{1,1, u-2,v-2, x,y, u+1,v+1})
		end
		star(p,3,-3,5,"#ffe673")
	elseif id==128 then -- Clockwork Star
		local outline={}
		for i=0,11 do
			local a,r=i*math.pi/6,if i%2==0 then 10 else 6
			table.insert(outline,4+r*math.cos(a))
			table.insert(outline,-4+r*math.sin(a))
		end
		cut("#efa62c",outline,true)
		dot("#fff2a3",4,-4,6.2)
		dot("#2c5081",4,-4,5.2)
		line(cream,4,-4,4,-8,1.4)
		line(cream,4,-4,7,-3,1.5)
		dot("#f8ac3b",4,-4,1.4)
	end
end

return M
