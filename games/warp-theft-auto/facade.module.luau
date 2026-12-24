-- Facade relief that a climber can hold: window sills and hoods, belt
-- courses, cornices, office sun fins and the roof parapet. Each building
-- gets one visual mesh for its relief and rooftop clutter, plus a list of
-- holds. A hold is data, not an entity: a horizontal lip whose top front
-- edge runs from `a` to `b`, with the outward wall normal `out` and the
-- depth the lip stands proud of the wall. parkour.module.luau reads them.
local facade = {}
local v = vector.create

local CELL = 8
local UP = v(0,1,0)
-- Highest lip a hanging climber reaches from the hold below, and the
-- spacing the gap filler keeps under it.
facade.REACH = 2.1
local FILL = 1.85
local TRIM, METAL, DARK = "#e1d4ae", "#5d6f74", "#3b4648"

-- The surface shader draws windows in world metres. Repeat its parcel hash
-- in single precision so the 3D sills line up with the painted panes.
local f32 = buffer.create(4)
local function r(x)
	buffer.writef32(f32,0,x)
	return buffer.readf32(f32,0)
end
local function fract(x) return r(x-math.floor(x)) end
local K1, K2, K3, K33 = r(.1031), r(.0973), r(.1137), r(33.33)
local function hash(x,y)
	local ax,ay,az = fract(r(x*K1)),fract(r(y*K2)),fract(r(x*K3))
	local dot = r(r(r(ax*r(ay+K33))+r(ay*r(az+K33)))+r(az*r(ax+K33)))
	ax,ay,az = r(ax+dot),r(ay+dot),r(az+dot)
	return fract(r(r(ax+ay)*az))
end

-- Window rhythm of one wall, as surface.wgsl pm_facade computes it.
local function windowOffset(kind,px,pz)
	local lx,lz = math.floor(px/56),math.floor(pz/56)
	local half = if kind=="hotel" and px>(lx+.5)*56 then .37 else 0
	return math.floor(hash(lx+half,lz)*19)*2.37
end

-- Hotel and office windows: pitch across and up, half sizes.
local WINDOWS = {
	hotel = {pitch=2.85, halfW=.302*2.85, halfH=.30*3.1},
	office = {pitch=2.3, halfW=.465*2.3, halfH=.36*3.1},
}

-- Vertices are kept relative to the first footprint centre of the owner.
local function meshOf(owner,x,z)
	local m = owner.facadeMesh
	if not m then
		m = {parts={}, count=0, origin=v(x,0,z)}
		owner.facadeMesh = m
	end
	return m
end

local function part(m,color,roughness,metal)
	local p = m.parts[color]
	if not p then
		p = {color=color,roughness=roughness or .82,metal=metal or 0,data=buffer.create(32*24*64),indices={},n=0}
		m.parts[color] = p
	end
	return p
end

local FACES = {
	{v(1,0,0),v(0,0,1),v(0,1,0)}, {v(-1,0,0),v(0,0,-1),v(0,1,0)},
	{v(0,1,0),v(1,0,0),v(0,0,1)}, {v(0,-1,0),v(1,0,0),v(0,0,-1)},
	{v(0,0,1),v(-1,0,0),v(0,1,0)}, {v(0,0,-1),v(1,0,0),v(0,1,0)},
}

-- A box, centre and half size in world metres. `ax` optionally turns it:
-- the world directions of its local x, y and z.
local function cuboid(m,color,c,h,roughness,metal,ax)
	local p = part(m,color,roughness,metal)
	c -= m.origin
	if (p.n+24)*32 > buffer.len(p.data) then
		local grown = buffer.create(buffer.len(p.data)*2)
		buffer.copy(grown,0,p.data)
		p.data = grown
	end
	for _,f in FACES do
		local n,s,t = f[1],f[2],f[3]
		local nw = if ax then ax[1]*n.x+ax[2]*n.y+ax[3]*n.z else n
		local base = p.n
		for _,q in {{-1,-1},{1,-1},{1,1},{-1,1}} do
			local l = (n+s*q[1]+t*q[2])*h
			local o = if ax then c+ax[1]*l.x+ax[2]*l.y+ax[3]*l.z else c+l
			local at = p.n*32
			buffer.writef32(p.data,at,o.x); buffer.writef32(p.data,at+4,o.y); buffer.writef32(p.data,at+8,o.z)
			buffer.writef32(p.data,at+12,nw.x); buffer.writef32(p.data,at+16,nw.y); buffer.writef32(p.data,at+20,nw.z)
			buffer.writef32(p.data,at+24,0); buffer.writef32(p.data,at+28,0)
			p.n += 1
		end
		-- s x t equals n for every face above, so this winding faces out.
		for _,i in {1,2,3,1,3,4} do table.insert(p.indices,base+i) end
	end
	m.count += 1
