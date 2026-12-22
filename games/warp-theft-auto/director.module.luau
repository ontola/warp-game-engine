-- Mission shots: short camera sequences with letterbox bars, a title
-- card and a real lens. Each viewer runs their own copy, so one player
-- can skip while a partner keeps watching. The player's rig keeps
-- tracking underneath, and the last shot hands back to it: a short
-- blend when the shot ends nearby, a clean cut when it ends across town or
-- on the far side of the player.
local util=require("kit/util")
local v=vector.create
local director={}
local BARS=.42
local BLEND=.8
local CITY={tag="city"}
-- Older Club hosts have no lens on camera.set: keep the shots, skip the blur.
local LENS=camera.warm_lens~=nil
local function lensOff(id) if LENS then camera.set(id,{f_stop=0,near=.05}) else camera.set(id,{near=.05}) end end
function director.warm() if LENS then camera.warm_lens() end end

local function ease(t)
	t=math.clamp(t,0,1)
	return t*t*(3-2*t)
end
director.ease=ease

-- Keep a lens out of walls: pull it in towards the subject when the city
-- is in the way. A shot never looks at the back of a facade.
function director.clear(focus,eye,margin)
	local ray=eye-focus
	local len=vector.magnitude(ray)
	if len<.01 then return eye end
	local hit=world.raycast(focus,ray,len,CITY)
	if hit then return focus+ray*(math.max(.4,hit.distance-(margin or .35))/len) end
	return eye
end

local function runs(state)
	state.director=state.director or {}
	return state.director
end

local function eligible(state,id)
	local p=state.fleet.players[id]
	if not p or p.bot or p.respawnIn or p.donutBreak or p.cuffed or p.inLift then return false end
	local job=state.job
	if job.review==id or job.wanted==id then return false end
	local intro=job.intro
	if intro and intro.scene and intro.scene.id==id and not intro.scene.done then return false end
	return true
end

-- spec: {name, shots={{len, cut?, frame=function(u,t,p) -> shot}}, card?,
-- viewers?, back?}. A shot is {eye, target, fov, f_stop?, focus?, film?}.
-- card: {kicker, title, line, at, len, style}. Returns the length played.
function director.play(state,spec)
	-- Logic tests and anyone who wants straight play set state.cutscenes=false.
	if state.cutscenes==false then return 0 end
	local total=0
	for _,s in spec.shots do total+=s.len end
	if total<=0 then return 0 end
	local list=runs(state)
	local played=false
	local ids=spec.viewers
	if not ids then
		ids={}
		for _,pl in players.list() do if not pl.bot then table.insert(ids,pl.id) end end
	end
	for _,id in ids do
		if not eligible(state,id) then continue end
		list[id]={spec=spec,t=0,total=total,shot=0,id=id}
		played=true
	end
	if played and spec.lines then sound.play("radio_click",{db=-13}) end
	if played and spec.sound then sound.play(spec.sound,{db=spec.db or -6}) end
	return if played then total else 0
end

function director.active(state,id)
	local r=state.director and state.director[id]
	return r~=nil and not r.done
end

-- True while every player at the couch is watching a film. Floating
-- objective and rival markers stay out of those frames.
function director.everyone(state)
	local any=false
	for _,p in state.fleet.players do
		if p.bot then continue end
		if not director.active(state,p.id) then return false end
		any=true
	end
	return any
end

function director.stopAll(state)
	if not state.director then return end
	for id,r in state.director do
		if state.fleet.players[id] then lensOff(id) end
	end
	state.director={}
end

-- Freeze the viewer's controls. A driver brakes, a pilot hovers on the
-- height assist. F / Y skips straight to the hand-back.
function director.input(state,input)
	if not state.director then return end
	for id,r in state.director do
		local cmd=input[id]
		if cmd and cmd.pressed and cmd.pressed.north and not r.skip and r.t>.35 then
			r.skip=true
			r.t=math.max(r.t,r.total-BLEND*.6)
		end
		local p=state.fleet.players[id]
		input[id]=if p and p.mode=="drive" then {held={aim=true}} else {}
	end
end

local function rig(p)
	local c=p.cam
	if c and c.pos and c.target then return c.pos,c.target,c.fov or 60 end
	return nil
end

