-- Seated activities are local to the furnished room. Their clocks belong
-- to the city so changing rigs or leaving and re-entering never restarts one.
local seated = {}
local voice = require("movie_sound")
local v = vector.create
local CASE = {color="#101722",metal=.4}
local GLASS = {color="#78daec",emissive=.35}

function seated.warm()
	if not humans.seated then return end
	world.warm("cube",CASE)
	world.warm("cube",GLASS)
end

local function phone(pieces,anchor)
	local function part(look,size)
		local id=world.spawn("cube",{pos=anchor.pos,size=size,color=look.color,metal=look.metal,
			emissive=look.emissive,visible=false,solid=false,tag="resident_prop"})
		table.insert(pieces,id)
		return id
	end
	return {body=part(CASE,v(.085,.163,.016)),screen=part(GLASS,v(.073,.139,.002))}
end

-- Explicit activity groups sit at the same table. Unnumbered seats can
-- also share a sofa or a boardroom, but never talk through a partition.
local function companions(a,b)
	if a.group then return a.group==b.group end
	if a.role~=b.role or b.pose~="sit" then return false end
	return a.role=="director" or (a.role=="guest" and vector.magnitude(a.pos-b.pos)<2)
end

function seated.assign(anchor,anchors,pieces,i,seed,phase)
	if not humans.seated or anchor.pose~="sit" then return end
	local activity={offset=phase*31}
	if anchor.role=="boss" then activity.mode="cat"; return activity end
	if anchor.role=="designer" or anchor.role=="clerk" then activity.mode="type"; return activity end
	local group={}
	for j,other in anchors do
		if i==j or companions(anchor,other) then table.insert(group,j) end
	end
	if #group>1 then
		activity.group=group
		activity.clock=(seed+group[1]*373)%101
	else
		activity.mode="phone"
		activity.phone=phone(pieces,anchor)
	end
	return activity
end

local function holdingPhone(prop,actor,yaw)
	local hand=actor and humans.joint(actor,"hand_r")
	if hand then
		local forward=v(math.sin(yaw),0,math.cos(yaw))
		local pos=hand+v(0,.069,0)+forward*.054
		local rot=v(.60,yaw,0)
		world.set(prop.body,{visible=true,pos=pos,rot=rot})
		world.set(prop.screen,{visible=true,pos=pos+v(0,.0056,0)-forward*.0083,rot=rot})
		prop.held=true
	elseif prop.held then
		world.set(prop.body,{visible=false})
		world.set(prop.screen,{visible=false})
		prop.held=nil
	end
end

local function conversation(pop,ids,c,s,dt)
	local turn=pop.elapsed/(2.7+.17*(s.clock%7))+s.clock*.137
	local beat=turn%1
	local target,strength=nil,0
	for offset=0,#s.group-1 do
		local j=s.group[1+(math.floor(turn)+offset)%#s.group]
		local other=pop.residents[ids[j]]
		if not other.active or other.panic or other.impact or other.dead then continue end
		if other==c then strength=math.clamp(math.min(beat,.92-beat)*6,0,1)
		else target=other; break end
	end
	if not target then return "rest",0,0 end
	local d=target.pos-c.pos
	local angle=math.atan2(d.x,d.z)-c.yaw
	local yaw=math.clamp(math.atan2(math.sin(angle),math.cos(angle)),-1.30,1.30)
	local previous=s.gaze or yaw
	s.gaze=previous+(yaw-previous)*math.min(1,dt*6)
	return "chat",s.gaze,strength*strength*(3-2*strength)
end

function seated.address(scene)
	-- The visitor is on the right, the cat on the opposite knee. Follow
	-- the camera down to Gnocchi just before the cat replies.
	local turn=0
	if scene.line==3 then
		turn=math.clamp((scene.at-scene.duration+1.25)/.86,0,1)
	elseif scene.line==4 then
		turn=math.clamp((scene.duration-scene.at)/.54,0,1)
	end
	turn=turn*turn*(3-2*turn)
	local speaking=scene.asking or scene.line==1 or scene.line==3 or scene.line==5
	local visitor=scene.visitorYaw or -.21
	return (visitor+(.46-visitor)*turn)*scene.bars,if speaking then voice.level(scene) else 0
end

function seated.tick(pop,interiors,dt)
	if not humans.seated then return end
	for room,ids in pop.rooms do
		for i,id in ids do
			local s=interiors.activities[room][i].seat
			if not s then continue end
			local c=pop.residents[id]
			local actor=c.active and c.pose=="sit" and not c.panic and not c.impact
				and not c.dead and not c.externalPose and pop.pedestrians.active[id]
			if actor then
				local mode,yaw,speaking=s.mode,0,0
				if s.group then mode,yaw,speaking=conversation(pop,ids,c,s,dt) end
				if mode=="cat" and pop.scene and pop.scene.room==room then
					yaw,speaking=seated.address(pop.scene)
				end
				humans.seated(actor,mode,pop.elapsed+s.offset,yaw,speaking,.51)
			end
			if s.phone then holdingPhone(s.phone,actor,c.yaw) end
		end
	end
end

return seated
