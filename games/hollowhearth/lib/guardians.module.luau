-- One touring puppet company, eight different fights. All attack timing uses
-- simulation ticks. The floor marks and projectiles are pooled stage props.
local Body = require("lib/body")
local FX = require("lib/paper-fx")
local Puppets = require("lib/puppets")
local Props = require("lib/guardian-props")
local v = vector.create
local pi, sin, cos, clamp = math.pi, math.sin, math.cos, math.clamp
local M = {}
local cast = {
	{ name="Bramble, the Orchard Keeper", hint="Step out from under the falling apples", ink="#c34e3d", width=1.6, height=3.65, time=1.65 },
	{ name="Captain Breakwater", hint="Jump when the two claws close", ink="#ba5650", width=1.75, height=2.8, time=1.40 },
	{ name="The Runaway Express", hint="Jump over the charging engine", ink="#80645b", width=1.85, height=3.0, time=1.35 },
	{ name="The Mooncap Owl", hint="Move sideways after the owl locks on", ink="#80779e", width=1.35, height=3.0, time=1.50 },
	{ name="The Carrot King", hint="Get clear of the rattling soil", ink="#c67852", width=1.25, height=2.9, time=1.60 },
	{ name="The Lantern Whale", hint="Find a gap between the spouts", ink="#568f9c", width=1.8, height=3.15, time=1.85 },
	{ name="The Bellows Dragon", hint="Jump over the low breath", ink="#d47747", width=1.55, height=3.5, time=1.65 },
	{ name="The Thirteenth Cuckoo", hint="Roll past the swinging weight", ink="#b78a51", width=1.5, height=3.75, time=1.85 },
}
local actor: any = nil
local marks: {number} = {}
local faces: {any} = {}
local cord: number? = nil

local function prop(shape: string, ink: string): number
	return world.spawn(shape, { color=ink, surface=75, roughness=1, solid=false, visible=false, tag="guardian-prop" })
end

function M.init(clock: number?)
	actor = nil
	table.clear(marks)
	table.clear(faces)
	for i=1,3 do marks[i]=Props.warning() end
	cord=prop("cube","#d4ba91")
	local counts={3,3,2,2,2,3,2,1}
	for id,n in counts do
		local slots={}
		for i=1,n do slots[i]=Props.attack(id) end
		faces[id]=slots
	end
	Puppets.init(clock)
end

local function hide_props(b: any)
	for _, id in marks do world.set(id,{visible=false}) end
	for _, id in faces[b.id] do world.set(id,{visible=false}) end
	if cord then world.set(cord,{visible=false}) end
end

function M.stop()
	if actor then hide_props(actor) Puppets.hide() end
	actor=nil
end

function M.current(): any
	return actor
end

local function action(b: any, kind: string, duration: number)
	b.action,b.time,b.duration=kind,0,duration
	b.fromX,b.fromY=b.x,b.y
	b.tell=nil
	if kind=="stagger" then b.tell="Opening! Strike now" end
end

function M.start(stage: any, people: number, hurt: any, extra: any?)
	M.stop()
	local id=if extra then extra.puppet else stage.id
	local d=cast[id]
	local base=if extra then extra.hp else 136+id*13
	local hp=math.floor(base*(1+0.65*(clamp(people,1,4)-1)))
	local x=stage.x+4.4
	actor={id=id,name=if extra then extra.name else d.name,hp=hp,maxhp=hp,phase=1,dead=false,x=x,y=stage.y,
		tempo=if extra then extra.tempo else 1,
		home=x,floor=stage.y,origin=stage.x,face=-1,hurt=hurt,round=0,lanes={},ink=d.ink,
		fx=if id==6 then "aqua" elseif id==1 or id==7 then "ember" else "gold"}
	action(actor,"intro",2.0)
	Puppets.pose(id,x,stage.y,-1,"idle",0)
end

function M.hit_box(x0: number, y0: number, x1: number, y1: number, damage: number): boolean
	local b=actor
	if not b or b.dead or b.action=="intro" or damage<0 then return false end
	local d=cast[b.id]
	if x0>=b.x+d.width or x1<=b.x-d.width or y0>=b.y+d.height or y1<=b.y then return false end
	if damage==0 then return true end -- contact probe for the ordinary bombs and projectiles
	b.hp=math.max(0,b.hp-damage*(if b.action=="stagger" then 1.65 else 0.72))
	b.phase=if b.hp<=b.maxhp*0.5 then 2 else 1
	if b.hp<=0 then
		b.dead=true
		action(b,"dead",1.3)
		hide_props(b)
		FX.scatter(v(b.x,b.y+1.6,0.85),b.fx,14,9,0.36)
		FX.scatter(v(b.x,b.y+2.25,0.88),"kraft",13,7.5,0.30)
		FX.ring(v(b.x,b.y+0.1,0.8),2.6,0.45)
		sound.play("down",{at=v(b.x,b.y,0),pitch=0.76,db=-6})
		Puppets.pose(b.id,b.x,b.y,b.face,"dead",0)
	end
	return true