end

function facade.init(s)
	s.holds = {cells={}, count=0}
end

local function register(s,owner,a,b,out,depth,kind)
	-- The building is named by id: the city state has no cycles.
	local h = {a=a, b=b, out=out, depth=depth, kind=kind, building=owner and owner.id,
		mid=(a+b)*.5, half=vector.magnitude(b-a)*.5}
	if h.half < .45 then return end
	local x0,x1 = math.floor(math.min(a.x,b.x)/CELL),math.floor(math.max(a.x,b.x)/CELL)
	local z0,z1 = math.floor(math.min(a.z,b.z)/CELL),math.floor(math.max(a.z,b.z)/CELL)
	for ix=x0,x1 do
		for iz=z0,z1 do
			local key = ix*4096+iz
			local cell = s.holds.cells[key]
			if not cell then cell = {}; s.holds.cells[key] = cell end
			table.insert(cell,h)
		end
	end
	s.holds.count += 1
	return h
end
facade.register = function(s,a,b,out,depth,kind,owner)
	return register(s,owner,a,b,out,depth,kind)
end

-- Every live hold whose cell lies within `radius` of `pos`.
function facade.near(s,pos,radius)
	local found = {}
	if not s or not s.holds then return found end
	local seen = {}
	for ix=math.floor((pos.x-radius)/CELL),math.floor((pos.x+radius)/CELL) do
		for iz=math.floor((pos.z-radius)/CELL),math.floor((pos.z+radius)/CELL) do
			local cell = s.holds.cells[ix*4096+iz]
			if cell then
				for _,h in cell do
					if not seen[h] and facade.live(h,s) then
						seen[h] = true
						table.insert(found,h)
					end
				end
			end
		end
	end
	return found
end

function facade.live(h,s)
	if h and h.building==nil then return true end
	local b = h and s and s.buildings[h.building]
	return b ~= nil and b.damage==0
end

-- The four walls of an axis-aligned box: centre, outward normal, the
-- direction along the wall and the half width along it.
local function walls(w,d)
	return {
		{n=v(0,0,1), along=v(1,0,0), off=d/2, half=w/2, front=true},
		{n=v(0,0,-1), along=v(-1,0,0), off=d/2, half=w/2},
		{n=v(1,0,0), along=v(0,0,-1), off=w/2, half=d/2},
		{n=v(-1,0,0), along=v(0,0,1), off=w/2, half=d/2},
	}
end

-- The outer walls of a kit/footprint plan, facing away from its centre.
-- A wall whose normal faces +Z is the street front.
function facade.polygon(plan)
	local c, n = v(0,0,0), 0
	for _,e in plan.edges do c += e.a+e.b; n += 2 end
	c /= n
	local list = {}
	for _,e in plan.edges do
		if e.other ~= nil then continue end
		local mid = (e.a+e.b)*.5
		local normal = e.normal
		if vector.dot(normal,mid-c) < 0 then normal = -normal end
		local along = vector.cross(UP,normal)
		table.insert(list,{centre=v(mid.x,0,mid.z), n=normal, along=along, half=e.length/2, front=normal.z>.9})
	end
	return list
end

