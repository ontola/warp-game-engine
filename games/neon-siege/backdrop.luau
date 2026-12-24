-- The backdrop: a plane under the arena drawn by surface.wgsl (kind 0),
-- tissue cells that drift and breathe, and light up softly on the beat of the
-- music people play. Its own module, so main.luau's live edits never touch
-- it. `world.clear()` (a new game) removes it, so it comes back on the next
-- tick.

-- Brightness of the cells (emissive; surface.wgsl's colours are scaled by it).
local GLOW = 0.001
-- The beat reaches surface.wgsl as the plane's colour, black to white, in
-- steps that are all warmed at the start: a look nobody has seen yet would
-- rebuild the renderer.
local STEPS = 10
local shown = 0

local function shade(step)
	local c = step / STEPS
	return { c, c, c }
end

local function warm()
	for step = 0, STEPS do world.warm("cube", { color = shade(step), emissive = GLOW, surface = 0 }) end
end

local function spawn()
	shown = 0
	world.spawn("cube", { pos = vector.create(0, -11.5, 0), size = vector.create(80, 0.1, 50), color = shade(0), emissive = GLOW, surface = 0, solid = false, tag = "backdrop" })
end

local function ensure()
	if #world.find("backdrop") == 0 then spawn() end
end

local function tick()
	ensure()
	local g = music.groove()
	local step = math.floor(g.amount * (1 - g.phase) ^ 2 * STEPS + 0.5)
	if step == shown then return end
	shown = step
	for _, id in world.find("backdrop") do world.set(id, { color = shade(step) }) end
end

return {
	init = function()
		warm()
		ensure()
	end,
	tick = tick,
	-- An edit to GLOW shows at once.
	reload = function()
		for _, id in world.find("backdrop") do world.remove(id) end
		warm()
		spawn()
	end,
}
