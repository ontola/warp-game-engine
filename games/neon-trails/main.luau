-- Neon Trails: leave a trail, leave no escape. Riders move one cell at a
-- time on a 48 x 26 grid and can only turn; a wall, any trail or a head-on
-- crash ends a rider's round. The last rider standing scores 3. First to
-- WIN points wins the match.
--
-- Ported from the LÖVE party pack (love-party/games/trails.lua): the same
-- grid, step time, start positions, collisions, scoring and bot. The arena
-- is 3D here: glowing trail blocks on a dark floor under a night sky.

local grid = require("grid")
local W, H, key, at = grid.width, grid.height, grid.key, grid.at
local STEP = 0.105 -- seconds per cell at 100 % speed
local SPEED = 100 -- percent
local ROUND_PAUSE = 1.4 -- seconds between rounds
local WIN = 15 -- points to win the match
local MAX_RIDERS = 4

-- LÖVE's start cells and directions, per rider.
local START_X = { 8, 39, 8, 39 }
local START_Y = { 6, 19, 19, 6 }
local START_DX = { 1, -1, 1, -1 }

-- A trail is one neon line per rider (a wire through its corners and the
-- bike), drawn twice: a thin white-hot core inside a wider coloured glow.
local CORE_WIDTH = 0.07
local GLOW_WIDTH = 0.22
local TRAIL_Y = 0.3
local CORE_GLOW = 0.09
local LINE_GLOW = 0.05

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

-- Where a rider is drawn: between its last cell and the next one, by how far
-- the step clock has run, so bikes glide instead of hopping cell to cell.
local function glide(r)
	if not r.alive or state.pause then return at(r.x, r.y, TRAIL_Y) end
	local k = math.clamp(state.clock / (STEP * 100 / SPEED), 0, 1)
	local dx, dy = r.next_dx or r.dx, r.next_dy or r.dy
	return at(r.x + dx * k, r.y + dy * k, TRAIL_Y)
end