-- The four walls of a box turned by `yaw` about its centre (x,z), as
-- Old Town lots are placed: local +Z first, then +X, -Z, -X.
function facade.turned(x,z,w,d,yaw)
	local c,sn = math.cos(yaw),math.sin(yaw)
	local function dir(lx,lz) return v(c*lx+sn*lz,0,-sn*lx+c*lz) end
	local list = {}
	for _,q in {{0,1,d/2,w/2},{1,0,w/2,d/2},{0,-1,d/2,w/2},{-1,0,w/2,d/2}} do
		local n = dir(q[1],q[2])
		table.insert(list,{centre=v(x,0,z)+n*q[3], n=n, along=vector.cross(UP,n), half=q[4], localN=v(q[1],0,q[2])})
	end
	return list
end

-- A lip along one wall from `u0` to `u1` (metres from the wall centre),
-- its top at world height `top`. Draws it and registers the hold.
local function lip(s,ctx,wall,u0,u1,top,height,depth,kind,color,grab)
	local centre = wall.centre or ctx.origin+wall.n*wall.off
	local mid = (u0+u1)/2
	local c = centre+wall.along*mid+wall.n*(depth/2)+v(0,top-height/2,0)
	cuboid(ctx.mesh,color,c,v((u1-u0)/2,height/2,depth/2),if color==METAL then .45 else .84,
		if color==METAL then .6 else 0,{wall.along,UP,wall.n})
	if grab ~= false then
		local edge = centre+wall.n*depth+v(0,top,0)
		register(s,ctx.owner,edge+wall.along*u0,edge+wall.along*u1,wall.n,depth,kind)
	end
end

-- Continuous course along the whole wall, stopping short of the corners.
local function course(s,ctx,wall,top,height,depth,kind,color)
	local inset = math.min(.15,wall.half*.1)
	lip(s,ctx,wall,-wall.half+inset,wall.half-inset,top,height,depth,kind,color)
end

-- Heights of continuous courses that fill any vertical gap a climber
-- could not reach across, between the lowest and highest holds.
local function fill(levels,bottom,top)
	table.sort(levels)
	local list = {bottom}
	for _,y in levels do if y>bottom+.3 and y<top-.3 then table.insert(list,y) end end
	table.insert(list,top)
	local extra = {}
	for i=1,#list-1 do
		local gap = list[i+1]-list[i]
		if gap > facade.REACH then
			local n = math.ceil(gap/FILL)
			for k=1,n-1 do table.insert(extra,list[i]+gap*k/n) end
		end
	end
	return extra
end

