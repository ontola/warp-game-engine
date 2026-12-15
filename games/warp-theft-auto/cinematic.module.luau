-- The player's normal rig keeps tracking behind the lounge shots so the
-- last move can meet it at the exact view the player left.
local audio = require("movie_sound")
local util = require("kit/util")
local cinematic = {}
local v = vector.create
local fade = .60
-- Negative scene time is the hearing's silent establishing shot and
-- opening question. Both stories keep the same five timed dialogue cues.
local catStart,questionAt=-4.95,-2.0
-- Speaker, full line, slot length, optional second-sentence cue during
-- the recorded pause. Let the punchline land with the actor's delivery.
local lines = {
	{"Don Biscotti", "I needed the best in the business. So I sent for you.", 4.35, 2.58},
	{"You", "All this for a parking space?", 2.60},
	{"Don Biscotti", "His parking space. Gnocchi owns the tower.", 3.60, 2.06},
	{"Gnocchi", "Mrrp.", 1.45},
	{"Don Biscotti", "Take my chopper from the roof. Stop the Ravioli Club on their ship, then at their clubhouse!", 6.65, 2.48},
}
local ending = fade
for _,line in lines do
	line.start = ending
	ending += line[3]
end

local function ease(t)
	t = math.clamp(t,0,1)
	return t*t*(3-2*t)
end

-- The couch is 1.70 m beyond the marker on the rug. Keep both cameras on
-- one side of the line between the actors, including a sideways lift exit.
-- A small lead into each reverse shot lets us see the listener's reaction.
local couch = v(1.70,0,0)
local invitation = lines[1].start+2.50
local reaction = lines[2].start-.22
local reply = lines[3].start-.20

-- A small arc in front of the couch keeps the Don looking into frame
-- from the right. Follow his glance down just before Gnocchi answers.
-- Time, eye and focus relative to the seat, vertical FOV.
local shots = {
	{invitation,          v(-2.74,1.39, .36), v(-.20,1.06,-.06), 33},
	{reaction,            v(-2.48,1.29, .13), v(-.20,1.06,-.05), 34},
	{reply,               v(-2.38,1.43,-.32), v(-.20,1.08,-.06), 35},
	{lines[4].start-1.16, v(-2.42,1.32,-.15), v(-.20,1.06,-.03), 34},
	{lines[4].start+.06,  v(-1.57,1.11, .33), v(-.42, .76, .07), 26},
	{lines[5].start-.39,  v(-1.53,1.09, .38), v(-.42, .76, .08), 26},
	{lines[5].start+.67,  v(-2.67,1.26, .44), v(-.19,1.07,-.09), 35},
	{ending,              v(-2.39,1.33, .12), v(-.17,1.08,-.06), 34},
}

local function frame(s,p,actor,forward,side,shot)
	local t=s.out or s.t
	local origin=s.mark+couch
	local _,_,w,h=hud.view(s.id)
	local aspect=math.max(w,1)/math.max(h,1)
	if s.hearing and t<invitation then
		-- Hold on Gnocchi, then widen to include the commissioner. Land on
		-- the first host camera by the time the report reaches its second line.
		local pull=ease((t-catStart-.78)/(questionAt-catStart-.78))
		local drift=ease((t-questionAt)/(invitation-questionAt))
		local eye=origin+util.lerp(v(-1.28,.94,.24),util.lerp(v(-2.87,1.34,.38),shots[1][2],drift),pull)
		local target=origin+util.lerp(v(-.444,.812,.14),util.lerp(v(-.20,1.075,0),shots[1][3],drift),pull)
		local depth=vector.magnitude(target-eye)
		local width=util.lerp(.34,1.22,pull)
		local fov=math.max(23+10*pull,math.deg(2*math.atan(width/(2*aspect*depth))))
		return eye,target,fov,depth*.49
	end
	if shot=="company" then
		-- Line up the whole entourage under XIII, even on a narrow split.
		-- Frame at the guards' plane, 85 cm in front of their seated host.
		local u=ease(t/invitation)
		local depth=4.72-.54*u
		local height=1.09-.09*u
		local extent=math.max(1.57,(3.03-.17*u)/aspect)
		local eye=origin+v(-depth-.85,height,0)
		-- Keep the central aisle in front of this lens's near plane.
		-- The floor remains visible below the guards in portrait views.
		local near=math.min(2.42,(height-.07)*depth/(.78*extent))
		return eye,origin+v(0,height,0),math.deg(2*math.atan(extent/depth)),near
	end
	if shot=="visitor" then
		local u=ease((t-reaction)/(reply-reaction))
		-- Use the actual avatar's fitted height. Hold it over the line so
		-- breathing and head movements stay within a steady composition.
		if not s.face then
			local head=actor and humans.head(actor)
			s.face=if head then head-p.pos else v(0,1.58,0)
		end
		local face=p.pos+s.face
		return face+forward*(1.60-.16*u)+side*(.70-.14*u)-v(0,.10-.04*u,0),
			face-side*.10-v(0,.07,0), 36-2*u, .83
	end
	local i=2
	while i<#shots and t>shots[i][1] do i+=1 end
	local a,b=shots[i-1],shots[i]
	local u=ease((t-a[1])/(b[1]-a[1]))
	local eye=origin+util.lerp(a[2],b[2],u)
	local target=origin+util.lerp(a[3],b[3],u)
	local fov=util.lerp(a[4],b[4],u)
	return eye,target,fov,vector.magnitude(target-eye)*.49
