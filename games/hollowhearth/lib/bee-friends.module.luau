-- One little clockwork bee per Hive keeper. A dive must actually reach the
-- target. Its return flight leaves the keeper free to dig, build or cast.
local Body = require("lib/body")
local Cut = require("lib/cut-paper")
local FX = require("lib/paper-fx")
local Guardians = require("lib/guardians")
local Mobs = require("lib/mobs")

local v, sin = vector.create, math.sin
local M = {}
local bees: {any} = {}
local damage = {10, 18, 28}
local rest = {1, .85, .75}
local cocoa, honey, cream = "#482535", "#ffcb28", "#fff4b1"

local function paint(b, ink, polygon, z, metal)
	Cut.face(b, ink, polygon, Cut.triangles(polygon), 0, 0, z, b.surface, metal)
end

local function body(b)
	-- The dark backing card includes the little point at the tail.
	paint(b,cocoa,{-.59,.01,-.44,.09,-.30,.22,-.09,.27,.25,.25,.43,.13,.47,-.05,.35,-.23,.14,-.27,-.19,-.25,-.40,-.15},0)
	paint(b,honey,{-.42,.015,-.29,.17,-.07,.23,.23,.21,.38,.11,.42,-.04,.32,-.18,.12,-.22,-.16,-.20,-.35,-.11},.014)
	paint(b,"#ef8524",{-.38,-.045,-.06,-.13,.29,-.12,.39,-.06,.32,-.18,.12,-.22,-.16,-.20,-.35,-.11},.021)
	for _,x in {-.26,-.048} do
		paint(b,cocoa,{x,.205,x+.102,.24,x+.067,.0,x+.12,-.227,x+.013,-.225,x-.05,-.012},.028)
		paint(b,cocoa,{x,-.21,x+.075,-.34,x+.12,-.21},.01)
	end
	for _,x in {.12,.26} do
		paint(b,cocoa,{x,.18,x+.04,.36,x+.11,.41,x+.16,.37,x+.13,.32,x+.075,.32,x+.045,.18},.01)
	end
	paint(b,cream,{.08,.155,.19,.19,.30,.15,.13,.11},.04)
	paint(b,"#f35c40",{.105,-.075,.17,-.04,.225,-.10,.19,-.15,.12,-.14},.044)
	paint(b,cocoa,{.20,.015,.24,.093,.316,.098,.36,.04,.34,-.045,.262,-.069,.214,-.04},.048)
	paint(b,cream,{.24,.059,.31,.069,.264,-.002},.055)
	-- A brass split pin holds both tissue wings.
	paint(b,"#ed9e39",{-.19,.135,-.15,.22,-.06,.22,-.02,.15,-.06,.074,-.15,.068},.048,true)
	paint(b,cream,{-.15,.166,-.089,.192,-.12,.124},.056)
end

local function wing(b)
	paint(b,"#4496b0",{0,0,-.39,.14,-.56,.36,-.49,.53,-.30,.52,-.095,.27},0)
	paint(b,"#acede7",{-.03,.048,-.37,.17,-.51,.36,-.46,.49,-.315,.47,-.142,.26},.015)
	paint(b,"#fffeec",{-.06,.065,-.46,.43,-.30,.37},.031)
	paint(b,"#79cfda",{-.07,.05,-.45,.31,-.27,.15},.032)
end

function M.init(clock: number)
	local function mesh(draw)
		local b = {surface=94+clock, byColor={}, layers={}}
		draw(b)
		local id, err = world.mesh(b.layers,{visible=false, solid=false, tag="honeybee"})
		return assert(id, err)
	end
	table.clear(bees)
	for i=1,4 do
		bees[i] = {belly=mesh(body), far=mesh(wing), near=mesh(wing)}
	end
end

local function hide(bee)
	if bee.owner then
		for _,id in {bee.belly, bee.far, bee.near} do world.set(id,{visible=false}) end
		bee.owner = nil
	end
end

local function pose(bee, tier, t, diving)
	local beat = sin(t * 27)
	local side = bee.face
	local lean = side * (if diving then -.32 else .065 * sin(t*6))
	-- Pass behind the puppets when crossing a busy group or turning
	-- underneath a low ceiling. The little face stays clear of their eyes.
	local size = .63 + tier * .075
	local pos = v(bee.x, bee.y, .23)
	local shoulder = pos + v(-.105*side, .14, -.055)*size
	world.set(bee.far,{visible=true, pos=shoulder-v(0,0,.055), size=v(side*.84,1,1)*size,
		rot=v(.09*beat,0,lean+side*(-.64+.26*beat))})
	world.set(bee.near,{visible=true, pos=shoulder, size=v(side,1,1)*size,
		rot=v(.09*beat,0,lean+side*(.04+.38*beat))})
	world.set(bee.belly,{visible=true, pos=pos, size=v(side,1,1)*size, rot=v(0,0,lean)})
