-- A reaction shot over the arrested player's left shoulder. Keep both
-- actors in the street so a second player sees the same hand contact.
local constable=require("constable")
local cruiser=require("cruiser")
local v=vector.create
local up=v(0,1,0)
local shot={duration=2.1}

local function ease(t)
	t=math.clamp(t,0,1)
	return t*t*(3-2*t)
end

local function frame(unit,id,head,contact,forward,left,t)
	-- Stay just above the hand, under the peak of the cap. A slow push
	-- brings the face forward once the hand settles. Preserve the width
	-- of the two-shot on a narrow split without clipping the officer.
	local push=ease((t-.18)/1.62)
	local _,_,w,h=hud.view(id)
	local aspect=math.max(w,1)/math.max(h,1)
	local face=head+forward*.074-up*.093
	local eye=unit.pos+forward*(1.015-.065*push)-left*(.61-.045*push)
	eye=v(eye.x,contact.y+.085,eye.z)
	local delta=face-eye
	local depth=vector.magnitude(delta)
	local height=math.max(.483-.045*push,.69/aspect)
	local angle=math.atan2(vector.dot(delta,left),vector.dot(delta,forward))-.135
	local aim=forward*math.cos(angle)+left*math.sin(angle)
	local slope=(delta.y-.145*height)/depth
	local fov=math.deg(2*math.atan(.5*height/depth))
	camera.set(id,{pos=eye,target=eye+aim+up*slope,fov=fov,near=.18})
	if not unit.cut then
		if camera.cut then camera.cut(id) end
		unit.cut=true
	end
end

function shot.tick(fleet,p,actor,t)
	local u=fleet.internalAffairs
	local car=fleet.vehicles[u.index]
	if car then cruiser.update(car,true) end
	if not actor then return end
	if not u.start then
		u.start=u.pos
		u.yaw=p.yaw
	end
	local forward=v(math.sin(u.yaw),0,math.cos(u.yaw))
	local left=v(forward.z,0,-forward.x)
	local shoulder=humans.joint(actor,"shoulder_l")
	local eyes=humans.head(actor)
	local settle=p.pos-forward*.49
	local step=ease(t/.32)
	u.pos=u.start+(settle-u.start)*step
	local blend=constable.prepare+(1-constable.prepare)*math.clamp((t-.12)/.51,0,1)
	local head,contact=constable.pat(u.cop,u.pos,u.yaw,forward,left,shoulder,eyes,blend)
	u.key=head+forward*.95-left*.55+up*.04
	u.rim=head-forward*.6+left*.42+up*.31
	if t>=.13 then frame(u,p.id,head,contact,forward,left,t) end
end

return shot