end

local function shoot(s,p,actor,dt)
	local yaw=util.yaw_to(s.mark+couch-p.pos)
	local forward,side=util.forward(yaw),util.right(yaw)
	-- Turn the character, leaving the player's own camera heading intact.
	p.walk.yaw=util.turn_towards(p.walk.yaw,yaw,dt*6)
	p.yaw=p.walk.yaw
	s.visitorYaw=math.clamp(math.atan2(-forward.z,forward.x),-1.1,-.20)
	local t=s.out or s.t
	local shot=if t<invitation then "company" elseif t>=reaction and t<reply then "visitor" else "host"
	if s.hearing and t<invitation then shot=if t<questionAt then "cat" else "host" end
	local eye,target,fov,near=frame(s,p,actor,forward,side,shot)
	local f=s.bars
	if f<1 then
		-- Enter and leave over the shoulder, above the walker's head.
		-- Interpolate heading on the shorter arc so a backwards exit never
		-- sends the focus point through the lens.
		local rig=p.cam
		local old=rig.target-rig.pos
		local new=target-eye
		local yaw=math.atan2(old.x,old.z)
		local delta=math.atan2(new.x,new.z)-yaw
		yaw+=math.atan2(math.sin(delta),math.cos(delta))*f
		local len=vector.magnitude(old)
		local reach=vector.magnitude(new)
		local pitch=math.asin(old.y/len)*(1-f)+math.asin(new.y/reach)*f
		local ray=v(math.sin(yaw)*math.cos(pitch),math.sin(pitch),math.cos(yaw)*math.cos(pitch))
		local shoulder=v(p.pos.x+.74,p.pos.y+2.55,p.pos.z+.42)
		eye=rig.pos*(1-f)^2+shoulder*(2*f*(1-f))+eye*f*f
		target=eye+ray*(len+(reach-len)*f)
		fov=rig.fov+(fov-rig.fov)*f
	end
	camera.set(s.id,{pos=eye,target=target,fov=fov,near=util.lerp(.05,near,f^4)})
	if shot~=s.shot and s.shot~="cat" and camera.cut then camera.cut(s.id) end
	s.shot=shot
end

function cinematic.start(id,building,mark,count)
	local s={id=id,room=building,mark=mark,t=0,line=0,at=0,duration=fade,bars=0,shot="company"}
	if count then
		local chief="Commissioner Biscotti"
		s.t,s.shot,s.bars=catStart,nil,1
		s.question={chief,"You know why you're here, son?"}
		s.hearing={
			{chief,if count==0 then "My own officers had to arrest you. The press is all over this."
				else "You killed "..count..(if count==1 then " person." else " people.").." The press is all over this.", 2.25},
			{if id==1 then "Frank Glaze" else "Officer "..(403+id),"Are they using my good photo?"},
			{chief,"Everybody has a bad day. But heads have to roll.",1.8},
			{"Gnocchi","Mrrp."},
			{chief,"Two days of paid leave. Now get out of my office.",3.1},
		}
	end
	return s
