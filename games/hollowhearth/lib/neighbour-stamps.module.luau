-- Little theatre portraits on the same stock as the recipe illustrations.
local M = {}
local ink, cream, gold = "#372337", "#fff4ce", "#ffba32"

local function eye(p,x,y,r,iris)
	p.dot(cream,x,y,r,true)
	p.dot(iris,x+.16*r,y+.02*r,.84*r)
	p.dot(ink,x+.21*r,y-.08*r,.70*r)
	p.dot("#ffffed",x-.06*r,y-.38*r,.30*r)
end

local function bram(p)
	local cut,dot,line = p.cut,p.dot,p.line
	-- Apron bib, brass snaps and the top of a stitched pocket.
	cut("#19666b",{-12,12,-10,7,-5,4,6,4,11,8,12,12,4,14,-4,14},true)
	cut("#35b4a1",{-7,7,-4,5,4,6,7,13,-8,13})
	line("#153c4c",-3,11,4,10.6,1)
	for _,s in {-1,1} do
		dot(gold,s*7,8.5,1.3,true)
		dot(cream,s*7-.33,8,.52)
		dot("#945235",s*10,-1,2.7,true)
		dot("#e99973",s*10,-1,1.4)
	end
	-- Soft cheeks around a blunt pink digging nose.
	cut("#814633",{-11,1,-9,-6,-2,-9,7,-7,11,-2,10,4,5,8,-3,8,-9,6},true)
	cut("#a6603c",{-10,1,-8,-5,2,-6,7,2,1,7,-8,5})
	cut("#ffc58e",{-6,4,-3,1,6,1,9,4,6,7,1,8,-4,7})
	eye(p,-3.6,.1,3.35,"#337f85")
	eye(p,5,-.4,3.15,"#337f85")
	line(ink,-.6,5.6,1.5,6.3,.8)
	line(ink,1.2,6.3,3.7,5.1,.8)
	cut("#ec7367",{-2,2,1,1,4,1.6,4,3.2,1.4,5,-1,4},true)
	dot("#ffd5af",.3,2.4,.8)
	for _,s in {-1,1} do
		line(cream,7.8*s,3,13*s,2.1,.72)
		line(cream,7.5*s,4.4,12.4*s,5.9,.65)
	end
	-- A folded yellow hardhat and a lit lens in its copper bezel.
	cut("#e1841d",{-10,-5,-9,-9,-6,-12,0,-13,6,-12,9,-9,10,-4},true)
	cut("#ffca23",{-10,-5,-8,-10,-4,-12,3,-12,7,-9,8,-5})
	cut("#ffe672",{-8,-7,-6,-11,-3,-12,-4,-7})
	cut("#ffbe18",{-12,-5,-9,-6,9,-7,12,-6,12,-4,-11,-3},true)
	line("#fff1a2",-10,-4.8,-3,-5.1,.87)
	dot("#89432e",2.4,-8.7,4.6,true)
	dot("#ff9d27",2.4,-8.7,3.8)
	dot("#fff296",2.4,-8.7,3.1)
	dot("#fffffa",1.3,-9.6,1.55)
end

