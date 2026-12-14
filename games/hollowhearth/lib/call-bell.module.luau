-- Each stage keeps its own school bell, hanging from a painted wooden bracket.
local M = {encoreX=11.5}
local paintSurface = 91
local v = vector.create
local bells = {}
local ribbons = {"#bf5047","#5868a0","#418889","#966b9d","#679052","#ce7d7a","#b75540","#48788c"}
local wood, shadow, brass, honey, cream = "#976345","#624944","#d6a64f","#f0c868","#f8dc95"

-- The silhouettes below are star-shaped; their fan stays inside the cut.
local function cut(parts, color, pts, depth, centreX, centreY)
	local p = parts[color]
	if not p then
		p = {positions={}, normals={}, indices={}, color=color, roughness=1, surface=paintSurface}
		parts[color]=p
	end
	local x,y=0,0
	for i=1,#pts,2 do x+=pts[i] y+=pts[i+1] end
	local n=#pts//2
	x,y=centreX or x/n,centreY or y/n
	local base=#p.positions+1
	table.insert(p.positions,v(x,y,depth))
	table.insert(p.normals,v(0,0,1))
	local area=0
	for i=0,n-1 do
		local j=(i+1)%n
		area+=pts[2*i+1]*pts[2*j+2]-pts[2*j+1]*pts[2*i+2]
		table.insert(p.positions,v(pts[2*i+1],pts[2*i+2],depth))
		table.insert(p.normals,v(0,0,1))
	end
	for i=0,n-1 do
		local a,b=base+1+i,base+1+(i+1)%n
		table.insert(p.indices,base)
		table.insert(p.indices,if area>0 then a else b)
		table.insert(p.indices,if area>0 then b else a)
	end
end

local function disc(parts,color,x,y,rx,ry,z)
	local p={}
	for i=0,9 do local a=i*.2*math.pi table.insert(p,x+rx*math.cos(a)) table.insert(p,y+ry*math.sin(a)) end
	cut(parts,color,p,z,x,y)
end

local function mesh(parts)
	local layers={}
	for _,p in parts do table.insert(layers,p) end
	local id,err=world.mesh(layers,{visible=false,solid=false,tag="guardian-bell"})
	assert(id,err)
	return id
end

local function stand(dye)
	local p={}
	cut(p,shadow,{-.74,0,-.52,0,-.51,2.38,-.57,2.47,-.71,2.41},0)
	cut(p,wood,{-.72,.025,-.58,.025,-.57,2.36,-.62,2.45,-.72,2.38},.013)
	cut(p,"#c18a57",{-.68,.18,-.64,.24,-.62,1.12,-.66,.94},.024)
	cut(p,wood,{-.62,1.76,-.55,1.70,.022,2.31,-.08,2.35},.03)
	cut(p,shadow,{-.82,2.31,-.76,2.48,.23,2.47,.31,2.37,.19,2.29},.035)
	cut(p,"#b98453",{-.80,2.36,-.73,2.49,.22,2.48,.28,2.40,.17,2.35},.043)
	-- A narrow fishtail pennant lives beside the bell, clear of its silhouette.
	cut(p,dye,{-.71,1.42,-.49,1.41,-.49,.85,-.60,.95,-.74,.81},.055,-.61,1.15)
	disc(p,brass,-.65,2.40,.041,.045,.054)
	return mesh(p)
end

local function bell(dye)
	local p={}
	-- A folded grosgrain loop, asymmetrical tails and a visible brass clapper.
	cut(p,dye,{-.075,.045,.068,.036,.10,-.27,.018,-.22,-.07,-.30,-.115,-.18},.021)
	cut(p,dye,{.023,-.15,.095,-.14,.20,-.29,.135,-.265,.107,-.34},.023)
	disc(p,shadow,.020,-.84,.105,.118,.008)
	disc(p,honey,.003,-.83,.078,.088,.022)
	local rows={{-.20,.095},{-.245,.178},{-.34,.239},{-.47,.256},{-.59,.304},{-.674,.390},{-.719,.452}}
	for i=1,#rows-1 do
		local a,b=rows[i],rows[i+1]
		cut(p,brass,{-a[2],a[1],a[2],a[1],b[2],b[1],-b[2],b[1]},.04)
	end
	cut(p,honey,{-.174,-.28,-.075,-.243,-.13,-.45,-.208,-.614,-.295,-.647,-.226,-.50},.052,-.17,-.44)
	cut(p,"#ad773f",{.102,-.26,.205,-.32,.227,-.46,.302,-.605,.205,-.57,.14,-.43},.054)
	cut(p,shadow,{-.454,-.713,-.38,-.776,.28,-.79,.455,-.735,.41,-.694},.057)
	cut(p,honey,{-.45,-.70,-.34,-.67,.31,-.681,.457,-.719,.35,-.743,-.305,-.738},.063)
	cut(p,cream,{-.351,-.693,-.095,-.685,.038,-.695,-.255,-.707},.072)
	disc(p,cream,-.036,-.205,.047,.044,.071)
	return mesh(p)
