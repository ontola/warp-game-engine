-- Physical dimensions match pm_lift. Each rider has a private fingertip
-- and highlight. The first confirmed trip belongs to everybody in the car.
local panel={}
local hand=require("lift_hand")
local v=vector.create
local W,H=1.35,1.42
local dx,dy=W/4,H/6
local origin=v(.64,1.36,-1.46)
-- Input coordinates remain independent of the dimensions of the brass plate.
local scale=.52
local distance=1.2*scale
local zoom=.36
local function ease(t) return t*t*(3-2*t) end
local function raised(f) return ease(math.clamp(3*f.y/H-1.6,0,1)) end

function panel.anchor(c)
	return v(c.x,c.y,c.z)+origin+v(0,H*scale*.5+.15,0)
end

function panel.build(c,part,material)
	c.tools,c.arms=hand.build()
	for n=0,c.top+1 do world.warm("cube",material(39,n)) end
	part(.64,1.36,-1.51,W*scale+.065,H*scale+.065,.033,"#c18d51",false)
	c.panel=part(.64,1.36,-1.49,W*scale,H*scale,.06,nil,false,nil,material(34,0))
	for view,tool in c.tools do
		tool.face=part(.64,1.36,-1.49,W*scale,H*scale,.06,nil,false,nil,material(39,0))
		world.set(tool.face,{visible=false,hide_views=255-2^view})
	end
	-- A shallow walnut console keeps heads behind the touch surface.
	part(.47,.29,-1.235,2.38,.58,.54,"#604431",true)
	part(.47,.59,-1.23,2.40,.035,.56,"#c18d51",false)
end

function panel.choose(c,n)
	n=math.clamp(n,0,c.top)
	if n==c.choice then return end
	c.choice=n
	world.set(c.panel,{metal=n/31})
end

local function center(f,n)
	f.hover=n
	f.x,f.y=(n%4+.5)*dx,(math.floor(n/4)+.5)*dy
end

local function point(f,c,mx,my,dt)
	local magnitude=math.sqrt(mx*mx+my*my)
	if magnitude<=.14 then return end
	local speed=.95*((math.min(1,magnitude)-.14)/.86)^1.18
	local shift=dt*speed/magnitude
	f.x=math.clamp(f.x+mx*shift,.018,W-.018)
	f.y=math.clamp(f.y+my*shift,.018,H-.018)
	local x,y=f.x/dx,f.y/dy
	local n=math.floor(x)+math.floor(y)*4
	local edge=math.max(math.abs(x%1-.5),math.abs(y%1-.5))
	-- The two blank cells, the rim and the gutters cannot dispatch the car.
	f.hover=if n<=c.top and edge<.46 then n else nil
end

local function buzz(p,strength,time)
	if players.rumble then players.rumble(p.id,strength,time) end
end

function panel.input(p,c,control,dt)
	local key,held=control.pressed or {},control.held or {}
	local f=p.finger
	if f and not p.panel then return end
	if f and (key.east or key.select) then
		p.panel,p.repeatStep=nil,nil
		return
	end
	local step=if key.up then 1 elseif key.down then -1 else 0
	if step~=0 then
		p.repeatStep,p.repeatIn=step,.39
	elseif p.repeatStep and ((p.repeatStep==1 and held.up) or (p.repeatStep==-1 and held.down)) then
		p.repeatIn-=dt
		if p.repeatIn<=0 then step=p.repeatStep; p.repeatIn+=.145 end
	else p.repeatStep=nil end
	local shortcut=key.left or key.right or step~=0
	if not f and key.north and not p.quick then
		p.panel=true
		f={blend=0}
		p.finger=f
		center(f,c.level)
		buzz(p,.12,.08)
		return
	end
	if f then
		local prior=f.hover
		if shortcut then
			center(f,if key.left then 0 elseif key.right then c.top
				else math.clamp((f.hover or c.level)+step,0,c.top))
		else
			point(f,c,control.move_x or 0,control.move_y or 0,dt)
		end
		if f.hover and f.hover~=prior then buzz(p,.054,.035) end
	elseif shortcut then
		p.quick=true
		panel.choose(c,if key.left then 0 elseif key.right then c.top else c.choice+step)
		return
	elseif key.east then
		p.quick=nil
		panel.choose(c,c.level)
		return
	end
	if key.south or key.north then
		local n=if f then f.hover else c.choice
		if n and n~=c.level then
			panel.choose(c,n)
			c.dest=n
			if f then f.pressed=0 end
			buzz(p,.24,.14)
		elseif f then
			f.reject=.35
			buzz(p,.09,.06)
		end
	end