local function shotAt(r,p)
	local spec=r.spec
	local t,start=r.t,0
	for i,s in spec.shots do
		if t<start+s.len or i==#spec.shots then
			local u=math.clamp((t-start)/s.len,0,1)
			local shot=s.frame(u,t-start,p)
			shot.key=s.key
			-- A breath of handheld drift keeps a held frame alive.
			local reach=vector.magnitude(shot.target-shot.eye)
			local k=(s.drift or .0035)*reach
			shot.target+=v(math.sin(t*1.3)+.5*math.sin(t*2.9+1),.8*math.sin(t*1.7+2)+.4*math.sin(t*3.7),math.sin(t*1.1+4))*k
			return i,shot
		end
		start+=s.len
	end
end

function director.tick(state,dt)
	if not state.director then return end
	for id,r in state.director do
		local p=state.fleet.players[id]
		if r.done or not eligible(state,id) then
			if p and not p.bot then lensOff(id) end
			state.director[id]=nil
			continue
		end
		r.t+=dt
		if r.t>=r.total then
			-- Hand back exactly what the rig would have shown this tick.
			local eye,target,fov=rig(p)
			if eye then camera.set(id,{pos=eye,target=target,fov=fov}) end
			lensOff(id)
			if not r.blended then camera.cut(id) end
			state.director[id]=nil
			continue
		end
		local i,s=shotAt(r,p)
		if not s then continue end
		local eye,target,fov=s.eye,s.target,s.fov or 40
		local f_stop,focus=s.f_stop or 0,s.focus or vector.magnitude(s.target-s.eye)
		-- The last moments travel back to the player's own view. Only
		-- blend when the two are close; across town a cut reads better.
		local left=r.total-r.t
		local reye,rtarget,rfov=rig(p)
		-- From a face to the view behind that head, a blend would fly
		-- straight through it. That also takes a cut.
		local facing=reye and vector.dot(util.flat(eye-target),util.flat(reye-target))<0
		if left<BLEND and reye and (r.blended or not facing and vector.magnitude(reye-eye)<(r.spec.blendRange or 28)) then
			local e=ease(1-left/BLEND)
			eye,target,fov=util.lerp(eye,reye,e),util.lerp(target,rtarget,e),util.lerp(fov,rfov,e)
			-- Stop the lens down as the view returns: a higher f-number is sharper.
			if f_stop>0 then f_stop=math.min(64,f_stop/math.max(1-e,.04)) end
			r.blended=true
		end
		local shot={pos=eye,target=target,fov=fov,near=s.near or .12}
		if LENS then shot.f_stop,shot.focus,shot.film=f_stop,focus,s.film or 36 end
		camera.set(id,shot)
		r.lamps=nil
		if s.key then
			local back=vector.normalize(util.flat(s.eye-s.target))
			local side=v(back.z,0,-back.x)
			-- Daylight needs a strong fill. The same lamp would burn out a
			-- face at night, when the exposure opens up.
			local level=s.key*(1-.95*state.clock.lampLevel)
			r.lamps={
				{pos=s.target+back*.95+side*.5+v(0,.02,0),color="#fff0db",intensity=68000*level,range=2.8},
				{pos=s.target-back*.62-side*.44+v(0,.34,0),color="#b8dbff",intensity=34000*level,range=2},
			}
		end
		if i~=r.shot then
			state.relight=true
			camera.cut(id)
			r.shot=i
		end
	end
end

-- Every close-up's lamps, and whether they changed on a cut this tick.
function director.lights(state)
	local film
	if state.director then
		for _,r in state.director do
			if r.lamps then film=film or {}; for _,lamp in r.lamps do table.insert(film,lamp) end end
		end
	end
	local change=state.relight or (state.filmLit and not film)
	state.relight,state.filmLit=nil,film~=nil
	return film,change
end

local ink,brass,red="#fff7e6","#efc071","#ff5a4e"

local function bars(r)
	local t,total=r.t,r.total
	return ease(t/BARS)*(1-ease((t-(total-BARS*.9))/(BARS*.9)))
end

local function clock(hour)
	if not hour then return "" end
	local h=math.floor(hour)%24
	local m=math.floor((hour-math.floor(hour))*60)
	return string.format("%02d:%02d",h,m)
end
director.clock=clock

