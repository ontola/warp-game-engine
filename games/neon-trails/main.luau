-- Neon Trails: point the stick anywhere to ride in that direction.
-- One point for the last survivor. The arena and trail coordinates
-- use the original 48 by 26 board's units, including during hot reload.
local grid = require("grid")
local W, H, at = grid.width, grid.height, grid.at
local SPEED = 1 / 0.105 -- constant distance per second, including diagonals
local ROUND_PAUSE = 1.4 -- seconds between rounds
local WIN = 15 -- points to win the match
local MAX_RIDERS = 4

-- Opposite corners for a duel, one rider per quadrant with more people.
-- Alternate which pair of corners is occupied and keep the runway clear.
local function spawns()
	local sx = if random.chance(0.5) then -1 else 1
	local sy = if random.chance(0.5) then -1 else 1
	local starts = {}
	for i, side in {{sx, sy}, {-sx, -sy}, {sx, -sy}, {-sx, sy}} do
		starts[i] = {
			x = (W-1)/2 + side[1]*random.range(11.5, 18.5),
			y = (H-1)/2 + side[2]*random.range(3.5, 8.5),
			dx = -side[1],
		}
	end
	return starts
end

-- A trail is one neon line per rider (a wire through its corners and the
-- bike), drawn twice: a thin white-hot core inside a wider coloured glow.
local CORE_WIDTH = 0.07
local GLOW_WIDTH = 0.22
local TRAIL_Y = 0.3
local CORE_GLOW = 0.09
local LINE_GLOW = 0.05
local GAP_RADIUS = 2.25 -- a crash clears existing trails within this distance

-- Neon: deepen a colour (1 stays 1, the rest drops), so it stays a colour
-- under the glow instead of fading to pastel.
local function neon(v)
	return vector.create(v.x ^ 1.4, v.y ^ 1.4, v.z ^ 1.4)
end

-- Every look a round uses, spawned once (hidden) so later spawns never
-- rebuild the renderer mid-round.
local function warm(p)
	for _, look in { { neon(p.color), LINE_GLOW }, { neon(p.color), 0.06 }, { neon(p.color), 0.03 } } do
		world.warm("wire", { color = look[1], emissive = look[2] })
		world.warm("cube", { color = look[1], emissive = look[2] })
	end
	world.warm("wire", { color = "#ffffff", emissive = CORE_GLOW })
	world.warm("cube", { color = "#ffffff", emissive = CORE_GLOW })
end

-- Positions are continuous. Warp interpolates the bike between ticks.
local function glide(r)
	return at(r.x, r.y, TRAIL_Y)
end