local function pip(p)
	local cut,dot,line = p.cut,p.dot,p.line
	-- Feather tips, red bib and a slash of leather across the breast.
	cut("#77302b",{-7,10,-13,9,-14,3,-7,6},true)
	cut("#a53434",{-10,7,-8,-6,-4,-10,5,-9,10,-5,11,4,7,12,-2,14,-8,11},true)
	cut("#f05530",{-7,1,-4,-6,6,-7,10,-3,10,5,6,10,0,11,-6,8})
	cut("#ff9b46",{-3,5,2,2,9,4,7,9,3,11,-1,9})
	cut("#f9e3b1",{-4,10,4,9,9,7,7,12,1,14,-4,13})
	line("#75332b",-7,4,5,13,3.4,true)
	line("#d98a45",-7,3.8,5,12.8,1.3)
	eye(p,-2.8,-.4,3.35,"#784351")
	eye(p,5.8,-1.5,3.05,"#784351")
	cut("#f38b22",{.4,3,3,1.3,7.4,2.2,3,5.9},true)
	cut("#ffdc52",{.4,3,3,1.3,7.4,2.2,3,3.5})
	line("#ff9677",-6,3,-3.5,3,.94)
	-- Cap with a long navy peak and a gold postal badge.
	cut("#3997da",{-11,-6,-12,-10,-6,-13,3,-14,8,-11,8,-7,0,-5,-8,-4},true)
	cut("#81d6f1",{-11,-10,-6,-13,3,-14,-2,-10,-9,-7})
	cut("#235781",{-10,-6,7,-10,11,-8,14,-6,5,-6,-8,-3},true)
	line("#9ddfff",5,-7.3,10,-7,.85)
	dot(gold,-3.1,-8,2.45,true)
	line(cream,-4.6,-7.1,-1.7,-9,1.05)
	-- A letter tucked into the open satchel, sealed with vermilion wax.
	cut("#a75127",{1,7,12,6,13,12,3,14},true)
	cut("#fff9df",{0,5.8,11.3,3.5,12.5,9.3,1.5,11.6},true)
	line("#b77958",.5,6,6.3,8.4,.9)
	line("#b77958",6,8.5,11.2,3.8,.9)
	dot("#dc3835",6.2,8.3,1.25)
	cut("#6f3028",{-11,4,-7,4,-1,9,-5,12,-10,10},true)
	cut("#ce5333",{-11,4,-7,4,-1,9,-7,8})
end

local function lumi(p)
	local cut,dot,line = p.cut,p.dot,p.line
	-- Four mint wing panels, each with a pressed vein and a painted eye.
	for _,s in {-1,1} do
		cut("#43b8a5",{s*3,2,s*10,-8,s*14,-10,s*14,-2,s*11,5,s*6,7},true)
		cut("#b0f2c8",{s*4,2,s*10,-8,s*14,-10,s*12,-3,s*7,4})
		dot("#276374",s*11.1,-2.7,2.05)
		dot("#ffe583",s*11.1,-2.7,1.15)
		cut("#63d6b1",{s*5,6,s*11,3,s*14,6,s*12,10,s*8,13},true)
		line("#caefb7",s*7,6,s*11,9,1.25)
		line(ink,s*3,-5,s*7,-12,1.15)
		cut("#ffdc7f",{s*5.2,-9,s*5.6,-13.6,s*9,-14,s*7.6,-10},true)
	end
	-- Lavender cloak, pale ruff, large velvet eyes.
	cut("#7853b0",{-9,12,-6,4,0,1,6,4,9,11,2,14,-4,14},true)
	cut("#b794ed",{-9,12,-6,4,0,3,-3,10})
	cut("#513a87",{-2,14,1,6,7,12,2,14})
	cut("#e3c6ff",{-7,4,0,1,7,4,2,9,-3,8},true)
	dot(gold,-.25,8.8,1.45,true)
	cut("#eab877",{-8,-3,-6,-7,-1,-9,5,-8,8,-4,8,2,4,6,-3,6,-7,3},true)
	cut(cream,{-8,-3,-6,-7,-1,-9,5,-8,8,-4,7,1,2,5,-4,5,-8,1})
	eye(p,-3.55,-1.1,3.1,"#7355a6")
	eye(p,3.85,-1.3,3.05,"#7355a6")
	line("#f29075",-6,2.3,-3.4,2.7,1.3)
	line("#f29075",4,2.5,6,1.9,1.3)
	line(ink,-1.2,2.2,.3,3.3,.84)
	line(ink,.3,3.3,1.8,2.1,.84)
	-- A warm window of amber tissue, held by its little hoop.
	dot(gold,8,5.2,2.15,true)
	dot(ink,8,5.2,1.2)
	cut("#ed822a",{4,7,8,5.8,12,7,11.2,13,5,13},true)
	cut("#ffed76",{5.3,7.6,10.6,7.6,10,12,5.9,12})
	cut("#fffcd6",{6.5,10,8,7.7,9.4,10.3,8,12})
	line("#793d34",4,13,12,13,1.8)
end

local teal,rose = "#20b5a5","#dc516a"