end

-- Only the participant gives up their controls. Keep the scene reference
-- across story selection so a different player can safely leave dispatch.
function cinematic.input(state,input)
	local s=state.job.intro and state.job.intro.scene
	if not s or s.done then return end
	local cmd=input[s.id]
	if cmd and cmd.pressed and cmd.pressed.north and not s.out then
		s.out,s.exit=s.t,.30
	end
	input[s.id]={}
	return s
end

function cinematic.tick(state,s,dt)
	if not s then return end
	local p=state.fleet.players[s.id]
	if state.story or not state.job.intro or state.job.intro.scene~=s
		or not p or p.impact or p.respawnIn or p.bot or p.building~=s.room then
		if p and not p.bot then camera.set(s.id,{near=.05}) end
		audio.stop(s)
		s.done,s.cancelled=true,true
		return
	end
	s.t+=dt
	if s.t>=ending and not s.out then s.out,s.exit=ending,fade end
	if s.out and s.t>=s.out+s.exit then
		camera.set(s.id,{near=.05})
		audio.stop(s)
		s.done=true
		return
	end
	s.line,s.asking=0,false
	if not s.out then
		if s.hearing and s.t>=questionAt and s.t<lines[1].start then
			s.asking,s.at,s.duration=true,s.t-questionAt,lines[1].start-questionAt
		end
		for i,line in lines do
			if s.t<line.start then break end
			s.line,s.at,s.duration=i,s.t-line.start,line[3]
		end
	end
	if not s.hearing then audio.tick(s,dt) end
	local actor=state.population.avatars[s.id]
	if s.line==2 and actor and humans.voice then humans.voice(actor,audio.level(s)) end
	s.bars=(if s.hearing then 1 else ease((s.out or s.t)/fade))*(if s.out then 1-ease((s.t-s.out)/s.exit) else 1)
	shoot(s,p,actor,dt)
end

function cinematic.draw(s,x,y,w,h)
	-- The office is streamed on the tick after relocation. Keep the
	-- final black frame until the close-up is ready, then cut straight in.
	if s.hearing and s.t==catStart then
		hud.box(x,y,w,h,{0,0,0,1})
		return
	end
	local scale=math.clamp(math.min(h/610,w/680),.46,2)
	local bar=math.max(h*.072,36*scale)
	local base=math.max(h*.14,90*scale)
	local ink,brass="#fff7e6","#efc071"
	local bg="#08141af8"
	hud.box(x,y,w,bar*s.bars,bg)
	hud.box(x,y+h-base*s.bars,w,base*s.bars,bg)
	if s.bars>.85 then
		local top=y+(bar-15*scale)*.5
		hud.text(if s.hearing then "INTERNAL AFFAIRS   /   13" else "MERIDIAN TOWER   /   13",x+18*scale,top,{color=brass,size=15*scale})
	end
	if s.asking or s.line>0 then
		local line=if s.asking then s.question elseif s.hearing then s.hearing[s.line] else lines[s.line]
		local caption=line[2]
		local cue=if s.hearing then line[3] else line[4]
		if cue then
			local first,second=string.match(caption,"^(.-%.) (.+)$")
			caption=if s.at<cue then first else second
		end
		local size=21*scale
		local rows,row={},""
		for word in string.gmatch(caption,"%S+") do
			local nextRow=if row=="" then word else row.." "..word
			if row~="" and hud.measure(nextRow,size)>w*.90 then
				table.insert(rows,row)
				row=word
			else row=nextRow end
		end
		table.insert(rows,row)
		local top=y+h-(base+(22+#rows*25)*scale)*.5
		hud.text(string.upper(line[1]),x,top,{align="center",width=w,size=15*scale,color=brass})
		for i,label in rows do
			hud.text(label,x,top+(21+(i-1)*25)*scale,{align="center",width=w,size=size,color=ink})
		end
	end
end

return cinematic