-- The trail's points: every corner, the last cell, and the gliding bike.
local function trail_points(r)
	local pts = {}
	for _, c in r.corners do table.insert(pts, at(c[1], c[2], TRAIL_Y)) end
	local last = r.corners[#r.corners]
	if last[1] ~= r.x or last[2] ~= r.y then table.insert(pts, at(r.x, r.y, TRAIL_Y)) end
	local g = glide(r)
	local d = g - pts[#pts]
	if d.x * d.x + d.z * d.z > 1e-6 then table.insert(pts, g) end
	if #pts == 1 then table.insert(pts, pts[1] + vector.create(0.001, 0, 0)) end
	local edges = {}
	for i = 1, #pts - 1 do table.insert(edges, { i, i + 1 }) end
	return pts, edges
end

-- The bike: a bright white core and a coloured shell, nose along its way.
local function show_bike(r)
	if not r.corners then return end -- a rider from before this file's last reload
	local pos = glide(r)
	local dx, dy = r.next_dx or r.dx, r.next_dy or r.dy
	local yaw = math.atan2(-dx, -dy)
	-- First pose also adopts a shell left by a live reload of an older round.
	if r.shell then
		world.set_parent(r.shell, r.head)
		world.set(r.shell, {pos = vector.create(0, -0.03, 0), rot = vector.create(0, 0, 0)})
		r.shell = nil
	end
	world.place(r.head, pos + vector.create(0, 0.08, 0), yaw)
	local pts, edges = trail_points(r)
	world.set(r.glow, { points = pts, edges = edges })
	world.set(r.core, { points = pts, edges = edges })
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
	state.grid = {}
	state.clock = 0
	state.pause = nil
	state.round += 1
	local riders = {}
	for i, p in players.by_couch() do
		if i > MAX_RIDERS then break end
		local r = {
			id = p.id,
			bot = p.bot,
			color = neon(p.color),
			x = START_X[i],
			y = START_Y[i],
			dx = START_DX[i],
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
		state.grid[key(r.x, r.y)] = r.id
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
	if state.camera_distance == distance then return end
	state.camera_distance = distance
	local target = vector.create(0, 0, 1)
	camera.set(1, { pos = target + vector.create(0, 32, 18) * distance, target = target, fov = 50 })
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
	return g.amount * (1 - g.phase) ^ 2
end

local function light_rim(beat)
	local step = math.floor(beat * RIM_STEPS + 0.5)
	if step == (state.rim_step or 0) then return end
	state.rim_step = step
	for _, id in state.rim or {} do world.set(id, { emissive = rim_glow(step) }) end
end

local function init()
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
	state.flashes = {}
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

-- Read a turn from the stick or the d-pad; never straight back.
local function steer(r, p)
	local dx, dy = 0, 0
	local x, y = p.move_x, -p.move_y -- grid y grows towards the camera
	if p.held.left then x = -1 elseif p.held.right then x = 1 end
	if p.held.up then y = -1 elseif p.held.down then y = 1 end
	if math.abs(x) > math.abs(y) and math.abs(x) > 0.3 then
		dx = if x > 0 then 1 else -1
	elseif math.abs(y) > 0.3 then
		dy = if y > 0 then 1 else -1
	end
	if (dx ~= 0 or dy ~= 0) and (dx ~= -r.dx or dy ~= -r.dy) then
		r.next_dx, r.next_dy = dx, dy
	end
end

local function free(x, y)
	return x >= 0 and x < W and y >= 0 and y < H and not state.grid[key(x, y)]
end

-- LÖVE's bot: keep going, else turn left, else right, looking two cells ahead.
local function bot(r)
	for _, v in { { r.dx, r.dy }, { -r.dy, r.dx }, { r.dy, -r.dx } } do
		if free(r.x + v[1] * 2, r.y + v[2] * 2) and free(r.x + v[1], r.y + v[2]) then
			r.next_dx, r.next_dy = v[1], v[2]
			return
		end
	end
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
	table.insert(state.flashes, { pos = at(r.x, r.y, 1), color = r.color, ttl = 0.5 })
	fx.burst(at(r.x, r.y, 0.4), { color = r.color, emissive = 0.03, count = 24, speed = 6, life = 0.6, size = 0.1, stretch = 0.03, flat = true })
	fx.ring(at(r.x, r.y, 0.2), { color = r.color, emissive = 0.03, radius = 3, life = 0.4, width = 0.08 })
	players.rumble(r.id, 0.8, 0.3)
end

local function step()
	local targets = {}
	for _, r in state.riders do
		if r.alive then
			local ndx, ndy = r.next_dx or r.dx, r.next_dy or r.dy
			-- A turn leaves a corner in the line where the rider is now.
			if r.corners and (ndx ~= r.dx or ndy ~= r.dy) then table.insert(r.corners, { r.x, r.y }) end
			r.dx, r.dy = ndx, ndy
			r.next_dx, r.next_dy = nil, nil
			r.nx, r.ny = r.x + r.dx, r.y + r.dy
			local k = key(r.nx, r.ny)
			targets[k] = (targets[k] or 0) + 1
		end
	end
	local survivors = 0
	for _, r in state.riders do
		if r.alive then
			if not free(r.nx, r.ny) or targets[key(r.nx, r.ny)] > 1 then
				crash(r)
			else
				r.x, r.y = r.nx, r.ny
				survivors += 1
			end
		end
	end
	for _, r in state.riders do
		if r.alive then
			state.grid[key(r.x, r.y)] = r.id
		end
	end
	if survivors <= 1 then
		for _, r in state.riders do
			if r.alive then
				add_score(r.id, 3)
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

-- Light: a lamp over every rider's head, crash flashes and the beacons.
local function light_up(dt)
	local lamps = {}
	local beat = pulse()
	light_rim(beat)
	for i = #state.flashes, 1, -1 do
		local f = state.flashes[i]
		f.ttl -= dt
		if f.ttl <= 0 then table.remove(state.flashes, i) elseif #lamps < 24 then table.insert(lamps, { pos = f.pos, color = f.color, intensity = 1500 * f.ttl, range = 8 }) end
	end
	for _, r in state.riders do
		if r.alive then table.insert(lamps, { pos = at(r.x, r.y, 1), color = r.color, intensity = 300, range = 6 }) end
	end
	for _, b in state.beacons do table.insert(lamps, { pos = b, color = "#2f7fff", intensity = 200 * (1 + 1.5 * beat), range = 6 }) end
	lights.set(lamps)
end

local function tick(dt, input)
	fit_camera()
	light_up(dt)
	if state.winner then
		-- After a match, any player's A starts a new one.
		for _, r in state.riders do
			local i = not r.bot and input[r.id]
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
	state.clock += dt
	local step_time = STEP * 100 / SPEED
	if state.clock >= step_time then
		state.clock -= step_time
		step()
	end
	for _, r in state.riders do
		if r.alive then show_bike(r) end
	end
end

-- A player's lobby face with their name after it, centred on x. Without a
-- face (a bot) just the name.
local function name_tag(p, x, y, size, backed)
	local w = hud.size()
	local tw = hud.measure(p.name, size)
	local fs = size * 1.7
	local gap = size * 0.25
	local full = if p.bot then tw else fs + gap + tw
	-- Not math.clamp: in a tiny or minimised window the name is wider than the
	-- screen, and clamp stops the game when its ends cross.
	x = math.max(math.min(x - full / 2, w - full - size * 0.4), size * 0.4)
	if backed then hud.box(x - size * 0.3, y - size * 0.4, full + size * 0.6, size * 1.8, { 0, 0, 0, 0.6 }) end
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
	-- A name over every rider still in the round.
	for _, r in state.riders do
		local p = r.alive and players.get(r.id)
		local x, y = hud.project(glide(r) + vector.create(0, 0.6, 0))
		if p and x and y then
			name_tag(p, x, y - 44 * s, 22 * s, true)
		end
	end
	for i, p in list do
		local x = (i - 1) * slot
		name_tag(p, x + slot / 2, 14 * s, 24 * s, false)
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
		hud.text("LAST RIDER +3  /  NEXT ROUND", 0, h * 0.45, { size = 40 * s, align = "center", width = w })
	end
end

-- Someone joins: they ride from the next round (their colours warmed now).
local function player_joined(p)
	warm(p)
end

-- Someone leaves: their rider crashes out of this round.
local function player_left(p)
	for _, r in state.riders do
		if r.id == p.id and r.alive then crash(r) end
	end
end


-- The start menu shows each player's controls on their own buttons (a
-- disc on a controller, the key on a keyboard or keyboard half).
local MENU_CONTROLS = { { "move", "Turn" }, { "A", "New match, once someone has won" } }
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

return { init = init, reload = backdrop, tick = tick, draw = draw, menu = menu_controls, player_joined = player_joined, player_left = player_left }
