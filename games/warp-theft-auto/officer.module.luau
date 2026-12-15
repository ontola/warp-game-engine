-- Frank's peaked cap and the last two bites of a strawberry ring. These
-- are ordinary shared primitives on the fitted avatar's head and wrists.
local officer = {}
local v = vector.create
local up = v(0,1,0)
local disc,ring = "outline24:0.5","outline24:0.32"
local navy,black,gold = "#243e68","#101c30","#ffce51"
local dough,icing,sugar = "#c77634","#ff639e","#fff1ac"

-- One wardrobe slot per couch seat, shared by the body and its lift-panel
-- hand. The browser may fit fewer distinct faces than there are seats.
function officer.profile(slot)
	if slot==1 then return "partner",0 end
	local _,_,variety=humans.room("local")
	return "local",(if slot==0 then 0 else slot-1)%variety
end

function officer.warm()
	for _,color in {navy,black,gold} do world.warm(disc,{color=color}) end
	world.warm("sphere",{color=navy})
	world.warm("outline4:0.5",{color=gold})
	world.warm("outline8:0.18",{color=gold})
	world.warm("cube",{color=gold})
	world.warm("cube",{color=navy})
	world.warm(ring,{color=dough})
	world.warm(ring,{color=icing})
	world.warm("cube",{color=sugar})
end

local function part(shape,color,pos,size,rot,tag,parent)
	return world.spawn(shape,{pos=pos,size=size,rot=rot,color=color,solid=false,tag=tag},parent)
end

local function cap(pos,yaw,seatId)
	-- Leave room inside the band for the partner's waves.
	local width=if seatId==2 then 1.18 else 1
	local depth=if seatId==2 then .255 else .233
	local root=part(disc,black,pos,v(.191*width,.054,depth),v(0,yaw,0),"duty-cap")
	local parts={root}
	local function add(shape,color,offset,size,rot)
		table.insert(parts,part(shape,color,offset,size,rot,"cap-trim",root))
	end
	add("sphere",navy,v(0,.044,.008),v(.225*width,.093,.268),v(-.12,0,0))
	add(disc,black,v(0,-.025,.102),v(.177*width,.012,.16),v(.21,0,0))
	add(disc,gold,v(0,-.014,0),v(.194*width,.009,depth+.003))
	-- Broad shield over a tapered point, clear of the peak and the crown.
	add("outline4:0.5",gold,v(0,.019,.14),v(.052,.009,.045),v(math.pi/2,0,0))
	add("cube",gold,v(0,.034,.141),v(.052,.032,.011))
	add("cube",navy,v(0,.033,.147),v(.031,.006,.003))
	if seatId==1 then
		-- Sewn 404 on the back of the cap, facing the chase camera.
		add("outline8:0.18",gold,v(0,.007,-.118),v(.021,.004,.03),v(math.pi/2,0,0))
		for _,x in {-.029,.029} do
			add("cube",gold,v(x-.008,.007,-.113),v(.005,.03,.008))
			add("cube",gold,v(x,.005,-.113),v(.022,.005,.008))
			add("cube",gold,v(x+.008,.013,-.113),v(.005,.017,.008))
		end
	end
	return {parts=parts,visible=true}
end

local function show(c,visible)
	if c.visible==visible then return end
	for _,id in c.parts do world.set(id,{visible=visible}) end
	c.visible=visible
end

local function pastry(pos,rot)
	local root=part(ring,dough,pos,v(.152,.042,.152),rot,"donut")
	local glaze=part(ring,icing,v(0,.019,0),v(.156,.024,.156),nil,"icing",root)
	local crumbs={}
	for i=1,5 do
		local a=i*2.4
		local offset=v(math.sin(a)*.049,.032,math.cos(a)*.049)
		crumbs[i]={offset=offset,id=part("cube",sugar,offset,v(.015,.006,.007),v(0,a*2,0),"sprinkle",root)}
	end
	return {root=root,glaze=glaze,crumbs=crumbs}
end

local function smooth(t)
	t=math.clamp(t,0,1)
	return t*t*(3-2*t)
end

