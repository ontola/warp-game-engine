-- Spells from the eight school-play sets. The staff head and the spell are
-- cut from the same pattern. All actors are pooled at room startup.
local Art = require("lib/stage-cutouts")
local Mobs = require("lib/mobs")
local Body = require("lib/body")
local v = vector.create
local M = {}
M.wands = {
	{ name="Orchard Waltz", hint="Skip folded apples in low arcs across the ground.", mana=7, delay=.47, speed=15, damage=14, scale=.77 },
	{ name="Storm Ribbon", hint="Send a swift fork of lightning along your aim.", mana=10, delay=.58, speed=37, damage=18, scale=1.0 },
	{ name="Ticket Punch", hint="Punch a line of tickets through several targets.", mana=9, delay=.56, speed=20, damage=13, scale=.80 },
	{ name="Mooncap Bloom", hint="Plant a spore that opens into a second burst.", mana=12, delay=.79, speed=13, damage=11, scale=.84 },
	{ name="Carrot Chorus", hint="Call up a travelling row of roots.", mana=12, delay=.73, speed=16, damage=15, scale=.98 },
	{ name="Whalesong Bubble", hint="Float a wide bubble that pops in a ring.", mana=11, delay=.72, speed=12, damage=20, scale=.96 },
	{ name="Dragon Sigh", hint="Unfold three tongues of flame in a fan.", mana=14, delay=.77, speed=18, damage=9, scale=.81 },
	{ name="Clockwork Star", hint="Throw a spinning star that hits again on its way back.", mana=12, delay=.73, speed=19, damage=14, scale=.87 },
}

local flights, marks = {}, {}
local function hide(p)
	if p.active then world.set(p.id,{visible=false}); p.active=false end
end
local function pool(shape, tag, count)
	local p={slots={}, next=1}
	for i=1,count do p.slots[i]={id=Art.cutout(shape,tag),active=false} end
	return p
end
local function take(p)
	-- Prefer expired pieces. A short flash can reuse the oldest confetti.
	for _=1,#p.slots do
		local item=p.slots[p.next]
		p.next=p.next%#p.slots+1
		if not item.active then item.active=true; return item end
	end
	local item=p.slots[p.next]
	p.next=p.next%#p.slots+1
	hide(item); item.active=true
	return item
end
function M.warm()
	table.clear(flights); table.clear(marks)
	for i=1,#M.wands do
		flights[i]=pool(i,"stage-spell",if i==7 then 36 else 16)
		marks[i]=pool(i,"stage-hit",16)
	end
end
function M.clear()
	for _,group in {flights,marks} do
		for _,p in group do for _,item in p.slots do hide(item) end end
	end
end
function M.count()
	local count=0
	for _,p in flights do for _,item in p.slots do if item.active then count+=1 end end end
	return count
end

local function pose(id,x,y,angle,sx,sy,z)
	world.set(id,{pos=v(x,y,z),rot=v(0,0,angle),size=v(sx,sy,1),visible=true})
end
-- Petals spread in an iris, lightning forks outward, tickets fall in a line,
-- roots spring upward, bubbles expand in a ring and the clock sheds its ticks.
local function scatter(stage,x,y,dir,power)
	local n=if stage==3 then 3 elseif stage==4 or stage==6 or stage==8 then 7 else 5
	for i=1,n do
		local t=(i-1)/n
		local a=t*math.pi*2
		if stage==1 or stage==5 then a=.24+math.pi*(i-.5)/n
		elseif stage==2 or stage==7 then a=(t-.4)*2.5 end
		local p=take(marks[stage])
		p.x,p.y=x,y
		p.vx,p.vy=math.cos(a)*dir*power,math.sin(a)*power
		if stage==3 then p.vx=(i-2)*3; p.vy=2+i*.45 end
		p.stamp=false
		p.angle=if stage==5 then math.pi/2 else a
		p.spin=if stage==6 then 0 else (i%3-1)*3
		p.age,p.life,p.scale=0,if stage==4 then .49 else .33,.21+.16*power/5
		pose(p.id,x,y,p.angle,p.scale,p.scale,.86)
	end
end

local function imprint(stage,x,y,angle,size,life)
	local p=take(marks[stage])
	p.x,p.y,p.vx,p.vy=x,y,0,0
	p.angle,p.spin,p.age,p.life,p.scale=angle,0,0,life,size
	p.stamp=true
	pose(p.id,x,y,angle,size,size,.87)
end

local function launch(stage,k,x,y,dx,dy,angle)
	local p=take(flights[stage])
	local c,s=math.cos(angle),math.sin(angle)
	p.dx,p.dy=dx*c-dy*s,dx*s+dy*c
	p.x,p.y,p.ox,p.oy=x,y,x,y
	p.age,p.stage,p.caster=0,stage,k
	p.outHit,p.backHit,p.impact=false,false,false
	p.lastStamp=0
	local size=M.wands[stage].scale
	pose(p.id,x,y,math.atan2(p.dy,p.dx),size,size,.78)
end
function M.cast(stage,k,x,y,dx,dy)
	-- A coloured cutout unfolds at the staff tip before the travelling spell.
	imprint(stage,x+.70*dx,y+.70*dy,math.atan2(dy,dx),.63,.13)
	if stage==7 then launch(stage,k,x,y,dx,dy,-.105); launch(stage,k,x,y,dx,dy,.105) end
	launch(stage,k,x,y,dx,dy,0)
	sound.play(if stage==3 or stage==8 then "click" else "swing",
		{at=v(x,y,0),pitch=({1.52,2.1,1.12,.86,.72,1.34,.66,1.82})[stage],db=-8})