end

function panel.release(p)
	p.finger,p.panel,p.quick,p.repeatStep,p.releaseStick=nil,nil,nil,nil,nil
end

-- The close-up never changes the collision body or its walking direction.
-- Stop accidental drift when the stick is still held on leaving the panel.
function panel.controls(p,control)
	local x,y=control.move_x or 0,control.move_y or 0
	if p.finger then
		p.walk.vel=v(0,0,0)
		p.releaseStick=x*x+y*y>=.02
		return {}
	end
	if p.releaseStick then
		if x*x+y*y<.02 then p.releaseStick=nil end
		return {look_x=control.look_x,look_y=control.look_y}
	end
	return {move_x=control.move_x,move_y=control.move_y,look_x=control.look_x,look_y=control.look_y}
end

function panel.update(c,index,playersById,dt)
	local mask=0
	for _,tool in c.tools do tool.used=false end
	for _,pl in players.list() do
		local p=playersById[pl.id]
		if not p or p.inLift~=index then continue end
		if c.dest or p.impact then p.panel,p.quick,p.repeatStep=nil,nil,nil end
		local f=p.finger
		if not f then continue end
		if f.pressed then f.pressed+=dt end
		if f.reject then f.reject=math.max(0,f.reject-dt) end
		local hold=f.pressed and f.pressed<.115
		f.blend=math.clamp(f.blend+dt/(if p.panel or hold then zoom else -.31),0,1)
		if f.blend==0 then p.finger=nil; continue end
		local tool=c.tools[pl.view]
		if not tool or tool.used or f.blend<.5 then continue end
		tool.used=true
		if not f.pressed and not c.dest then
			mask+=2^pl.view
			world.set(tool.face,{visible=true,metal=(f.hover or 22)/31})
		elseif tool.active then world.set(tool.face,{visible=false}) end
		-- Aim along the camera ray, so the fingertip reaches the same
		-- engraved digit at the top and bottom even in a narrow split.
		local enter=ease(math.max(0,2*f.blend-1))
		local press=if f.pressed then math.sin(math.min(1,f.pressed/.21)*math.pi) else 0
		local gap=.026-.024*press
		local high=raised(f)
		local reach=v(f.x-W*.5,f.y-H*.5,0)*(scale*(1-gap/distance))+v(0,.05*high*gap/distance,0)
		local at=v(c.x,c.y,c.z)+origin+reach+v(.11,-.45,0)*(1-enter)+v(0,0,gap)
		-- Let the elbow drop as the fingertip reaches the upper bank.
		-- Enter from the right without reaching across the lower rows.
		local roll=.025+.11*(.5-f.x/W)-.42*high
		hand.show(c,tool,pl.view,p.look,at,v(.04+.14*high,.28-.22*high,roll),1+.12*high)
		tool.active=true
	end
	for _,tool in c.tools do
		if tool.active and not tool.used then
			world.set(tool.face,{visible=false})
			tool.active=nil
		end
	end
	hand.cleanup(c)
	if c.panelMask~=mask then
		world.set(c.panel,{hide_views=mask})
		c.panelMask=mask
	end
end

function panel.camera(p,c,eye,target)
	local f=p.finger
	if not f then
		if p.panelNear then camera.set(p.id,{near=.05}); p.panelNear=nil end
		return false
	end
	local a=ease(f.blend)
	local center=v(c.x,c.y,c.z)+origin
	local close=center+v(0,.05*raised(f),distance)
	local _,_,w,h=hud.view(p.id)
	local extent=math.max(.923,.754*h/math.max(1,w))
	local fov=math.deg(2*math.atan(extent*scale/distance))
	-- Pass above the shoulder while rotating toward the back wall.
	local start=target-eye
	local yaw=math.atan2(start.x,-start.z)*(1-a)
	local pitch=math.asin(start.y/vector.magnitude(start))*(1-a)
	local front=v(math.sin(yaw)*math.cos(pitch),math.sin(pitch),-math.cos(yaw)*math.cos(pitch))
	local pos=eye+(close-eye)*a+v(0,.27,0)*(4*a*(1-a))
	camera.set(p.id,{pos=pos,target=pos+front*distance,fov=70+(fov-70)*a,near=.05+.11*a*a})
	p.panelNear=true
	return true
end

return panel