end

local function lane(b: any,x: number): number
	return clamp(x,b.origin-10.0,b.origin+9.5)
end

local function begin_tell(b: any, keepers: any)
	local living={}
	for _, k in keepers do
		if k.alive and math.abs(k.body.x - b.origin) <= 14 and math.abs(k.body.y - b.floor) <= 8 then
			table.insert(living,k)
		end
	end
	if #living==0 then action(b,"idle",0.5) return end
	b.round+=1
	local target=living[(b.round-1)%#living+1]
	b.target=lane(b,target.body.x)
	b.face=if b.target<b.x then -1 else 1
	b.mode=b.phase -- the announced pattern is fixed until it finishes
	local n=if b.id==1 or b.id==6 then b.mode+1 elseif b.id==5 then b.mode else 1
	table.clear(b.lanes)
	for i=1,n do
		local x=b.target
		if i>1 then
			if i<=#living then x=living[(b.round+i-2)%#living+1].body.x end
			if math.abs(x-b.target)<1.9 then x=b.target+(if b.target<b.origin then 1 else -1)*(i-1)*2.65 end
		end
		b.lanes[i]=lane(b,x)
	end
	action(b,"tell",if b.mode==2 then 0.76 else 0.98)
	b.tell=cast[b.id].hint
	if b.mode==2 and b.id==7 then b.tell="Jump the first flame, land under the second" end
end

local function mark(i: number,x: number,y: number,width: number,t: number)
	world.set(marks[i],{pos=v(x,y+0.075,0.88),size=v(width,0.27+0.25*t,1),visible=true})
end

local function cut(b: any,i: number,x: number,y: number,w: number,h: number,a: number)
	world.set(faces[b.id][i],{pos=v(x,y,0.88),rot=v(0,0,a),size=v(w,h,1),visible=true})
end

local function hit(b: any,ks: any,x: number,y: number,hw: number,hh: number,dmg: number)
	for _,k in ks do
		if k.alive and not b.touched[k.id] and Body.overlaps(k.body,x-hw,y-hh,x+hw,y+hh) then
			b.touched[k.id]=true
			b.hurt(k,dmg+(b.mode-1)*2,if k.body.x<x then -1 else 1)
		end
	end
end

local function slide(a: number,b: number,t: number): number
	return a+(b-a)*t
end

local function apples(b: any,ks: any,t: number)
	for i,x in b.lanes do
		local f=clamp((t-(i-1)*0.10)/0.70,0,1)
		local y=b.floor+0.39+5.25*(1-f*f)
		cut(b,i,x,y,1.10,1.05,0.18*sin(pi*f))
		if f>0.04 and f<1 then hit(b,ks,x,y,0.46,0.45,14) end
	end
end

local function claws(b: any,ks: any,t: number)
	local close=sin(t*pi)
	for i=1,2 do
		local side=if i==1 then -1 else 1
		local x=b.target+side*(0.30+3.1*(1-close))
		local y=b.floor+0.57+0.12*sin(pi*t)
		cut(b,i,x,y,1.35,1.40,if side==-1 then -0.13 else pi+0.13)
		if t>0.1 and t<0.92 then hit(b,ks,x,y,0.63,0.43,16) end
	end
	if b.mode==2 then
		local x=b.target+2.6*sin(2*pi*t)
		cut(b,3,x,b.floor+0.37,0.80,0.66,-3*t)
		hit(b,ks,x,b.floor+0.37,0.36,0.28,12)
	end
end

local function train(b: any,ks: any,t: number)
	local endX=if b.face<0 then b.origin-10 else b.origin+10
	local f=if b.mode==2 then 1-math.abs(1-2*t) else t
	b.x=slide(b.fromX,endX,f)
	b.y=b.floor+0.10*math.abs(sin(t*pi*8))
	for i=1,2 do
		local puff=(t*2+(i-1)*0.5)%1
		cut(b,i,b.x-b.face*(1.1+1.55*puff),b.y+2.35+0.70*puff,0.54+0.42*puff,0.52+0.60*puff,0.12*puff)
	end
	hit(b,ks,b.x,b.floor+0.83,1.55,0.83,20)
end

local function owl(b: any,ks: any,t: number)
	local dive=sin(pi*t)
	b.x=slide(b.fromX,b.target,dive)
	b.y=b.floor+2.6*(1-dive)*(1-t)+0.30
	cut(b,2,b.x-b.face*(.65+t),b.y+1.08+0.2*sin(3*pi*t),1.04,0.73,-.60*t)
	if dive>0.55 then hit(b,ks,b.x,b.y+0.72,1.2,0.75,16) end
	if b.mode==2 then
		local x=slide(b.home,b.target-1.6*b.face,t)
		local y=b.floor+2.0-1.25*t
		cut(b,1,x,y,1.12,0.48,-0.25*b.face)
		hit(b,ks,x,y,0.50,0.24,12)
	end
end

local function worm(b: any,ks: any,t: number)
	local n=#b.lanes
	local i=math.min(n,math.floor(t*n)+1)
	local f=math.min(1,t*n-(i-1))
	b.x=b.lanes[i]
	-- The final eruption leaves the worm exposed during its recovery.
	local rise=if i==n then sin(math.min(1,1.6*f)*pi/2) else sin(pi*f)
	b.y=b.floor-2.85+3.25*rise
	cut(b,i,b.x+0.78,b.floor+0.22+1.1*sin(pi*f),1.7,1.15,-pi/2+0.18*sin(pi*f))
	if i>1 then world.set(faces[b.id][i-1],{visible=false}) end
	if b.y>b.floor-2 then hit(b,ks,b.x,b.y+1.65,1.02,1.30,17) end
end

local function whale(b: any,ks: any,t: number)
	for i,x in b.lanes do
		local f=clamp((t-(i-1)*0.13)/0.65,0,1)
		local h=0.10+4.6*sin(pi*f)
		cut(b,i,x,b.floor+h*0.5,0.95+0.28*sin(pi*f),h,0)
		if h>0.60 then hit(b,ks,x,b.floor+h*0.5,0.52,h*0.5,15) end
	end
end

local function dragon(b: any,ks: any,t: number)
	local n=if b.mode==2 then 2 else 1
	for i=1,n do
		local f=clamp((t-(i-1)*0.36)/0.64,0,1)
		local x=b.x+b.face*(1.55+15*f)
		local y=b.floor+(if i==1 then 0.65 else 2.85)+0.17*sin(f*2*pi)
		cut(b,i,x,y,2.1,1.28,if b.face<0 then pi-0.10*sin(f*pi) else 0.10*sin(f*pi))
		if f>0 and f<1 then hit(b,ks,x,y,0.93,0.38,18) end
	end
end

local function clock(b: any,ks: any,t: number)
	local f=if b.mode==2 then t*2 else t
	local a=0.98*cos(pi*f)
	local px,py=b.target,b.floor+4.65
	local x,y=px+4*sin(a),py-4*cos(a)
	world.set(cord,{pos=v((px+x)/2,(py+y)/2,0.77),rot=v(0,0,a),size=v(0.048,4,0.04),visible=true})
	cut(b,1,x,y,1.0,1.1,a)
	hit(b,ks,x,y,0.54,0.57,17)
end
local patterns={apples,claws,train,owl,worm,whale,dragon,clock}

function M.tick(dt: number,keepers: any)
	local b=actor
	if not b then return end
	-- One clock keeps the puppet, warnings and hit boxes in step.
	b.time=math.min(b.duration,b.time+dt*b.tempo)
	local t=b.time/b.duration
	if b.dead then
		Puppets.pose(b.id,b.x,b.y,b.face,"dead",t)
		return
	end
	if b.action=="tell" then
		local pulse=0.5-0.5*cos(4*pi*t)
		if b.id==3 or b.id==7 then
			local tip=if b.face<0 then b.origin-10 else b.origin+10
			mark(1,(tip+b.x)*0.5,b.floor,math.abs(tip-b.x),pulse)
		else
			for i,x in b.lanes do
				mark(i,x,b.floor,if b.id==2 or b.id==8 then 3.8 else 1.65,pulse)
				if b.id==1 then cut(b,i,x,b.floor+5.64,1.10,1.05,0.12*sin(3*pi*t)) end
			end
		end
		if b.id==4 then b.y=b.floor+2.9*t end
		if b.id==5 then b.y=b.floor-2.85*t end
	elseif b.action=="strike" then
		patterns[b.id](b,keepers,t)
	elseif b.action=="stagger" then
		local back=clamp((t-0.35)/0.65,0,1)
		back=back*back*(3-2*back)
		b.x,b.y=slide(b.fromX,b.home,back),slide(b.fromY,b.floor,back)
	end
	Puppets.pose(b.id,b.x,b.y,b.face,if b.action=="intro" then "idle" else b.action,t)
	if t<1 then return end
	if b.action=="intro" or b.action=="idle" then
		begin_tell(b,keepers)
	elseif b.action=="tell" then
		hide_props(b)
		action(b,"strike",cast[b.id].time)
		b.touched={}
	elseif b.action=="strike" then
		hide_props(b)
		action(b,"stagger",if b.mode==2 then 1.15 else 1.50)
		FX.scatter(v(b.x,b.y+1.7,0.9),"gold",4,2.8,0.16)
	else
		action(b,"idle",if b.phase==2 then 0.45 else 0.70)
	end
end

return M
