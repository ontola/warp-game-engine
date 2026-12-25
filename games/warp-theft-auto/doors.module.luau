-- Glass double doors in the street doorway of every ground floor. Each
-- leaf is hinged at its jamb and swings away from whoever walks through,
-- in or out, and a closer brings it back. A walking player's hand pushes
-- the leaf on its side (`push` pose, see population.updateAvatars).
-- Leaves exist only near a player; the doorway stays walkable throughout.
local v=vector.create
local UP=vector.create(0,1,0)
local doors={}

local WIDTH,HEIGHT=2.8,2.5
local LEAF=WIDTH/2-.03
local OPEN=1.42
local NEAR,FAR=34,46
local FRAME="#3b3d3c"
local GLASS={color="#8e9b95",roughness=.055,glass=.064}
local RAIL={color=FRAME,metal=.8,roughness=.35}
local BAR={color="#b08d57",metal=1,roughness=.3}
-- How far in front of and behind the doorway someone counts.
local REACH=1.45

function doors.new(city)
	local s={doors={}}
	-- Leaves come and go as players walk: their meshes are made once here.
	for _,look in {GLASS,RAIL,BAR} do world.warm("cube",look) end
	for _,b in city.buildings do
		-- Lane houses and shuttered shops have their own fronts.
		if b.structure and b.door and not b.shutter then
			table.insert(s.doors,{id=b.id,door=b.door,leaves={}})
		end
	end
	return s
end

-- Four entities a leaf, all sharing warmed cube meshes: the glass, bronze
-- patch rails at top and bottom (a frameless leaf) and one push bar through
-- the glass, standing proud of both faces.

local function cube(look,o,parent)
	for k,x in look do o[k]=x end
	o.solid,o.tag=false,"scenery"
	return world.spawn("cube",o,parent)
end

local function spawn(d,side)
	local panel=cube(GLASS,{pos=d.door,size=v(LEAF-.02,HEIGHT-.1,.024)})
	local parts={
		cube(RAIL,{pos=v(0,HEIGHT/2-.06,0),size=v(LEAF,.12,.05)},panel),
		cube(RAIL,{pos=v(0,-HEIGHT/2+.09,0),size=v(LEAF,.18,.05)},panel),
		cube(BAR,{pos=v(-side*(LEAF/2-.32),-.1,0),size=v(.035,.62,.155)},panel),
	}
	return {side=side,panel=panel,parts=parts,angle=0,sign=0}
end

local function hinge(d,leaf)
	return d.door+v(leaf.side*WIDTH/2,0,0)
end

-- The leaf's free direction from its hinge, swung by angle about +Y.
local function along(leaf,angle)
	local x=-leaf.side
	return v(x*math.cos(angle),0,-x*math.sin(angle))
end

local function place(d,leaf)
	local h=hinge(d,leaf)
	world.place(leaf.panel,h+along(leaf,leaf.angle)*(LEAF/2)+UP*(HEIGHT/2),leaf.angle)
end

local function remove(d)
	for _,leaf in d.leaves do
		for _,id in leaf.parts do if world.exists(id) then world.remove(id) end end
		if world.exists(leaf.panel) then world.remove(leaf.panel) end
	end
	d.leaves={}
end

-- Where someone at pos stands relative to this leaf: in front of its half
-- of the doorway or not, which face (+1 the street, -1 inside) and how far
-- in front of the doorway plane on that face (negative once through).
local function stand(d,leaf,pos,face)
	local rel=pos-d.door
	if math.abs(rel.y)>1.2 or math.abs(rel.z)>REACH then return nil end
	local across=leaf.side*rel.x
	if across< -.3 or across>WIDTH/2+.3 then return nil end
	local from=if rel.z>=0 then 1 else -1
	face=face or from
	return face,rel.z*face
end

-- The palm reaches this far ahead of the feet, so the leaf turns just
-- enough to keep the push bar there (BAR from the hinge).
local HAND,BAR=.55,LEAF-.32
local function swing(ahead)
	return math.asin(math.clamp((HAND-ahead)/BAR,0,1))
end

-- The push bar on the face towards the person, in world space.
local function bar(d,leaf,from)
	local a=along(leaf,leaf.angle)
	local normal=v(-a.z,0,a.x)
	if vector.dot(normal,from-hinge(d,leaf))<0 then normal=-normal end
	return hinge(d,leaf)+a*(LEAF-.32)+UP*1.12+normal*.08
end

function doors.tick(s,city,players,pop,dt)
	if not s then return end
	for _,p in players do p.doorPush=nil end
	-- The few townspeople who may open a door, per building and those fleeing
	-- anywhere: most residents never pass one, and every leaf asks.
	local bound,fleeing=nil,nil
	local function gather()
		bound,fleeing={},{}
		for _,c in pop.residents do
			if not c.pos then continue end
			if c.panic then table.insert(fleeing,c.pos)
			elseif c.building then
				local list=bound[c.building]
				if not list then list={} bound[c.building]=list end
				table.insert(list,c.pos)
			end
		end
	end
	for _,d in s.doors do
		local near=math.huge
		for _,p in players do
			if p.pos then near=math.min(near,vector.magnitude(p.pos-d.door)) end
		end
		local gone=(city.buildings[d.id].damage or 0)>=4
		if gone or near>FAR then
			if d.leaves[1] then remove(d) end
			continue
		end
		if not d.leaves[1] then
			if near>NEAR or world.count()>=world.capacity()-64 then continue end
			d.leaves={spawn(d,-1),spawn(d,1)}
		end
		for _,leaf in d.leaves do
			-- An open leaf keeps the face it swings away from until it closes.
			local face=if math.abs(leaf.angle)>.05 then -leaf.side*leaf.sign else nil
			local want,best,who,whoFace=0,math.huge,nil,nil
			local function consider(pos,player)
				local f,ahead=stand(d,leaf,pos,face)
				if not f or ahead< -(REACH-.2) then return end
				local a=swing(ahead)
				if a>want or (player and ahead<best) then
					if a>=want then want=a end
					if player and ahead<HAND+.4 then best,who,whoFace=ahead,player,f end
				end
				if not face and a>0 then face=f end
			end
			for _,p in players do
				if p.mode=="walk" and p.pos then consider(p.pos,p) end
			end
			-- Townspeople walking through (evacuees, staff) open it too.
			if pop then
				if not bound then gather() end
				for _,pos in bound[d.id] or {} do consider(pos,nil) end
				for _,pos in fleeing do consider(pos,nil) end
			end
			if math.abs(leaf.angle)<.05 and face then leaf.sign=-leaf.side*face end
			local target=math.min(OPEN,want)*leaf.sign
			local rate=if math.abs(target)>math.abs(leaf.angle) then 9 else 1.7
			leaf.angle+=math.clamp(target-leaf.angle,-rate*dt,rate*dt)
			place(d,leaf)
			-- The player's palm meets the bar as they arrive, stays on it
			-- while the leaf turns and lets go once they are through.
			if who then
				local ahead=best
				local hold=math.clamp((HAND+.4-ahead)/.4,0,1)*math.clamp((ahead+.5)/.35,0,1)
				local point=bar(d,leaf,d.door+v(0,0,whoFace*3))
				if hold>.01 and (not who.doorPush or hold>who.doorPush.t) then
					who.doorPush={point=point,t=hold}
				end
			end
		end
	end
end

return doors