local function trail_points(r)
	local pts = {}
	for _, c in r.corners do table.insert(pts, at(c[1], c[2], TRAIL_Y)) end
	local last = r.corners[#r.corners]
	if last[1] ~= r.x or last[2] ~= r.y then table.insert(pts, at(r.x, r.y, TRAIL_Y)) end
	if #pts == 1 then table.insert(pts, pts[1] + vector.create(0.001, 0, 0)) end
	local edges = {}
	for i = 1, #pts - 1 do
		-- A third field marks the missing edge leading to that point.
		local following = r.corners[i + 1]
		if not (following and following[3]) then table.insert(edges, { i, i + 1 }) end
	end
	return pts, edges
end

local function show_trail(r)
	local pts, edges = trail_points(r)
	if #edges == 0 then
		world.set(r.glow, { visible = false })
		world.set(r.core, { visible = false })
	else
		world.set(r.glow, { points = pts, edges = edges, visible = true })
		world.set(r.core, { points = pts, edges = edges, visible = r.alive })
	end
end

-- The bike: a bright white core and a coloured shell, nose along its way.
local function show_bike(r)
	if not r.corners then return end -- a rider from before this file's last reload
	local pos = glide(r)
	local dx, dy = r.dx, r.dy
	local yaw = math.atan2(-dx, -dy)
	-- First pose also adopts a shell left by a live reload of an older round.
	if r.shell then
		world.set_parent(r.shell, r.head)
		world.set(r.shell, {pos = vector.create(0, -0.03, 0), rot = vector.create(0, 0, 0)})
		r.shell = nil
	end
	world.place(r.head, pos + vector.create(0, 0.08, 0), yaw)
	show_trail(r)
end

local function clear_round()
	for _, tag in { "trail", "head" } do
		for _, id in world.find(tag) do
			world.remove(id)
		end
	end
end

local function new_round()
	clear_round()
	state.free_steering = true
	state.pause = nil
	state.round += 1
	local riders = {}
	local starts = spawns()
	for i, p in players.by_couch() do
		if i > MAX_RIDERS then break end
		local r = {
			id = p.id,
			bot = p.bot,
			color = neon(p.color),
			x = starts[i].x,
			y = starts[i].y,
			dx = starts[i].dx,
			dy = 0,
			alive = true,
			corners = {},
		}
		table.insert(r.corners, { r.x, r.y })
		r.head = world.spawn("cube", { pos = at(r.x, r.y, TRAIL_Y), size = vector.create(0.22, 0.2, 0.7), color = "#ffffff", emissive = CORE_GLOW, solid = false, tag = "head" })
		r.shell = world.spawn("cube", { pos = vector.create(0, 0, 0), size = vector.create(0.42, 0.28, 0.95), color = r.color, emissive = 0.06, solid = false, tag = "head" }, r.head)
		local pts, edges = trail_points(r)
		r.glow = world.spawn("wire", { points = pts, edges = edges, width = GLOW_WIDTH, color = r.color, emissive = LINE_GLOW, solid = false, tag = "trail" })
		r.core = world.spawn("wire", { points = pts, edges = edges, width = CORE_WIDTH, color = "#ffffff", emissive = CORE_GLOW, solid = false, tag = "trail" })
		table.insert(riders, r)
	end
	state.riders = riders
end

local function score_of(id)
	return state.scores[tostring(id)] or 0
end

local function add_score(id, n)
	state.scores[tostring(id)] = score_of(id) + n
end

-- Space far below (surface.wgsl kind 0) and the glass deck over it (kind 1).
-- Also run by reload, so a match already going gets them.
local SPACE_Y = -60
local SPACE_GLOW = 0.002
local function backdrop()
	if #world.find("backdrop") > 0 then return end
	world.spawn("cube", { pos = vector.create(0, SPACE_Y, -20), size = vector.create(420, 0.1, 300), color = "#000000", emissive = SPACE_GLOW, surface = 0, solid = false, tag = "backdrop" })
	for _, id in world.find("arena") do
		local size = world.get(id).size
		if size.x == W + 1 and size.z == H + 1 then world.set(id, { emissive = SPACE_GLOW, surface = 1 }) end
	end
	-- The old star cubes: the shader draws the stars now.
	for _, id in world.find("space") do world.remove(id) end
end

-- Keep both ends of the shared board in view when the window narrows.
local function fit_camera()
	local w, h = hud.size()
	if w <= 0 or h <= 0 then return end
	local distance = math.max(1, (16 / 9) * h / w)
	-- The first controller may be on a break or have rejoined with a new id.
	local owner
	for _, p in players.list() do
		if p.view ~= nil then owner = p.id break end
	end
	if not owner then return end
	if state.camera_distance == distance and state.camera_owner == owner then return end
	state.camera_distance, state.camera_owner = distance, owner
	local target = vector.create(0, 0, 1)
	camera.set(owner, { pos = target + vector.create(0, 32, 18) * distance, target = target, fov = 50 })
	camera.cut(owner)
end

-- The rim and its lights glow up on every beat of the music. The glow goes
-- in steps, each warmed at the start: a look nobody has seen yet would
-- rebuild the renderer.
local RIM_STEPS = 8
local function rim_glow(step) return 0.05 * (1 + 1.2 * step / RIM_STEPS) end
local function warm_rim()
	for step = 0, RIM_STEPS do
		for _, color in { "#2f7fff", "#7fd0ff" } do
			world.warm("cube", { color = color, emissive = rim_glow(step) })
		end
	end
end

-- 1 on a beat, dying out before the next; 0 without music.
local function pulse()
	local g = music.groove()
	-- Shift the space clock by a few milliseconds. Its derivative peaks
	-- on each beat and eases back between beats, without accumulating drift.
	local tau = 2 * math.pi
	state.space_offset = g.amount * math.min(g.period, 1.25) * 0.36 * math.sin(tau*g.phase) / tau
	return g.amount * (1 - g.phase) ^ 2
end

local function light_rim(beat)
	local step = math.floor(beat * RIM_STEPS + 0.5)
	if step == (state.rim_step or 0) then return end
	state.rim_step = step
	for _, id in state.rim or {} do world.set(id, { emissive = rim_glow(step) }) end
end

local function init()
	fx.warm_explosions()
	-- A dark glass deck floating in space, a glowing rim with running
	-- lights, beacons on the corners and a faint grid every 8 cells.
	world.spawn("cube", { pos = vector.create(0, -0.15, 0), size = vector.create(W + 1, 0.3, H + 1), color = "#0e1626", emissive = 0.004, roughness = 0.3, metal = 0.25, tag = "arena" })
	for _, side in { -1, 1 } do
		world.spawn("cube", { pos = vector.create(side * (W / 2 + 0.7), 0.05, 0), size = vector.create(0.4, 0.6, H + 1.8), color = "#0b1220", roughness = 0.35, metal = 0.6, tag = "arena" })
		world.spawn("cube", { pos = vector.create(0, 0.05, side * (H / 2 + 0.7)), size = vector.create(W + 1.8, 0.6, 0.4), color = "#0b1220", roughness = 0.35, metal = 0.6, tag = "arena" })
		world.spawn("cube", { pos = vector.create(side * (W / 2 + 0.5), 0.36, 0), size = vector.create(0.06, 0.04, H + 1.1), color = "#2f7fff", emissive = 0.05, solid = false, tag = "rim" })
		world.spawn("cube", { pos = vector.create(0, 0.36, side * (H / 2 + 0.5)), size = vector.create(W + 1.1, 0.04, 0.06), color = "#2f7fff", emissive = 0.05, solid = false, tag = "rim" })
		for x = 2, W - 1, 4 do
			world.spawn("cube", { pos = vector.create(x - W / 2, 0.38, side * (H / 2 + 0.7)), size = vector.create(0.14, 0.06, 0.14), color = "#7fd0ff", emissive = 0.05, solid = false, tag = "rim" })
		end
		for y = 2, H - 1, 4 do
			world.spawn("cube", { pos = vector.create(side * (W / 2 + 0.7), 0.38, y - H / 2), size = vector.create(0.14, 0.06, 0.14), color = "#7fd0ff", emissive = 0.05, solid = false, tag = "rim" })
		end
	end
	state.rim, state.rim_step = {}, 0
	for _, id in world.find("rim") do table.insert(state.rim, id) end
	warm_rim()
	state.beacons = {}
	for _, cx in { -1, 1 } do
		for _, cz in { -1, 1 } do
			local x, z = cx * (W / 2 + 1.3), cz * (H / 2 + 1.3)
			world.spawn("cube", { pos = vector.create(x, 0.4, z), size = vector.create(0.8, 1.2, 0.8), color = "#101a2c", roughness = 0.3, metal = 0.7, tag = "arena" })
			world.spawn("cube", { pos = vector.create(x, 1.06, z), size = vector.create(0.6, 0.12, 0.6), color = "#2f7fff", emissive = 0.06, solid = false, tag = "arena" })
			table.insert(state.beacons, vector.create(x, 1.6, z))
		end
	end
	for x = 8, W - 1, 8 do
		world.spawn("cube", { pos = vector.create(x - W / 2, 0.004, 0), size = vector.create(0.04, 0.01, H), color = "#1d4f8f", emissive = 0.006, solid = false, tag = "arena" })
	end
	for y = 8, H - 1, 8 do
		world.spawn("cube", { pos = vector.create(0, 0.004, y - H / 2), size = vector.create(W, 0.01, 0.04), color = "#1d4f8f", emissive = 0.006, solid = false, tag = "arena" })
	end
	backdrop()
	-- Soft neon glow, a darker frame and a little film.
	post.set({ bloom = 0.8, bloom_radius = 3, bloom_threshold = 0.35, saturation = 1.2, contrast = 1.08, vignette = 0.55, grain = 0.2, aberration = 1.2 })
	for _, p in players.list() do
		warm(p)
	end
	state.scores = {}
	state.round = 0
	state.winner = nil
	new_round()
	state.camera_distance = nil
	fit_camera()
end

local function distance2(x, y, ax, ay, bx, by)
	local dx, dy = bx - ax, by - ay
	local u, v = x - ax, y - ay
	local t = math.clamp((u*dx + v*dy) / math.max(dx*dx + dy*dy, 1e-12), 0, 1)
	return (u - t*dx)^2 + (v - t*dy)^2
end

-- Use the very same line for the glow and for collisions. Ignore the
-- short piece immediately behind our own bike so turns never clip it.
local function blocked(r, x, y)
	-- Rim centres are at -1 and W/H. Let the bike reach the light.
	local rim = 0.14
	if x < -1 + rim or x > W - rim or y < -1 + rim or y > H - rim then return true end
	for _, other in state.riders do
		local skip = if other == r then 0.62 else 0
		local ax, ay = other.x, other.y
		for i = #other.corners, 1, -1 do
			local c = other.corners[i]
			local bx, by = c[1], c[2]
			local following = other.corners[i + 1]
			if following and following[3] then
				ax, ay, skip = bx, by, 0
				continue
			end
			if skip > 0 then
				local len = math.sqrt((bx-ax)^2 + (by-ay)^2)
				if len > skip then
					ax, ay = ax + (bx-ax)*skip/len, ay + (by-ay)*skip/len
				end
				skip = math.max(0, skip - len)
			end
			if skip == 0 and (ax ~= bx or ay ~= by) and distance2(x, y, ax, ay, bx, by) <= 0.18^2 then return true, other.id end
			ax, ay = bx, by
		end
	end
	return false
end

-- Two sharp 90-degree turns with a short straight between them.
-- Score both side lanes and their exits before choosing the clearer one.
local TURN_TICKS = 5
local BOOST_SECONDS, BOOST_SPEED = 0.65, 1.8
local function turn_heading(dx, dy, sign, i)
	if i >= TURN_TICKS then return -dx, -dy end
	return -sign * dy, sign * dx
end

local function room(r, sign)
	local x, y = r.x, r.y
	for i = 1, TURN_TICKS + 11 do
		local dx, dy = turn_heading(r.dx, r.dy, sign, i)
		local speed = if (r.boost or 0) > (i-1)/60 then BOOST_SPEED else 1
		x, y = x + dx*SPEED*speed/60, y + dy*SPEED*speed/60
		if blocked(r, x, y) then return i - 1 end
	end
	-- When both exits are clear, favour the one away from the rim.
	local clearance = math.min(x+1, W-x, y+1, H-y)
	return TURN_TICKS + 11 + math.clamp(clearance, 0, 1)
end

local function follow_turn(r)
	local turn = r.turn
	turn.step += 1
	r.dx, r.dy = turn_heading(turn.dx, turn.dy, turn.sign, turn.step)
	if turn.step == TURN_TICKS then r.turn = nil end
end

-- Keep the last heading inside the dead zone. Never snap to an axis.
local function steer(r, p)
	if p.pressed.south and not r.boost_used then
		r.boost_used, r.boost = true, BOOST_SECONDS
		players.rumble(r.id, 0.42, 0.14)
		fx.ring(at(r.x, r.y, 0.3), { color = r.color, emissive = 0.06, radius = 1.15, life = 0.24, width = 0.07 })
	end
	if r.turn then follow_turn(r) return end
	local x, y = p.move_x, -p.move_y
	if p.held.left or p.held.right or p.held.up or p.held.down then
		x = (p.held.right and 1 or 0) - (p.held.left and 1 or 0)
		y = (p.held.down and 1 or 0) - (p.held.up and 1 or 0)
	end
	local length = math.sqrt(x*x + y*y)
	if length <= 0.3 then return end
	x, y = x / length, y / length
	-- A flick straight back would put the front wheel on our own trail.
	if x*r.dx + y*r.dy < -0.84 then
		local left, right = room(r, -1), room(r, 1)
		local sign = if left > right or (left == right and r.dx*y - r.dy*x < 0) then -1 else 1
		r.turn = {sign = sign, step = 0, dx = r.dx, dy = r.dy}
		follow_turn(r)
	else
		r.dx, r.dy = x, y
	end
end

-- Keep straight runs cheap even with thumbstick noise. Bound the total
-- number of edges for both wires on four bikes in a 1500-slot arena.
local function extend(r)
	local pts = r.corners
	local c = pts[#pts]
	if distance2(r.x, r.y, c[1], c[2], r.nx, r.ny) > 0.006^2 then
		if #pts >= 165 then
			local least, index = math.huge, 2
			for i = 2, #pts - 1 do
				local a, b, d = pts[i-1], pts[i], pts[i+1]
				if b[3] or d[3] then continue end
				local deviation = distance2(b[1], b[2], a[1], a[2], d[1], d[2])
				if deviation < least then least, index = deviation, i end
			end
			table.remove(pts, index)
		end
		table.insert(pts, {r.x, r.y})
	end
	r.x, r.y = r.nx, r.ny
end

-- Look ahead along candidate lines, including diagonal trails.
local function bot(r)
	local function clear(dx, dy)
		for i = 1, 7 do
			if blocked(r, r.x + dx*i*0.25, r.y + dy*i*0.25) then return false end
		end
		return true
	end
	if clear(r.dx, r.dy) then return end
	if clear(-r.dy, r.dx) then r.dx, r.dy = -r.dy, r.dx
	elseif clear(r.dy, -r.dx) then r.dx, r.dy = r.dy, -r.dx end
end

-- Clip each segment at the entry and exit of a circular blast. Only the
-- existing wire is cut: riders crossing the hole can lay a new trail there.
local function cut_trail(r, x, y)
	local old = r.corners
	local out = {old[1]}
	for i = 1, #old do
		local a = old[i]
		local b = old[i + 1] or {r.x, r.y}
		local dx, dy = b[1] - a[1], b[2] - a[2]
		local len2 = dx*dx + dy*dy
		if not b[3] and len2 > 1e-12 then
			local u, v = x - a[1], y - a[2]
			local mid = (dx*u + dy*v) / len2
			local h2 = GAP_RADIUS^2 - (dx*v - dy*u)^2 / len2
			if h2 > 0 then
				local span = math.sqrt(h2 / len2)
				local lo, hi = math.max(0, mid - span), math.min(1, mid + span)
				if hi > lo then
					if lo > 0 then table.insert(out, {a[1]+lo*dx, a[2]+lo*dy}) end
					if hi < 1 then
						table.insert(out, {a[1]+hi*dx, a[2]+hi*dy, true})
					else
						b = {b[1], b[2], true}
					end
				end
			end
		end
		if b[3] and out[#out][3] then
			out[#out] = b
		elseif i < #old or b[3] then
			table.insert(out, b)
		end
	end
	r.corners = out
end

local function crash(r)
	r.alive = false
	world.remove(r.head)
	if r.shell then world.remove(r.shell) end
	if r.glow then
		-- The wall still kills, so it keeps glowing in its colour; only the
		-- white core goes out, which tells it from a living rider's.
		world.set(r.core, { visible = false })
	end
	sound.play("crash", { at = at(r.x, r.y, 0.5) })
	-- The coloured shock ring marks the gap even after the fireball clears.
	fx.explosion(at(r.x, r.y, 0.4), GAP_RADIUS, 6, { smoke = 0.2, heat = 0.68 })
	fx.ring(at(r.x, r.y, 0.2), { color = r.color, emissive = 0.03, radius = GAP_RADIUS, life = 0.4, width = 0.08 })
	-- Take a break removes the controller before player_left runs.
	if players.get(r.id) then players.rumble(r.id, 0.8, 0.3) end
end

local function step(dt)
	-- A tick covers 0.159 units, less than the trail collision radius.
	-- Test all riders against the same snapshot before extending any trail.
	for i, r in state.riders do
		if r.alive then
			local travel = SPEED * dt * (if (r.boost or 0) > 0 then BOOST_SPEED else 1)
			r.nx, r.ny = r.x + r.dx * travel, r.y + r.dy * travel
			r.hit, r.trail_owner = blocked(r, r.nx, r.ny)
			for j = 1, i - 1 do
				local b = state.riders[j]
				if b.alive and distance2(0, 0, r.x-b.x, r.y-b.y, r.nx-b.nx, r.ny-b.ny) <= 0.34^2 then
					r.hit, b.hit = true, true
					r.trail_owner, b.trail_owner = nil, nil
				end
			end
		end
	end
	local survivors, impacts = 0, {}
	for _, r in state.riders do
		if r.alive then
			extend(r)
			if r.hit then
				table.insert(impacts, r)
				crash(r)
			else survivors += 1 end
		end
	end
	for _, r in state.riders do
		for _, impact in impacts do
			-- Credit the owner before the blast erases the evidence. Only
			-- survivors can recharge, and a second hit cannot bank a boost.
			if r.alive and impact.trail_owner == r.id and r.boost_used then
				r.boost_used = false
				players.rumble(r.id, 0.32, 0.11)
				fx.ring(at(r.x, r.y, 0.3), { color = r.color, emissive = 0.07, radius = 1.4, life = 0.32, width = 0.09 })
			end
			cut_trail(r, impact.x, impact.y)
		end
		if r.alive then show_bike(r)
		elseif #impacts > 0 then show_trail(r) end
	end
	if survivors <= 1 then
		for _, r in state.riders do
			if r.alive then
				add_score(r.id, 1)
				local p = players.get(r.id)
				if score_of(r.id) >= WIN and p and not state.winner then
					state.winner = p.name
					state.winner_color = p.color
					state.winner_id = p.id
					game.log(p.name .. " won Neon Trails")
					game.finish()
				end
			end
		end
		sound.play("round")
		state.pause = ROUND_PAUSE
	end
end

-- Light: a lamp over every rider's head, and the beacons.
local function light_up(dt)
	local beat = pulse()
	-- A zero-output lamp carries the same clock to the sky and glass,
	-- without creating new materials. Its range identifies this channel.
	local lamps = {{ pos = vector.create(state.space_offset, -100, 0), color = "#000000", intensity = 0, range = 0.5 }}
	light_rim(beat)
	for _, r in state.riders do
		if r.alive then table.insert(lamps, { pos = at(r.x, r.y, 1), color = r.color, intensity = if (r.boost or 0) > 0 then 1200 else 300, range = 6 }) end
	end
	for _, b in state.beacons do table.insert(lamps, { pos = b, color = "#2f7fff", intensity = 200 * (1 + 1.5 * beat), range = 6 }) end
	lights.set(lamps)
end

local function tick(dt, input)
	fit_camera()
	light_up(dt)
	if state.winner then
		-- After a match, any player's A starts a new one.
		for _, p in players.list() do
			local i = not p.bot and input[p.id]
			if i and i.pressed.south then
				state.scores = {}
				state.winner = nil
				state.round = 0
				new_round()
				return
			end
		end
		return
	end
	if state.pause then
		state.pause -= dt
		if state.pause <= 0 then new_round() end
		return
	end
	for _, r in state.riders do
		if r.alive then
			if r.bot then bot(r) elseif input[r.id] then steer(r, input[r.id]) end
		end
	end
	local boosted = false
	for _, r in state.riders do
		if r.alive and (r.boost or 0) > 0 then boosted = true end
	end
	-- Keep collision steps shorter than the thickness of a trail.
	if boosted then
		step(dt * 0.5)
		if not state.pause then step(dt * 0.5) end
		for _, r in state.riders do
			if r.boost then r.boost = math.max(0, r.boost - dt) end
		end
	else
		step(dt)
	end
end

-- A player's lobby face with their name after it, centred on x. Without a
-- face (a bot) just the name.
local function name_tag(p, x, y, size)
	local w = hud.size()
	local tw = hud.measure(p.name, size)
	local fs = size * 1.7
	local gap = size * 0.25
	local full = if p.bot then tw else fs + gap + tw
	-- Not math.clamp: in a tiny or minimised window the name is wider than the
	-- screen, and clamp stops the game when its ends cross.
	x = math.max(math.min(x - full / 2, w - full - size * 0.4), size * 0.4)
	if not p.bot and hud.face(p.id, x, y - size * 0.4, fs) then x += fs + gap end
	hud.text(p.name, x, y, { size = size, color = p.color })
end

local function draw()
	local w, h = hud.size()
	local s = math.min(hud.unit(), w / 640)
	-- Every player's score along the top, in their colour, left to right
	-- as they sit on the couch.
	local list = players.by_couch()
	local slot = w / math.max(#list, 1)
	-- Pin the lobby portrait to the roof, with the nose still visible.
	for _, r in state.riders do
		if r.alive and not r.bot and players.get(r.id) then
			local roof = glide(r) + vector.create(-0.15*r.dx, 0.18, -0.15*r.dy)
			local x, y = hud.project(roof)
			local size = 27 * s
			if x and y then hud.face(r.id, x - size/2, y - size/2, size) end
		end
	end
	for i, p in list do
		local x = (i - 1) * slot
		name_tag(p, x + slot / 2, 14 * s, 24 * s)
		if not p.bot and not state.winner and not state.pause then
			for _, r in state.riders do
				if r.id == p.id and r.alive then
					local cx = x + slot / 2
					if not r.boost_used then
						hud.button(p.id, "A", cx - 42*s, 91*s, 19*s)
						hud.text("BOOST", cx - 18*s, 92*s, {size = 15*s, color = p.color})
					elseif (r.boost or 0) > 0 then
						hud.box(cx - 36*s, 96*s, 72*s*r.boost/BOOST_SECONDS, 5*s, p.color)
					end
				end
			end
		end
		hud.text(tostring(score_of(p.id)), x, 40 * s, { size = 44 * s, align = "center", width = slot, color = p.color })
	end
	if state.winner then
		-- Across the screen, in the winner's colour; a long name shrinks to fit.
		local name = string.upper(state.winner) .. "!"
		local big = 150 * s * (1 + 0.03 * math.sin(game.time() * 4))
		local size = math.min(big, big * w * 0.52 / math.max(hud.measure(name, big), 1))
		hud.box(0, h * 0.5 - 150 * s, w, 330 * s, { 0, 0, 0, 0.55 })
		-- The winner's face, large, on both sides of the text.
		if state.winner_id and players.get(state.winner_id) then
			local f = 230 * s
			hud.face(state.winner_id, w * 0.14 - f / 2, h * 0.5 - f * 0.45, f)
			hud.face(state.winner_id, w * 0.86 - f / 2, h * 0.5 - f * 0.45, f)
		end
		hud.text("GEFELICITEERD", 0, h * 0.5 - 135 * s, { size = 92 * s, align = "center", width = w })
		hud.text(name, 0, h * 0.5 + 30 * s - size * 0.5, { size = size, align = "center", width = w, color = state.winner_color })
		hud.text("PRESS A TO PLAY AGAIN", 0, h * 0.5 + 130 * s, { size = 28 * s, align = "center", width = w, color = { 0.8, 0.9, 1, 0.85 } })
	elseif state.pause then
		hud.text("LAST RIDER +1  /  NEXT ROUND", 0, h * 0.45, { size = 40 * s, align = "center", width = w })
	end
end

-- Someone joins: they ride from the next round (their colours warmed now).
local function player_joined(p)
	warm(p)
end

-- Someone leaves: their rider crashes out of this round.
local function player_left(p)
	for _, r in state.riders do
		if r.id == p.id and r.alive then
			crash(r)
			for _, other in state.riders do
				cut_trail(other, r.x, r.y)
				show_trail(other)
			end
			return
		end
	end
end


-- The start menu shows each player's controls on their own buttons (a
-- disc on a controller, the key on a keyboard or keyboard half).
local MENU_CONTROLS = { { "move", "Steer / flick back to U-turn" }, { "A", "Boost / refill on a kill / rematch" } }
local function menu_controls(top)
	local w, h = hud.size()
	local k = hud.unit()
	-- One column per layout in use: players on the same kind of controller
	-- share one; a keyboard (or each keyboard half) gets its own.
	local groups, by = {}, {}
	for _, pl in players.list() do
		if not pl.bot then
			local sig = ""
			for _, row in MENU_CONTROLS do sig ..= (hud.key(pl.id, row[1]) or "pad") .. "|" end
			if not by[sig] then
				by[sig] = { first = pl, names = {} }
				table.insert(groups, by[sig])
			end
			table.insert(by[sig].names, pl.name)
		end
	end
	if #groups == 0 then return end
	local y0 = top + 30 * k
	hud.text("CONTROLS", 0, y0, { size = 16 * k, align = "center", width = w, color = { 0.3, 0.95, 1, 1 } })
	local colw = 320 * k
	local left = w / 2 - colw * #groups / 2
	local head = if #groups > 1 then 30 * k else 0
	local step = math.clamp((h - 12 * k - (y0 + 34 * k + head)) / #MENU_CONTROLS, 22 * k, 40 * k)
	for n, g in groups do
		-- The column centred in its share of the width.
		local size, bmax, tmax = step * 0.75, 0, 0
		for _, row in MENU_CONTROLS do
			local key = hud.key(g.first.id, row[1])
			bmax = math.max(bmax, if key then math.max(size, hud.measure(key, size * 0.56) + size * 0.6) else size)
			tmax = math.max(tmax, hud.measure(row[2], step * 0.47))
		end
		local cw = bmax + 12 * k + tmax
		local x = left + (n - 1) * colw + math.max(10 * k, (colw - cw) / 2)
		local y = y0 + 34 * k
		if #groups > 1 then
			local c = g.first.color
			hud.text(table.concat(g.names, ", "), x, y, { size = 18 * k, width = colw - 50 * k, color = { c.x, c.y, c.z, 1 } })
			y += head
		end
		for _, row in MENU_CONTROLS do
			-- Buttons centred on one line, the labels lined up after them.
			local bw = hud.measure(hud.key(g.first.id, row[1]) or "", size * 0.56)
			bw = if hud.key(g.first.id, row[1]) then math.max(size, bw + size * 0.6) else size
			hud.button(g.first.id, row[1], x + (bmax - bw) / 2, y, size)
			hud.text(row[2], x + bmax + 12 * k, y + step * 0.1, { size = step * 0.47, width = colw - bmax - 50 * k, color = { 0.9, 0.95, 1, 1 } })
			y += step
		end
	end
end

-- Adopt the current on-screen positions once, retaining the score,
-- previous turns, and all existing entities from the grid version.
local function reload()
	fx.warm_explosions()
	backdrop()
	if state.free_steering then
		-- A disabled hook can miss a departure before the next reload.
		fit_camera()
		for _, r in state.riders do
			if r.alive and not players.get(r.id) then player_left(r) end
		end
		return
	end
	local progress = math.clamp((state.clock or 0) * SPEED, 0, 1)
	for _, r in state.riders do
		if r.alive and not state.pause then
			r.dx, r.dy = r.next_dx or r.dx, r.next_dy or r.dy
			r.nx, r.ny = r.x + r.dx * progress, r.y + r.dy * progress
			extend(r)
		end
		r.next_dx, r.next_dy = nil, nil
	end
	state.free_steering, state.grid, state.clock = true, nil, nil
end

return { init = init, reload = reload, tick = tick, draw = draw, menu = menu_controls, player_joined = player_joined, player_left = player_left }