-- Dress a rectangular storey block. `opts`:
--   style  "hotel", "office" or "warehouse"
--   x,z,w,d  footprint centre and size; base,top its world heights
--   street  world height of the pavement
--   ground  top of the ground floor (cornice), nil for none
--   rim     {top=, overhang=} of the roof parapet slab
--   front   skip the street face below the cornice (shopfronts)
--   walls   optional wall list (facade.polygon) instead of the x,z,w,d box;
--           the window rows then become continuous courses
function facade.dress(s,owner,opts)
	local ctx = {owner=owner, origin=v(opts.x,0,opts.z), mesh=meshOf(owner,opts.x,opts.z)}
	local style = opts.style
	local trim = opts.trim or TRIM
	local continuous = opts.walls ~= nil
	for _,wall in opts.walls or walls(opts.w,opts.d) do
		local levels = {}
		local fascia = opts.street+2.5
		-- A stone or steel string course above the ground-floor openings.
		if opts.fascia~=false and not (wall.front and opts.front) then
			course(s,ctx,wall,fascia,.16,.2,"band",if style=="warehouse" then METAL else trim)
		end
		if opts.ground then
			course(s,ctx,wall,opts.ground+.18,.26,.26,"cornice",trim)
			table.insert(levels,opts.ground+.18)
		end
		local win = WINDOWS[style]
		if win then
			local mid = wall.centre or ctx.origin+wall.n*wall.off
			local offset = windowOffset(style,mid.x,mid.z)
			-- World coordinate across the wall: x on z-facing walls, z on x-facing walls.
			local acrossX = math.abs(wall.n.z) > .5
			local first = math.floor(((opts.base+.3)-.53*3.1)/3.1)
			for n=first,math.floor(opts.top/3.1) do
				local cy = (n+.53)*3.1
				local bottom,head = cy-win.halfH,cy+win.halfH
				if style=="hotel" and continuous then
					-- Oblique and curved walls skew the painted panes: run
					-- the sill and hood as string courses instead.
					if bottom>=opts.base+.25 and bottom<=opts.top-1 then
						course(s,ctx,wall,bottom,.11,.17,"sill",trim)
						table.insert(levels,bottom)
					end
					if head>=opts.base+.5 and head+.16<=opts.top-.3 then
						course(s,ctx,wall,head+.16,.13,.15,"hood",trim)
						table.insert(levels,head+.16)
					end
				elseif style=="hotel" then
					local sill = bottom>=opts.base+.25 and bottom<=opts.top-1
					local hood = head>=opts.base+.5 and head+.16<=opts.top-.3
					local centreT = if acrossX then mid.x else mid.z
					local sign = vector.dot(wall.along,if acrossX then v(1,0,0) else v(0,0,1))
					for k=math.floor((centreT-wall.half+offset)/win.pitch)-1,math.ceil((centreT+wall.half+offset)/win.pitch)+1 do
						local t = (k+.5)*win.pitch-offset
						local u = (t-centreT)*sign
						if math.abs(u)+win.halfW+.2 > wall.half then continue end
						if sill then
							lip(s,ctx,wall,u-win.halfW-.12,u+win.halfW+.12,bottom,.11,.17,"sill",trim)
						end
						if hood then
							lip(s,ctx,wall,u-win.halfW-.08,u+win.halfW+.08,head+.16,.13,.15,"hood",trim)
						end
					end
					if sill then table.insert(levels,bottom) end
					if hood then table.insert(levels,head+.16) end
				else
					-- Ribbon windows: a continuous sill and a steel sun fin
					-- across the upper panes.
					if bottom>=opts.base+.25 and bottom<=opts.top-1 then
						course(s,ctx,wall,bottom,.12,.2,"sill",trim)
						table.insert(levels,bottom)
					end
					local fin = cy+.56
					if fin>=opts.base+.6 and fin<=opts.top-.4 then
						course(s,ctx,wall,fin,.05,.48,"fin",METAL)
						table.insert(levels,fin)
					end
				end
			end
		end
		-- Keep the street doorway (2.5 m) and its lintel clear on the front.
		local start = opts.from or if wall.front and opts.front then (opts.ground or opts.street+4.2) else fascia
		for _,y in fill(levels,start,opts.rim.top) do
			course(s,ctx,wall,y,.14,.2,"band",if style=="warehouse" then METAL else trim)
		end
		-- The parapet slab is solid already; its outer top edge is the last hold.
		local o = (wall.centre or ctx.origin+wall.n*wall.off)+wall.n*opts.rim.overhang
		local half = wall.half+opts.rim.overhang-.2
		register(s,owner,o+wall.along*-half+v(0,opts.rim.top,0),o+wall.along*half+v(0,opts.rim.top,0),wall.n,
			opts.rim.depth or .4,"parapet")
	end
end

