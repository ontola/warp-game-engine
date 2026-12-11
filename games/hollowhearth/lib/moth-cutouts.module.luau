-- Silk moths for the night raid. The wings hinge at the thorax; the two
-- outer eye patches remain broad and visible against the nighttime scenery.
local Cut = require("lib/cut-paper")
local v = vector.create
local M = {}
local spare = {}
local INK, STOCK = "#43304c", "#b68772"
local VIOLET, LILAC, PLUM = "#996bb0", "#ca9ccf", "#694777"
local OCHRE, CREAM, GOLD = "#ca8855", "#ffedc4", "#eac574"

local function paint(b, ink, polygon, z, edge)
	local tri = Cut.triangles(polygon)
	if edge then Cut.face(b,STOCK,polygon,tri,.012,-.038,z-.016,b.surface,false) end
	Cut.face(b,ink,polygon,tri,0,0,z,b.surface,false)
end

local function patch(b,ink,x,y,rx,ry,z)
	local p={}
	for i=0,5 do
		local a=i*math.pi/3+.12
		table.insert(p,x+rx*math.cos(a))
		table.insert(p,y+ry*math.sin(a))
	end
	paint(b,ink,p,z)
end

local function mesh(surface,draw)
	local b={surface=surface,byColor={},layers={}}
	draw(b)
	local id,err=world.mesh(b.layers,{visible=false,solid=false,tag="raid-moth"})
	assert(id,err)
	return id
end

local function wing(b)
	-- A scalloped forewing overlaps a narrow swallowtail hindwing. The
	-- shoulder is at the origin and positive X leads out to the wing tip.
	paint(b,PLUM,{.01,.04,.48,.30,.87,.10,.80,-.09,.61,-.12,.66,-.28,.43,-.26,.34,-.50,.24,-.29,.08,-.18},0,true)
	paint(b,LILAC,{.15,-.06,.65,.09,.55,-.03,.30,-.20},.022)
	paint(b,VIOLET,{.01,.03,.19,.38,.72,.69,1.26,.76,1.18,.44,1.02,.24,.92,.28,.81,.11,.62,.13,.43,-.02,.20,-.11},.04,true)
	paint(b,LILAC,{.04,.10,.23,.36,.78,.64,1.13,.69,.79,.53,.30,.26},.055)
	paint(b,PLUM,{.04,.05,.38,.07,.96,.35,.77,.24,.39,.01},.063)
	patch(b,INK,.77,.36,.207,.185,.07)
	patch(b,GOLD,.77,.36,.177,.155,.076)
	patch(b,CREAM,.76,.37,.112,.098,.082)
	patch(b,PLUM,.77,.37,.065,.060,.089)
	paint(b,CREAM,{.39,.19,.46,.25,.51,.23,.44,.17},.07)
	paint(b,CREAM,{.99,.48,1.05,.55,1.105,.54,1.05,.47},.07)
end

local function body(b)
	paint(b,INK,{-.12,.13,-.17,-.07,-.12,-.22,.01,-.40,.11,-.20,.15,-.03,.11,.16},.02,true)
	paint(b,PLUM,{-.12,.02,-.10,-.16,.01,-.34,.10,-.11,.10,.035},.041)
	paint(b,OCHRE,{-.11,-.09,-.08,-.16,.09,-.12,.12,-.063},.052)
	-- Pinned head and a pair of angular antennae curling back at their tips.
	for _,s in {-1,1} do
		local function mirror(p)
			for i=1,#p,2 do p[i]*=s end
			return p
		end
		paint(b,GOLD,mirror({.03,.20,.16,.43,.33,.52,.39,.46,.31,.40,.34,.45,.30,.47,.19,.40,.08,.19}),.058)
	end
	paint(b,INK,{-.20,.18,-.14,.29,.02,.32,.16,.28,.21,.17,.12,.04,-.05,.025,-.18,.07},.065,true)
	paint(b,PLUM,{-.15,.19,-.09,.267,.06,.27,.15,.22,.11,.115,-.04,.09,-.12,.12},.083)
	paint(b,CREAM,{-.14,.19,-.095,.228,-.03,.204,-.045,.15,-.115,.15},.091)
	paint(b,CREAM,{.035,.205,.117,.23,.163,.194,.13,.159,.059,.149},.091)
	paint(b,INK,{-.09,.198,-.055,.199,-.067,.159,-.095,.164},.100)
	paint(b,INK,{.096,.205,.127,.21,.12,.163,.096,.162},.100)
	paint(b,GOLD,{-.04,.135,.041,.14,.000,.061},.103)
end

local function flare(b)
	for _,s in {-1,1} do
		paint(b,"#e87959",{.22*s,.28,.44*s,.66,.42*s,.40,.56*s,.47,.40*s,.20},0,true)
	end
	patch(b,"#ed955e",0,.43,.10,.15,.02)
end

local function coal(b)
	paint(b,INK,{-.20,.035,-.08,.14,.105,.12,.21,.008,.075,-.15,-.10,-.16},0,true)
	paint(b,"#eb8251",{-.15,.016,-.05,.11,.09,.076,.14,.006,.056,-.11,-.075,-.11},.02)
	paint(b,GOLD,{-.04,.067,.053,.08,.085,.014,.006,-.04,-.06,-.008},.04)
end

function M.init(clock: number)
	table.clear(spare)
	local surface=94+clock
	for i=1,7 do
		table.insert(spare,{left=mesh(surface,wing),right=mesh(surface,wing),body=mesh(surface,body),
			warning=mesh(surface,flare),ember=mesh(surface,coal)})
	end
end

function M.take()
	return table.remove(spare)
end

function M.release(p)
	for _,id in p do world.set(id,{visible=false}) end
	table.insert(spare,p)
end

function M.pose(p, x, y, facing, age, offset, telling, stolen)
	local flap=math.sin(age*(if telling then 26 else 12)+offset)
	local pos=v(x,y+.35+(if telling then .038*flap else 0),.83)
	local bank=facing*(.075+.040*flap)
	local span=.87+.13*flap
	for _,side in {-1,1} do
		local wingId=if side==-1 then p.left else p.right
		world.set(wingId,{pos=pos+v(side*.055,-.015,0),rot=v(.09*flap,0,bank+side*(.14+.15*flap)),
			size=v(side*span,.87+.11*flap,1),visible=true})
	end
	world.set(p.body,{pos=pos+v(0,0,.115),rot=v(0,0,bank),visible=true})
	world.set(p.warning,{pos=pos+v(0,0,.16),rot=v(0,0,bank),visible=telling})
	world.set(p.ember,{pos=pos+v(.055*facing,-.43,.10),rot=v(0,0,.11*flap),visible=stolen==true})
end

return M
