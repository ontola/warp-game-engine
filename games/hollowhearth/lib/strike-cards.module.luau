-- Hand-cut punctuation for the players' actions. Each seat owns its marks,
-- so a second miner can never recycle the first one's crack or follow-through.
local Cut = require("lib/cut-paper")
local v = vector.create
local M = {}
local seats: {any} = {}

-- Small offset exposes the backing sheet along one edge of the cut.
local function card(surface, outline, front, back, dx, dy)
	local b = { byColor = {}, layers = {} }
	local indices = Cut.triangles(outline)
	Cut.face(b, back, outline, indices, dx, dy, -.009, surface, false)
	Cut.face(b, front, outline, indices, 0, 0, 0, surface, false)
	local id, err = world.mesh(b.layers, {visible=false, solid=false, tag="strike-card"})
	assert(id, err)
	return id
end

local ray = {0,0, .29,.105, .58,.09, .53,.17, .94,.115, 1,-.085, .67,-.115}
local curl = {-1,0, -.77,.14, -.51,.21, -.29,.18, -.08,.09, 0,0,
	-.28,.10, -.45,.11, -.42,.135, -.69,.102}
local split = {-.43,.26, -.15,.18, -.17,.105, -.018,.05, .06,.285, .14,.25,
	.26,.43, .165,.18, .092,.21, .045,.012, .29,-.06, .235,-.11, .45,-.22,
	.16,-.122, .21,-.076, -.01,-.036, -.17,-.27, -.235,-.24, -.35,-.43,
	-.24,-.165, -.18,-.204, -.059,.003, -.247,.085, -.215,.155}
local scuff = {0,0, .24,.17, .46,.19, .37,.28, .62,.40, .79,.37, .88,.25,
	.83,.18, .95,.17, 1,.09, .93,.015, .52,.054}

-- The centre of the target stays clear for chips, cracks and the pick.
local function brackets(surface, ink)
	local b = { byColor = {}, layers = {} }
	for i=0,3 do
		local outline = { .29,.55, .54,.54, .54,.30, .49,.32, .48,.48, .31,.49 }
		for j=1,#outline,2 do
			local x,y = outline[j],outline[j+1]
			for _=1,i do x,y = -y,x end
			outline[j],outline[j+1] = x,y
		end
		local indices = Cut.triangles(outline)
		Cut.face(b, "#4e3434", outline, indices, .012, -.022, -.008, surface, false)
		Cut.face(b, ink, outline, indices, 0, 0, 0, surface, false)
	end
	local id, err = world.mesh(b.layers, {visible=false, solid=false, tag="cursor"})
	assert(id, err)
	return id
end

local ticket = {-.23,.01, -.08,.078, .006,.28, .072,.073, .223,.002, .074,-.068, -.009,-.25, -.074,-.067}
local inks = {"#ffe4a3", "#9cf5db", "#ffa996", "#9fcafb"}

function M.init(clock: number)
	local surface = 94 + clock
	for slot = 1,4 do
		local rays = {}
		for i = 1,5 do
			local cream = i%2 == 1
			rays[i] = card(surface, ray, if cream then "#fff2c4" else "#ffca54",
				if cream then "#d48b37" else "#af552c", .015, -.062)
		end
		seats[slot] = {
			z = .84 + slot*.018, relief = .55 + slot*.012, rays = rays, lean = 1,
			mark = brackets(surface, inks[slot]),
			ticket = card(surface, ticket, "#fff3bf", "#ec9323", .03, -.06),
			curl = card(surface, curl, "#ffebaa", "#d79242", 0, -.032),
			split = card(88+clock, split, "#45232a", "#ffe4ad", .017, -.028),
			left = card(surface, scuff, "#e1bc87", "#ac7046", -.013, -.063),
			right = card(surface, scuff, "#f5d4a0", "#b68754", -.013, -.063),
		}
	end
end

local function show(id, x, y, z, angle, width, height)
	world.set(id, {visible=true, pos=v(x,y,z), rot=v(0,0,angle), size=v(width,height,1)})
end

local function off(id)
	world.set(id, {visible=false})
end

function M.aim(slot: number, x: number?, y: number?, size: number?)
	local s = seats[slot]
	if x and y and size then
		show(s.mark,x+.5,y+.5,.61,0,size,size)
	elseif s.aiming then
		off(s.mark)
	end
	s.aiming = x ~= nil
end

-- A single paper glint hops off the cut and tucks into the moving coat.
function M.collect(slot: number, source: vector, b, t: number)
	local s = seats[slot]
	if t>=1 then off(s.ticket) return end
	local arc = 4*t*(1-t)
	local x = source.x + (b.x-source.x)*t*t
	local y = source.y + (b.y+.82-source.y)*t*t + .74*arc
	local size = .19+arc*.91
	show(s.ticket,x,y,s.z+.06,t*3.1,size,size)
end