-- An Old Town lot: a box turned by lot.yaw whose windows, string course
-- and roof old_town_art.module.luau draws. The holds and the 3D sills and
-- hoods follow the same bays and heights, so keep the two in step.
function facade.lot(s,owner,lot)
	local ctx = {owner=owner, origin=v(lot.x,0,lot.z), mesh=meshOf(owner,lot.x,lot.z)}
	local floors = math.round((lot.top-lot.y-4.2)/3.1)
	local lane = v(-lot.side,0,0)
	local quarter = lot.quarter ~= nil
	local y = lot.y
	for _,wall in facade.turned(lot.x,lot.z,lot.w,lot.d,lot.yaw) do
		local n = wall.localN
		local entrance = if lot.index==1 then n.z>.5 else vector.dot(n,lane)>.5
		local detail = n.z>.5 or vector.dot(n,lane)>.5
		local count = if (if quarter then entrance else detail) then 3 else 2
		local width = wall.half*2
		local plain = quarter and not entrance
		local levels = {}
		-- The string course over the ground floor, and a plain course
		-- where an inn's shopfront ground floor has no windows to hold.
		course(s,ctx,wall,y+4.22,.18,.18,"band",TRIM)
		table.insert(levels,y+4.22)
		if lot.index==1 and not entrance then
			course(s,ctx,wall,y+2.5,.16,.2,"band",TRIM)
			table.insert(levels,y+2.5)
		end
		for i=1,count do
			local u = width*((i-.5)/count-.5)
			if lot.index~=1 and not (entrance and i==2) then
				-- Ground-floor window hood, the first hold from the lane.
				local top = y+(if plain then 3.0 else 2.96)
				lip(s,ctx,wall,u-.72,u+.72,top,.12,.15,"hood",TRIM)
				table.insert(levels,top)
			end
			for level=1,floors do
				local p = y+4.2+(level-1)*3.1
				local terrace = not quarter and vector.dot(n,lane)>.5 and i==2 and level==1
				if terrace then
					-- The balcony rail art draws in front of this window.
					register(s,owner,wall.centre+wall.along*(u-1.15)+wall.n*.75+v(0,p+1.15,0),
						wall.centre+wall.along*(u+1.15)+wall.n*.75+v(0,p+1.15,0),wall.n,.75,"rail")
					table.insert(levels,p+1.15)
				else
					lip(s,ctx,wall,u-.76,u+.76,p+(if plain then .70 else .77),.1,.17,"sill",TRIM)
					table.insert(levels,p+(if plain then .70 else .77))
				end
				lip(s,ctx,wall,u-.72,u+.72,p+(if plain then 2.62 else 2.60),.12,.15,"hood",TRIM)
				table.insert(levels,p+(if plain then 2.62 else 2.60))
			end
		end
		if quarter and entrance and lot.quarter=="harbor" then
			register(s,owner,wall.centre+wall.along*-1.06+wall.n*.45+v(0,y+5.31,0),
				wall.centre+wall.along*1.06+wall.n*.45+v(0,y+5.31,0),wall.n,.46,"rail")
		end
		-- The roof edge: the gutter along a pitched roof's eaves, the
		-- coping of a terrace parapet. Gable ends have nothing to hold.
		local top
		if lot.rise then
			if math.abs(n.x)>.5 then top = lot.top+.07 end
		else
			top = lot.top+(if quarter then .8 else .865)
		end
		if top then
			local out = if lot.rise then .32 else .1
			local half = wall.half-.2
			local o = wall.centre+wall.n*out+v(0,top,0)
			register(s,owner,o-wall.along*half,o+wall.along*half,wall.n,out,"parapet")
			for _,fy in fill(levels,y+2.5,top) do
				course(s,ctx,wall,fy,.14,.2,"band",TRIM)
			end
		end
	end
end