local function card(c,t,x,y,w,h,s,base)
	local at=t-(c.at or .3)
	local len=c.len or 3
	if at<0 or at>len then return end
	local fadeIn,fadeOut=ease(at/.45),1-ease((at-(len-.4))/.4)
	local a=fadeIn*fadeOut
	local left=x+math.max(24*s,w*.06)
	local kick=13*s
	local size=math.min(46*s,w*.085)
	local top=y+h-base-size-kick-56*s
	-- A brass rule draws across, then the words rise into place.
	local rule=ease(at/.6)*math.min(w*.34,230*s)
	hud.box(left,top+kick+6*s,rule,2*s,{.94,.75,.44,a})
	local lift=(1-fadeIn)*10*s
	if c.kicker then hud.text(c.kicker,left,top+lift,{size=kick,color={.94,.75,.44,a}}) end
	hud.text(c.title,left,top+kick+14*s+lift,{size=size,color={1,.97,.9,a},outline=2*s,outline_color={0,0,0,.45*a}})
	if c.line then
		local la=ease((at-.35)/.45)*fadeOut
		hud.text(c.line,left,top+kick+20*s+size+lift,{size=16*s,color={1,.97,.9,.82*la}})
	end
end

-- A security camera feed: a time code, REC, a sweep line and a frame.
local function cctv(c,t,x,y,w,h,s)
	local m=18*s
	hud.box(x,y,w,h,{.10,.16,.14,.18})
	for i=0,math.floor(h/(6*s)) do hud.box(x,y+i*6*s,w,s,{0,0,0,.10}) end
	local sweep=(t*.45)%1
	hud.box(x,y+h*sweep,w,3*s,{.8,1,.9,.06})
	local corner=26*s
	for _,q in {{x+m,y+m,1,1},{x+w-m,y+m,-1,1},{x+m,y+h-m,1,-1},{x+w-m,y+h-m,-1,-1}} do
		hud.box(if q[3]>0 then q[1] else q[1]-corner,q[2]-(if q[4]>0 then 0 else 2*s),corner,2*s,"#e8fff2cc")
		hud.box(q[1]-(if q[3]>0 then 0 else 2*s),if q[4]>0 then q[2] else q[2]-corner,2*s,corner,"#e8fff2cc")
	end
	if math.floor(t*2)%2==0 then hud.circle(x+m+18*s,y+m+22*s,6*s,red) end
	hud.text("REC",x+m+30*s,y+m+14*s,{size=15*s,color="#e8fff2"})
	local stamp=(c.camera or "CAM 07").."   "..(c.time or "")
	hud.text(stamp,x+w-m-hud.measure(stamp,15*s)-12*s,y+m+14*s,{size=15*s,color="#e8fff2"})
	if c.title then
		local a=ease((t-.3)/.4)
		local size=22*s
		local tw=hud.measure(c.title,size)
		hud.box(x+(w-tw)/2-14*s,y+h-m-58*s,tw+28*s,34*s,{0,0,0,.55*a})
		hud.text(c.title,x,y+h-m-53*s,{size=size,width=w,align="center",color={1,.97,.9,a}})
		if c.line then hud.text(c.line,x,y+h-m-18*s,{size=14*s,width=w,align="center",color={.9,1,.94,.85*a}}) end
	end
end

function director.draw(state,id,x,y,w,h)
	local r=state.director and state.director[id]
	if not r then return false end
	local s=math.max(.49,math.min(h/610,w/810,1.7))
	local c=r.spec.card
	if c and c.style=="cctv" then
		local a=bars(r)
		cctv(c,r.t,x,y,w,h,s)
		-- Dip to black at the edges so the feed reads as a cut-in.
		hud.box(x,y,w,h,{0,0,0,1-a})
		return true
	end
	-- 2.39:1 letterbox, never more than a fifth of a narrow split.
	local f=bars(r)
	local bar=math.clamp((h-w/2.39)*.5,h*.07,h*.2)*f
	hud.box(x,y,w,bar,"#020304")
	hud.box(x,y+h-bar,w,bar,"#020304")
	for _,line in r.spec.lines or {} do
		local at=r.t-line.at
		if at<0 or at>line.len or r.skip then continue end
		local a=ease(at/.18)*(1-ease((at-line.len+.2)/.2))
		local size=math.min(18*s,18*s*w*.72/math.max(1,hud.measure(line.text,18*s)))
		local top=y+h-bar*.5-size*.55
		hud.text(line.who,x,top-size*.95,{size=size*.66,width=w,align="center",color={.94,.75,.44,a}})
		hud.text(line.text,x,top,{size=size,width=w,align="center",color={1,.97,.9,a}})
	end
	if c then card(c,r.t,x,y,w,h,s,bar) end
	if r.t>.6 and not r.skip and r.total-r.t>1 then
		local hint="F / Y   SKIP"
		hud.text(hint,x+w-hud.measure(hint,12*s)-20*s,y+h-bar*.5-7*s,{size=12*s,color={1,.97,.9,.38*f}})
	end
	return true
end

return director