-- Rays pivot about their narrow ends, then pull away as the sheet turns
-- edge-on. The taper behind a longer swing rolls up into the point of contact.
local angles = {-1.94, -.94, -.09, .72, 1.77}
local lengths = {.38, .56, .34, .49, .42}
local function swing(s, dt)
	local t = s.swing + dt
	s.swing = t
	local life = if s.finished then .20 else .15
	local u = t / life
	if u >= .99 then
		for _,id in s.rays do off(id) end
		s.swing = nil
	else
		local spread = u*(2-u)
		local pop = (1 + math.min(u*3, .46))*(1-u*u)
		for i,id in s.rays do
			local a = s.angle + angles[i] + s.lean*(spread-.32)*.27
			local length = lengths[i]*s.force*pop
			local r = .06 + (.36 + lengths[i]*.32)*s.force*spread
			show(id, s.target.x + math.cos(a)*r, s.target.y + math.sin(a)*r, s.z,
				a, length, length*(1-u*.7))
		end
	end
	if s.reach > 0 then
		local rest = 1 - t/.10
		if rest < .02 then
			off(s.curl)
			s.reach = 0
		else
			show(s.curl, s.target.x, s.target.y, s.z-.012, s.angle,
				s.reach*rest*rest, s.face*rest)
		end
	end
end

local function fissure(s, dt)
	local t = s.crack + dt
	s.crack = t
	if t >= .46 then
		off(s.split)
		s.crack = nil
		return
	end
	local size = (.38 + .62*s.progress) * (1 + math.max(0, .16-2*t)) * math.min(1, (.46-t)*10)
	show(s.split, s.target.x, s.target.y, s.relief, s.angle, size, size)
end

function M.clear(slot: number)
	local s = seats[slot]
	if s.crack then
		off(s.split)
		s.crack = nil
	end
end

function M.hit(slot: number, hand: vector, target: vector, progress: number, finished: boolean)
	local s = seats[slot]
	local d = target - hand
	s.angle = math.atan2(d.y, d.x)
	s.lean, s.face = -s.lean, if d.x < 0 then -1 else 1
	s.progress, s.finished = math.clamp(progress, 0, 1), finished
	s.force = if finished then 1.22 else .65 + .25*s.progress
	local distance = math.sqrt(d.x*d.x + d.y*d.y)
	if s.reach and s.reach > 0 then off(s.curl) end
	-- Strike the near face rather than the middle of the block. The
	-- paper curl bridges a longer reach from the tip to that point.
	local inset = math.clamp(distance-.69,0,.24)
	s.target = target-d*(inset/math.max(.01,distance))
	s.reach = if distance-inset>.82 then distance-inset-.64 else 0
	s.swing, s.seam = 0, nil
	swing(s, 0)
	if finished then
		M.clear(slot)
	else
		s.crack = 0
		fissure(s, 0)
	end
end

local function landing(s, dt)
	local t = s.landing + dt/(.16 + .10*s.weight)
	s.landing = t
	if t >= .99 then
		off(s.left)
		off(s.right)
		s.landing = nil
		return
	end
	local r = .15 + (.27+.31*s.weight)*t*(2-t)
	local y = s.feet.y + .03 + t*.13
	local w = (.38+.51*s.weight)*(1-t*t)
	local h = w*(.45 + math.sin(math.pi*t)*.72)
	show(s.left, s.feet.x-r, y, s.z-.03, -t*.26, -w, h)
	show(s.right, s.feet.x+r, y, s.z-.03, t*.37, w*.86, h*1.08)
end

function M.land(slot: number, foot: vector, weight: number)
	local s = seats[slot]
	s.feet, s.weight, s.landing = foot, math.clamp(weight, 0, 1), 0
	landing(s, 0)
end

-- A fitted room gets paired registration marks at its two foundation seams.
-- Reuse the miner's strokes, independent of the foot animation.
local function seams(s, dt)
	local t = s.seam + dt/.23
	s.seam = t
	if t >= .99 then
		for i = 1,4 do off(s.rays[i]) end
		s.seam = nil
		return
	end
	for i = 1,4 do
		local side = if i <= 2 then -1 else 1
		local a = if i%2 == 1 then .34 else 1.18
		local x = if side < 0 then s.x0 else s.x1
		local width = (if i%2 == 1 then .55 else .37)*(1-t*t)
		show(s.rays[i], x+side*(.04+t*.29), s.y0+.09+t*.19, s.z, side*a, side*width, width)
	end
end

function M.fit(slot: number, x0: number, y0: number, w: number, _h: number)
	local s = seats[slot]
	M.clear(slot)
	s.swing, s.reach = nil, 0
	off(s.curl)
	off(s.rays[5])
	s.x0, s.y0, s.x1, s.seam = x0, y0, x0+w, 0
	seams(s, 0)
end

function M.hide(slot: number)
	local s = seats[slot]
	M.clear(slot)
	for _,id in s.rays do off(id) end
	off(s.curl)
	off(s.ticket)
	off(s.mark)
	off(s.left)
	off(s.right)
	s.landing, s.swing, s.seam, s.reach = nil, nil, nil, 0
end

function M.tick(dt: number)
	for _,s in seats do
		if s.swing then swing(s, dt) end
		if s.crack then fissure(s, dt) end
		if s.landing then landing(s, dt) end
		if s.seam then seams(s, dt) end
	end
end

return M