local function eat(c,actor,yaw,head,t,seated)
	local forward,left=v(math.sin(yaw),0,math.cos(yaw)),v(math.cos(yaw),0,-math.sin(yaw))
	local shoulder=humans.joint(actor,"shoulder_r")
	local lift=smooth(t/.59)*smooth((2-t)/.55)
	local bite=smooth((t-.54)/.15)*smooth((.99-t)/.20)+smooth((t-1.11)/.17)*smooth((1.57-t)/.17)
	local size=1-.29*smooth((t-.73)/.12)-.71*smooth((t-1.33)/.15)
	local mouth=head-shoulder
	-- The head query is 8 cm above the skull joint. Aim below it and
	-- close the gap between the hands after the first bite.
	local span=.134+.039*size
	local low=if seated then v(.075,-.21,.34) else v(.07,-.32,.29)
	local height=if seated then .19 else .16
	local grip=low*(1-lift)+v(vector.dot(mouth,left)-span*.5,mouth.y-height+.027*bite,
		vector.dot(mouth,forward)+.218-.082*bite)*lift
	humans.set(actor,{pose=if seated then "sit" else "hold",yaw=yaw,grip=grip,support=v(span,0,0),pitch=0,t=0})
	if humans.voice then humans.voice(actor,math.max(bite*.91,lift*.38*math.abs(math.sin(t*16)))) end
	if size<.04 then
		if c.snack then world.remove(c.snack.root); c.snack=nil end
		return
	end
	local centre=(humans.joint(actor,"hand_r")+humans.joint(actor,"hand_l"))*.5+forward*.057+up*.012
	local rot=v(.69-.60*bite,yaw,0)
	if not c.snack then
		if world.capacity()-world.count()<16 then return end
		c.snack=pastry(centre,rot)
	end
	local p=c.snack
	world.set(p.root,{pos=centre,rot=rot,size=v(.152,.042,.152)*size})
	world.set(p.glaze,{pos=up*.019*size,size=v(.156,.024,.156)*size})
	-- The first bite loosens the sprinkles. Keep this deterministic so it
	-- doesn't consume the city's random stream or spawn particle entities.
	for i,crumb in p.crumbs do
		local fall=math.max(0,t-.73-i*.024)
		local pos=if fall>0 then crumb.offset*(1+fall*2)+up*(.28*fall-4.9*fall*fall) else crumb.offset
		world.set(crumb.id,{pos=pos,visible=fall<.32})
	end
end

local function clearSnack(c)
	if c.snack then world.remove(c.snack.root); c.snack=nil end
end

function officer.leave(pop,id)
	local c=pop.caps and pop.caps[id]
	if c then clearSnack(c); show(c,false) end
end

-- Seat zero wears the plain service cap, without Glaze's number.
function officer.fitCap(c,head,yaw,seatId)
	local offset=if seatId==2 then .006 else .024
	local pos=head+up*.025+v(math.sin(yaw),0,math.cos(yaw))*offset
	if not c then
		if world.capacity()-world.count()<16 then return end
		return cap(pos,yaw,seatId)
	end
	world.place(c.parts[1],pos,yaw)
	show(c,true)
	return c
end

function officer.update(pop,seat,actor)
	if not actor or seat.impact or (seat.mode~="walk" and not seat.seatedPos and not seat.traversing) then
		officer.leave(pop,seat.id)
		return
	end
	local meal=seat.donutBreak
	if meal then humans.seated(actor,"hold",meal,0,0,.53) end
	local head=humans.head(actor)
	if not head then officer.leave(pop,seat.id); return end
	local pose=seat.climbPose or seat.boardPose
	local yaw=seat.seatedYaw or (pose and pose.yaw) or (if seat.aiming then seat.view else seat.yaw)+math.pi
	-- Reuse each seat's cap through respawn, vehicle entry and rejoining.
	pop.caps=pop.caps or {}
	local c=officer.fitCap(pop.caps[seat.id],head,yaw,seat.id)
	if not c then return end
	pop.caps[seat.id]=c
	if meal then
		eat(c,actor,yaw,head,math.clamp((meal-.68)*.78,0,2),true)
	elseif (seat.donutTime or 0)>0 and seat.mode=="walk" and not seat.traversing then
		eat(c,actor,yaw,head,2-seat.donutTime)
	else clearSnack(c) end
end

return officer
