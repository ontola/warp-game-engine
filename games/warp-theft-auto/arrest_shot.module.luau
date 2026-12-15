-- A reaction shot over the arrested player's left shoulder. Keep both
-- actors in the street so a second player sees the same hand contact.
local constable=require("constable")
local cruiser=require("cruiser")
local audio=require("movie_sound")
local util=require("kit/util")
local v=vector.create
local up=v(0,1,0)
local approach=1.45
-- Leave a beat for the hand to settle during the greeting, then let
-- the whole sentence finish before the fade. Also read by bake_movie_audio.py.
local voiceAt=1.62
local voiceDuration=4.05
local greeting={
	arrest_frank="Sorry, Frank.",
	arrest_officer="Sorry, officer.",
}
-- Both recorded takes keep a breath before "I've gotta".
local pause=1.60
local explanation="I've gotta take you to see the commissioner."
local shot={duration=voiceAt+voiceDuration+1.25}

local function cue(id)
	return if id==1 then "arrest_frank" else "arrest_officer"
end

function shot.subtitle(id,t)
	local at=t-voiceAt
	if at<0 or at>=voiceDuration then return nil end
	return if at<pause then greeting[cue(id)] else explanation
end

local function ease(t)
	t=math.clamp(t,0,1)
	return t*t*(3-2*t)
end

-- Orbit around the pair from the player's actual camera. A straight
-- interpolation can run through their heads when coming from behind.
local function glide(entry,focus,eye,target,fov,t)
	local u=ease(t/approach)
	local a,b=entry.pos-focus,eye-focus
	local start=math.atan2(a.x,a.z)
	local yaw=start+util.angle_diff(math.atan2(b.x,b.z),start)*u
	local radius=math.sqrt(a.x*a.x+a.z*a.z)
	local finish=math.sqrt(b.x*b.x+b.z*b.z)
	local distance=util.lerp(radius,finish,u)
	local y=util.lerp(a.y,b.y,u)+.24*math.sin(math.pi*u)
	local pos=focus+v(math.sin(yaw)*distance,y,math.cos(yaw)*distance)
	local aim=entry.pos+vector.normalize(entry.target-entry.pos)*vector.magnitude(a)
	return pos,util.lerp(aim,target,u),util.lerp(entry.fov,fov,u),util.lerp(entry.near,.18,u)
end

local function frame(unit,id,head,contact,forward,left,t)
	-- Stay just above the hand, under the peak of the cap. A slow push
	-- brings the face forward once the hand settles. Preserve the width
	-- of the two-shot on a narrow split without clipping the officer.
	local push=ease((t-approach)/2.05)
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
	local target=eye+aim+up*slope
	local near=.18
	if t<approach then
		eye,target,fov,near=glide(unit.entry,unit.focus,eye,target,fov,t)
	end
	camera.set(id,{pos=eye,target=target,fov=fov,near=near})
end

function shot.tick(fleet,p,actor,t)
	local u=fleet.internalAffairs
	local car=fleet.vehicles[u.index]
	if car then cruiser.update(car,true) end
	local at=t-voiceAt
	if at>=0 and at<voiceDuration then
		local clip=cue(p.id)
		audio.play(u,clip)
		humans.voice(u.cop.actor,audio.clipLevel(clip,at))
	end
	if not actor then return end
	if not u.start then
		u.start=u.pos
		u.yaw=p.yaw
		u.focus=(p.pos+u.start)*.5+up*1.52
	end
	local forward=v(math.sin(u.yaw),0,math.cos(u.yaw))
	local left=v(forward.z,0,-forward.x)
	local shoulder=humans.joint(actor,"shoulder_l")
	local eyes=humans.head(actor)
	local settle=p.pos-forward*.49
	local step=ease(t/.82)
	u.pos=u.start+(settle-u.start)*step
	local blend=constable.prepare+(1-constable.prepare)*math.clamp((t-1.04)/.81,0,1)
	local head,contact=constable.pat(u.cop,u.pos,u.yaw,forward,left,shoulder,eyes,blend)
	u.key=head+forward*.95-left*.55+up*.04
	u.rim=head-forward*.6+left*.42+up*.31
	frame(u,p.id,head,contact,forward,left,t)
end

return shot