end

local function strike(x,y,r,h,damage,dir)
	return Mobs.hit_box(x-r,y-h,x+r,y+h,damage,dir)>0
end
local function impact(p,x,y)
	local stage=p.stage
	imprint(stage,x,y,if stage==5 then math.pi/2 else math.atan2(p.dy,p.dx),1.08,.22)
	scatter(stage,x,y,if p.dx>=0 then 1 else -1,if stage==6 then 4.8 else 3.5)
	sound.play(if stage==2 or stage==7 then "crack" else "click",
		{at=v(x,y,0),pitch=.8+stage*.13,db=-11})
end
local function update(p,dt)
	local i=p.stage
	local w=M.wands[i]
	p.age+=dt
	local dir=if p.dx>=0 then 1 else -1
	if p.impact then
		-- The spore stays where it landed until the blossom opens.
		local size=.50+p.age*2.6
		pose(p.id,p.x,p.y,p.age*4,size,size,.80)
		if p.age>=.28 then
			strike(p.x,p.y,1.6,1.35,15,dir); impact(p,p.x,p.y); hide(p)
		end
		return
	end
	local reach=p.age*w.speed
	local x,y=p.ox+p.dx*reach,p.oy+p.dy*reach
	local tilt=math.atan2(p.dy,p.dx)
	local size=w.scale
	local returning=i==8 and p.age>=.77
	if i==1 then y+=math.abs(math.sin(reach*.85))*.72; tilt+=dir*p.age*6
	elseif i==2 then y+=.24*math.sin(reach*2.9); size*=1.24
	elseif i==3 then tilt+=.10*math.sin(reach*3)
	elseif i==4 then y+=.31*math.sin(reach*.64); tilt+=.2*math.cos(reach)
	elseif i==5 then y-=.8; y+=.12*math.sin(reach); tilt=math.pi/2
	elseif i==6 then y+=.50*math.sin(reach*.72); size+=.20*math.sin(reach*.60)
	elseif i==7 then y+=.15*math.sin(reach*1.1); size+=math.min(.55,reach*.05)
	elseif i==8 then
		if returning then
			local t=math.clamp((p.age-.77)/.68,0,1)
			local bx,by=p.ox+p.dx*w.speed*.77,p.oy+p.dy*w.speed*.77
			x=bx+(p.caster.body.x-bx)*t
			y=by+(p.caster.body.y+1.1-by)*t+.54*math.sin(math.pi*t)
		end
		tilt+=dir*p.age*10
	end
	local hx,hy=cells.ray(p.x,p.y,x,y,Body.SOLID)
	local hit=false
	if hx then x,y=hx,hy end
	if i==5 or i==3 then
		-- Distinct, evenly spaced stamps remain stationary as the line advances.
		local spacing=if i==5 then 2.0 else 2.65
		if reach>=p.lastStamp+spacing then
			p.lastStamp=reach
			hit=strike(x,y,if i==5 then 1.05 else .98,if i==5 then 1.7 else .55,w.damage,dir)
			if hit then impact(p,x,y) else scatter(i,x,y,dir,2.1) end
		end
	elseif i==8 then
		if not (if returning then p.backHit else p.outHit) then
			hit=strike(x,y,.41,.45,w.damage,if returning then -dir else dir)
			if hit then
				if returning then p.backHit=true else p.outHit=true end
				impact(p,x,y)
			end
		end
	else
		hit=strike(x,y,if i==6 then .81 else .4,if i==6 then .73 else .46,w.damage,dir)
	end
	p.x,p.y=x,y
	if i==4 and (hit or hx) then
		p.impact=true; p.age=0; return
	end
	if hit and i~=3 and i~=5 and i~=8 then
		if i==6 then strike(x,y,1.42,1.24,5,dir) end
		impact(p,x,y); hide(p); return
	end
	if hx or (if i==8 then p.age>=1.45 else reach>18) then
		if hx then impact(p,x,y) end
		hide(p); return
	end
	-- Successively smaller cutouts form a broken trail in the air. Use
	-- the existing impact pool, so it remains bounded in split-screen.
	if i~=3 and i~=5 and reach-p.lastStamp>=(if i==2 then .55 else .89) then
		p.lastStamp=reach
		local echo=if i==2 then .83 elseif i==7 then .51 else .34
		imprint(i,x,y,tilt,echo,if i==2 then .16 else .19)
	end
	pose(p.id,x,y,tilt,size,size,.78)
end

function M.tick(dt)
	for _,p in flights do
		for _,item in p.slots do if item.active then update(item,dt) end end
	end
	for stage,p in marks do
		for _,m in p.slots do
			if not m.active then continue end
			m.age+=dt
			if m.age>=m.life then hide(m); continue end
			m.x+=m.vx*dt; m.y+=m.vy*dt
			if not m.stamp and (stage==1 or stage==3 or stage==5) then m.vy-=8*dt end
			m.angle+=m.spin*dt
			local t=m.age/m.life
			local size=m.scale*(if m.stamp then .6+.63*math.sin(math.pi*t) else 1-t*.66)
			pose(m.id,m.x,m.y,m.angle,size,size,.86)
		end
	end
end
return M
