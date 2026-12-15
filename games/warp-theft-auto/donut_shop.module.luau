-- The officer takes the window seat in Port Donuts. The rest of the
-- crew can visit the same cafe or carry on outside throughout the shot.
local mobility=require("mobility")
local v=vector.create
local donutShop={}
local duration=4.25

local function ease(t)
	t=math.clamp(t,0,1)
	return t*t*(3-2*t)
end

function donutShop.start(state,p)
	local shop=state.city.donutShop
	world.set(state.city.buildings[shop.room].shell,{solid=false})
	mobility.relocate(state.fleet,p,shop.seat,math.pi)
	p.donutBreak,p.holstered,p.radio=0,true,nil
	state.job.ledger.donuts+=1
end

function donutShop.stop(state,p)
	if not p or not p.donutBreak then return end
	p.donutBreak=nil
	if p.impact or p.respawnIn then return end
	local shop=state.city.donutShop
	local aisle=math.sign(state.city.station.door.x-shop.seat.x)
	mobility.relocate(state.fleet,p,shop.seat+v(aisle*1.52,0,.56),math.pi)
end

function donutShop.tick(state,p,dt)
	p.donutBreak+=dt
	if p.donutBreak>=duration or p.impact or p.respawnIn then
		donutShop.stop(state,p)
		return true
	end
	local push=ease(p.donutBreak/3.25)
	local eye=p.pos+v(.48-.09*push,1.35-.05*push,2.1-.46*push)
	local target=p.pos+v(0,1.18+.01*push,.06)
	local _,_,w,h=hud.view(p.id)
	local height=math.max(1.48-.36*push,1.76*h/math.max(w,1))
	local fov=math.deg(2*math.atan(.5*height/vector.magnitude(eye-target)))
	camera.set(p.id,{pos=eye,target=target,fov=fov,near=.05})
end

function donutShop.draw(p,x,y,w,h)
	local t=p.donutBreak
	if t<2.1 then
		local size=math.min(w/23,h/25)
		hud.text("Two days later",x+w*.06+1,y+h*.86+1,{color="#18131c",size=size})
		hud.text("Two days later",x+w*.06,y+h*.86,{color="#fff0d6",size=size})
	end
	-- The street floor streams on the first tick after the hearing.
	if t<.44 then hud.box(x,y,w,h,{0,0,0,1-ease(t/.44)}) end
end

return donutShop