end

local function target(bee, b)
	local best, tx, ty = 9*9, nil, nil
	local function consider(m, x, y)
		if m.dead or m.hp <= 0 or m.action == "intro" then return end
		local d = (x-b.x)^2 + (y-b.y-1)^2
		if d <= best and not cells.ray(bee.x, bee.y, x, y, Body.SOLID) then
			best, tx, ty = d, x, y
		end
	end
	for _,m in Mobs.list() do consider(m, m.body.x, m.body.y + m.body.h*.5) end
	local root, guardian = Mobs.boss(), Guardians.current()
	if root then consider(root, root.x, root.y+1.6) end
	if guardian then consider(guardian, guardian.x, guardian.y+1.45) end
	return tx, ty
end

local function nectar(k, keepers)
	local patient
	for _,other in keepers do
		if not other.alive or other.hp >= 100 or (patient and other.hp >= patient.hp) then continue end
		if (other.body.x-k.body.x)^2 + (other.body.y-k.body.y)^2 <= 8*8 then patient = other end
	end
	if not patient then return end
	local healed = math.min(3, 100-patient.hp)
	patient.hp += healed
	k.beeHealing = (k.beeHealing or 0) + healed
	FX.scatter(v(patient.body.x,patient.body.y+.9,1.22),"foliage",5,3.8,.12,v(0,1,0))
end

local function land(k, tier, x, y, keepers)
	local nextHit = (k.beeHits or 0) + 1
	local burst = tier == 3 and nextHit % 3 == 0
	local r = if burst then 2.4 else .33
	local hits = Mobs.hit_box(x-r, y-r, x+r, y+r, if burst then 36 else damage[tier], if x < k.body.x then -1 else 1)
	if hits == 0 then return end
	k.beeHits, k.beeRest = nextHit, rest[tier]
	local pos = v(x,y,1.15)
	if burst then
		k.beeBursts = (k.beeBursts or 0) + 1
		FX.wave(pos,r,"gold")
		FX.scatter(pos,"ember",5,6,.16)
	else
		FX.scatter(pos,"gold",5,4,.125)
	end
	sound.play("bee",{at=pos, pitch=if burst then 1.28 else 1, db=if burst then -5 else -10})
	if tier >= 2 then nectar(k, keepers) end
end

local function fly(bee, k, tier, dt, keepers)
	local b = k.body
	local t = game.time() + k.wslot * 1.7
	local homeX = b.x - k.face * (1.03 + .18*sin(2.6*t))
	local homeY = b.y + 2.21 + .15*sin(5*t)
	if cells.ray(b.x, b.y+1, homeX, homeY, Body.SOLID) then
		homeY = b.y + 1.48 + .10*sin(5*t)
		if cells.ray(b.x,b.y+1,homeX,homeY,Body.SOLID) then homeX=b.x+k.face*.89 end
		if cells.ray(b.x,b.y+1,homeX,homeY,Body.SOLID) then homeX=b.x end
	end
	if bee.owner ~= k or (bee.x-b.x)^2 + (bee.y-b.y)^2 > 15*15 then
		hide(bee)
		bee.owner, bee.x, bee.y, bee.face = k, homeX, homeY, k.face
	end
	local x, y
	if not k.beeRest or k.beeRest <= 0 then x, y = target(bee,b) end
	if x then
		local dx, dy = x-bee.x, y-bee.y
		local dist = math.sqrt(dx*dx+dy*dy)
		local step = (14 + 2*tier) * dt
		if math.abs(dx) > .05 then bee.face = if dx < 0 then -1 else 1 end
		if dist <= step then
			bee.x, bee.y = x, y
			land(k, tier, x, y, keepers)
		else
			bee.x += dx * step/dist
			bee.y += dy * step/dist
		end
	else
		-- Spring up off the target, then settle by the keeper's shoulder.
		local rise = math.min(1,(k.beeRest or 0)/rest[tier])
		bee.face = k.face
		bee.x += (homeX-bee.x)*math.min(1,dt*7)
		bee.y += (homeY-bee.y+rise^4*2.7)*math.min(1,dt*10)
	end
	pose(bee, tier, t, x ~= nil)
end

function M.tick(dt: number, keepers: {any})
	for _,bee in bees do bee.used = false end
	for _,k in keepers do
		if k.beeRest then k.beeRest = math.max(0, k.beeRest-dt) end
		if k.alive and k.wslot and (k.hat == 4 or k.hat == 8 or k.hat == 12) then
			local bee = bees[k.wslot]
			bee.used = true
			fly(bee, k, k.hat/4, dt, keepers)
		end
	end
	for _,bee in bees do if not bee.used then hide(bee) end end
end

return M
