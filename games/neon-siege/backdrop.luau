-- The backdrop: a plane under the arena drawn by surface.wgsl (kind 0),
-- tissue cells that drift and breathe, and surge a little on every beat of
-- the music people play. Its own module, so main.luau's live edits never
-- touch it. `world.clear()` (a new game) removes it, so it comes back on the
-- next tick.

-- Brightness of the cells (emissive; surface.wgsl's colours are scaled by it).
local GLOW = 0.001
-- Seconds of extra drift per beat, most of it right on the beat. Joep (25
-- December 2026): let the movement follow the music, not the brightness.
local SURGE = 1.2
-- The extra drift reaches surface.wgsl as a hair of height, DEPTH metres down
-- per second of it (BD_DEPTH there): a new colour would be a new look, which
-- rebuilds the renderer.
local TOP = -11.5
local DEPTH = 0.0003
local extra = 0

local function place()
	return vector.create(0, TOP - extra * DEPTH, 0)
end

local function spawn()
	world.spawn("cube", { pos = place(), size = vector.create(80, 0.1, 50), color = "#000000", emissive = GLOW, surface = 0, solid = false, tag = "backdrop" })
end

local function ensure()
	if #world.find("backdrop") == 0 then spawn() end
end

local function tick(dt)
	ensure()
	local g = music.groove()
	if g.amount <= 0 or g.period <= 0 then return end
	extra += SURGE * g.amount * 3 * (1 - g.phase) ^ 2 * dt / g.period
	for _, id in world.find("backdrop") do world.set(id, { pos = place() }) end
end

return {
	init = ensure,
	tick = tick,
	-- An edit to GLOW shows at once.
	reload = function()
		for _, id in world.find("backdrop") do world.remove(id) end
		spawn()
	end,
}