end

local function star(dye, won)
	local p, points={},{}
	for i=0,9 do
		local a=math.pi*(.48+i*.2)
		local r=if i%2==0 then .142 else .066
		table.insert(points,math.cos(a)*r)
		table.insert(points,math.sin(a)*r)
	end
	cut(p,if won then "#f5c655" else dye,points,0,0,0)
	cut(p,if won then "#fff0a2" else "#e2d0b1",{-.10,.03,-.023,.038,.007,.13,.017,.041,-.015,.009},.011)
	return mesh(p)
end

-- The turquoise encore bell hangs on the right, clear of the raised
-- ledges and forge vents. Precut the two small pieces for each stage so
-- switching a mod on during play only changes their visibility.
local function encore()
	local post,chime={},{}
	local ink,mint,coral="#383249","#97f0cf","#e95853"
	cut(post,ink,{.48,0,.70,0,.73,2.52,.46,2.58},0)
	cut(post,wood,{.51,0,.62,0,.63,2.51,.49,2.55},.01)
	cut(post,ink,{-.24,2.32,.81,2.35,.76,2.56,-.30,2.53},.02)
	cut(post,coral,{-.21,2.38,.75,2.40,.74,2.51,-.24,2.49},.03)
	cut(post,honey,{.46,2.44,.60,2.30,.72,2.46,.57,2.59},.04)
	cut(chime,coral,{-.08,0,.08,0,.13,-.31,-.17,-.28},0)
	cut(chime,honey,{0,-.7,.16,-1.03,0,-1.27,-.15,-1.04},0)
	cut(chime,ink,{-.5,-.94,.50,-.93,.28,-.35,.05,-.18,-.21,-.29},.01)
	cut(chime,"#249e9b",{-.43,-.86,.42,-.87,.23,-.37,.04,-.24,-.17,-.32},.02)
	cut(chime,mint,{-.35,-.84,-.19,-.84,.01,-.30,-.14,-.38},.03)
	cut(chime,cream,{-.49,-.86,.48,-.83,.52,-.93,-.52,-.96},.04)
	return {stand=mesh(post),bell=mesh(chime)}
end

function M.init(clock: number?)
	paintSurface = 88 + (clock or 3)
	table.clear(bells)
	for id,dye in ribbons do
		bells[id]={stand=stand(dye),bell=bell(dye),dim=star("#877969",false),gold=star(dye,true),encore=encore()}
	end
end

function M.show(stage)
	local b=bells[stage.id]
	local x,y=stage.x-7.55,stage.y
	if b.x==x and b.y==y then return end
	b.x,b.y=x,y
	world.set(b.stand,{pos=v(x,y,-.28),visible=true})
	world.set(b.bell,{pos=v(x,y+2.38,-.20),visible=true})
	local emblem = v(x-.603,y+1.16,-.16)
	world.set(b.dim,{pos=emblem,visible=not b.won})
	world.set(b.gold,{pos=emblem,visible=b.won==true})
end

local function sway(b,t,fighting,phase)
	if fighting and not b.fighting then b.rang=t end
	b.fighting=fighting
	local swing=.017*math.sin(t*1.6+phase)
	if b.rang then
		local age=t-b.rang
		if age<2.8 then swing+=.46*math.exp(-1.65*age)*math.sin(age*12) else b.rang=nil end
	end
	world.set(b.bell,{rot=v(0,0,swing)})
end

function M.encore(stage,t:number,fighting:boolean)
	local b=bells[stage.id].encore
	if not stage.challenges then
		if b.visible then
			world.set(b.stand,{visible=false})
			world.set(b.bell,{visible=false})
			b.visible,b.fighting,b.rang=false,false,nil
		end
		return
	end
	if not b.visible then
		local x,y=stage.x+M.encoreX,stage.y
		world.set(b.stand,{pos=v(x,y,-.28),visible=true})
		world.set(b.bell,{pos=v(x,y+2.38,-.20),visible=true})
		b.visible=true
	end
	sway(b,t,fighting,-stage.id)
end

function M.tick(stage,t:number,cleared:boolean,fighting:boolean)
	M.show(stage)
	local b=bells[stage.id]
	if cleared ~= b.won then
		b.won=cleared
		world.set(b.dim,{visible=not cleared})
		world.set(b.gold,{visible=cleared})
	end
	sway(b,t,fighting,stage.id)
end

return M