-- Rooftop clutter. Solid pieces come back as boxes for the caller to
-- index (so landing and vaulting know them); the rest joins the mesh.
-- `keep` lists rectangles {x,z,w,d} that must stay clear.
function facade.roof(owner,opts,seed,keep)
	local m = meshOf(owner,opts.x,opts.z)
	local y = opts.rim.top
	local solids = {}
	-- A private generator: rooftop clutter must not shift the city's draws.
	local state = (math.floor(seed)%2147483646)+1
	local function draw()
		state = (state*48271)%2147483647
		return state/2147483647
	end
	local function free(x,z,w,d)
		if math.abs(x-opts.x)+w/2 > opts.w/2-.6 or math.abs(z-opts.z)+d/2 > opts.d/2-.6 then return false end
		if opts.inside then
			for _,q in {{-1,-1},{1,-1},{1,1},{-1,1}} do
				if not opts.inside(x+q[1]*(w/2+.6),z+q[2]*(d/2+.6)) then return false end
			end
		end
		for _,k in keep do
			if math.abs(x-k.x) < (w+k.w)/2+.5 and math.abs(z-k.z) < (d+k.d)/2+.5 then return false end
		end
		table.insert(keep,{x=x,z=z,w=w,d=d})
		return true
	end
	local function spot(w,d)
		for _=1,12 do
			local x = opts.x+(draw()-.5)*(opts.w-w-1.4)
			local z = opts.z+(draw()-.5)*(opts.d-d-1.4)
			if free(x,z,w,d) then return x,z end
		end
		return nil
	end
	-- Condenser units: a solid box with a dark fan grille on top.
	for _=1,if opts.style=="warehouse" then 1 else 3+math.floor(draw()*2) do
		local w,d,h = 1.3,.9,.85
		if draw()<.5 then w,d = d,w end
		local x,z = spot(w+.3,d+.3)
		if x then
			table.insert(solids,{x=x,y=y+h/2,z=z,w=w,h=h,d=d,color="#b8bcb6"})
			cuboid(m,DARK,v(x,y+h+.01,z),v(w*.36,.02,d*.36),.6,.3)
			-- Coolant pipes run to the parapet.
			cuboid(m,METAL,v(x,y+.08,z+d/2+.4),v(.04,.04,.4),.45,.6)
		end
	end
	if opts.style=="hotel" then
		-- A water tank on four legs.
		local x,z = spot(2.4,2.4)
		if x then
			table.insert(solids,{x=x,y=y+1.15+.9,z=z,w=2.1,h=1.8,d=2.1,color="#8a6f58"})
			for _,q in {{-1,-1},{1,-1},{1,1},{-1,1}} do
				cuboid(m,METAL,v(x+q[1]*.9,y+.58,z+q[2]*.9),v(.06,.58,.06),.45,.6)
			end
			cuboid(m,"#6f5846",v(x,y+2.96,z),v(1.12,.06,1.12),.9,0)
		end
	end
	if opts.style=="warehouse" then
		-- Ridge ventilators along the long axis, skylights between them.
		for i=-1,1 do
			local x,z = opts.x+i*opts.w*.28,opts.z
			if free(x,z,1.1,1.1) then
				table.insert(solids,{x=x,y=y+.45,z=z,w=1.1,h=.9,d=1.1,color="#7d8a8b"})
				cuboid(m,DARK,v(x,y+.96,z),v(.62,.06,.62),.5,.4)
			end
			cuboid(m,"#9fb6bb",v(x,y+.05,z+opts.d*.25),v(1.6,.05,2.6),.2,.1)
		end
	end
	if opts.style~="warehouse" then
		-- A roof hatch to stand on, and a glazed skylight.
		local hx,hz = spot(1.1,1.1)
		if hx then
			table.insert(solids,{x=hx,y=y+.3,z=hz,w=.95,h=.6,d=.95,color="#8d9690"})
			cuboid(m,DARK,v(hx,y+.62,hz),v(.42,.02,.42),.6,.3)
		end
		local sx,sz = spot(2.2,1.4)
		if sx then
			cuboid(m,TRIM,v(sx,y+.12,sz),v(1.05,.12,.65),.84,0)
			cuboid(m,"#6f8f96",v(sx,y+.26,sz),v(.95,.03,.55),.15,.2)
		end
	end
	-- Vent stacks and an aerial mast are visual only.
	for _=1,3 do
		local x,z = spot(.5,.5)
		if x then
			local h = .6+draw()*.7
			cuboid(m,METAL,v(x,y+h/2,z),v(.11,h/2,.11),.45,.6)
			cuboid(m,DARK,v(x,y+h+.05,z),v(.17,.05,.17),.6,.3)
		end
	end
	local x,z = spot(.6,.6)
	if x then
		local h = 3.2+draw()*2
		cuboid(m,METAL,v(x,y+h/2,z),v(.035,h/2,.035),.45,.6)
		for k=1,3 do cuboid(m,METAL,v(x,y+h*(.55+k*.13),z),v(.45-k*.1,.02,.02),.45,.6) end
	end
	return solids
end

-- Turn the collected relief of one building into a single mesh entity.
function facade.finish(owner)
	local m = owner.facadeMesh
	if not m or m.count==0 then return nil end
	local parts = {}
	for _,p in m.parts do
		local data = buffer.create(p.n*32)
		buffer.copy(data,0,p.data,0,p.n*32)
		table.insert(parts,{data=data,indices=p.indices,color=p.color,roughness=p.roughness,metal=p.metal})
	end
	table.sort(parts,function(a,b) return a.color<b.color end)
	owner.facadeMesh = nil
	local id = assert(world.mesh(parts,{pos=m.origin,tag="facade",solid=false}))
	owner.facade = id
	return id
end

return facade