local function fox(p)
	local cut,dot,line = p.cut,p.dot,p.line
	cut("#389fce",{-9,12,-5,4,5,4,9,13,0,14},true)
	line("#87442f",-5,6,5,13,2.4)
	cut(teal,{-8,6,8,5,7,9,1,11,-7,9},true)
	line("#9affdb",-6,7,2,8,1)
	-- The brass compass on the little travelling coat.
	dot(gold,2,10.6,3,true)
	dot("#27426b",2,10.6,2.3)
	cut(cream,{-.2,10.6,2,9.5,4.2,10.6,2.6,11.1,2,13,1.4,11.1})
	cut("#fa5635",{1.2,10.6,2,8,2.8,10.6})
	for _,s in {-1,1} do
		cut("#693c39",{s*3,-6,s*12,-14,s*10,1},true)
		cut("#fc7131",{s*3,-6,s*11.3,-10.9,s*10,1})
		cut("#ffb37c",{s*5,-5,s*9.7,-9,s*8,-2})
	end
	cut("#ec5926",{-13,1,-9,-3,-5,-6,1,-7,-1,-9,6,-6,10,-2,13,1,11,2,12,4,1,8,-12,4,-10,2},true)
	cut("#ffa242",{-7,-5,1,-6,5,-5,1.5,-1,-1,-4})
	cut(cream,{-13,1,-6,.3,1,3,7,-.3,13,1,11,2,12,4,1,8,-12,4,-10,2})
	eye(p,-3.6,-.9,3.2,"#26b4a9")
	eye(p,5,-1.3,3,"#26b4a9")
	line("#ff8765",-9,1,-7,1.3,1.1)
	line("#ff8765",8,1,10,.5,1.1)
	cut(ink,{-1,2.7,.9,2,3.3,2.6,1.2,4.5})
	dot(cream,.5,2.8,.4)
	line(ink,-.7,4.7,1.2,5.6,.7)
	line(ink,1.2,5.6,3,4.5,.7)
end

local function frog(p)
	local cut,dot,line = p.cut,p.dot,p.line
	cut(gold,{-10,11,-6,5,6,5,11,12,1,14},true)
	line("#924635",1,7,1,13,1.2)
	cut("#fff280",{-8,6,8,5,6,10,2,11,1,9,-2,11,-7,9},true)
	dot("#29655d",3,12,1)
	cut("#94cc56",{-13,1,-8,-4,8,-4,13,1,12,5,6,8,-5,8,-12,6},true)
	cut("#dde987",{-12,3,0,2,12,3,9,6,4,8,-7,7,-12,5})
	for _,s in {-1,1} do
		dot("#94cc56",s*6,-3.3,5.3,true)
		eye(p,s*6,-3.2,3.6,"#ec9534")
		line("#f88e78",s*8.2,2,s*10.4,1.6,1.8)
		dot("#4f7934",s*1.1,1,.6)
	end
	cut(ink,{-7,2,-1,4,3,4,8,2,4,5,0,5.6,-4,4.8})
	cut("#39825c",{-13,-8,-7,-11,0,-10,-4,-9,-2,-7,-9,-7},true)
	cut(rose,{-11,-13,-8,-11,-7,-15,-5,-12,-3,-14,-4,-10,-9,-10})
end

local function rabbit(p)
	local cut,dot,line = p.cut,p.dot,p.line
	cut(rose,{-9,12,-7,6,7,6,9,12,0,14},true)
	cut(teal,{-6,7,1,9,7,7,7,12,1,11,-6,13},true)
	dot(gold,1,10.2,1.45,true)
	for _,s in {-1,1} do
		local top=if s==-1 then -14 else -12
		cut(cream,{s*1,-3,s*2,top+3,s*4,top,s*7,top,s*8,top+3,s*6,-2},true)
		cut("#fc9e97",{s*3,-2,s*4,top+4,s*6,top+1,s*5,-1})
	end
	cut(cream,{-10,1,-6,-5,1,-6,7,-5,10,1,9,5,4,8,-5,8,-10,5},true)
	for _,s in {-1,1} do
		eye(p,s*3.8+.5,.4,3,"#b95575")
		dot("#ff9a8f",s*7,3.4,1.4)
		line("#693c39",s*6,4.5,s*12,3.7,.62)
		line("#693c39",s*6,5.2,s*11,6.6,.62)
		line(ink,1,4,1+s*1.7,5.4,.85)
	end
	cut(rose,{-1,3,1,2.6,2.8,3,1,4.7})
end

local portraits = {bram=bram,pip=pip,lumi=lumi,fox=fox,frog=frog,rabbit=rabbit}
function M.draw(p,id,_tier)
	portraits[id](p)
end

return M
