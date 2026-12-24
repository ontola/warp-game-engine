--!strict
-- The game's sound desk. Every cue has one line in MIX: its level, how much
-- its pitch varies from play to play, and how soon it may play again. The
-- game says what happened and where; this decides what is heard.
--
-- Lessons taken from Spellstorm's sound work (games/spellstorm/docs/
-- audio-mix-judge.md): recordings first (samples.lock replaces a patch of the
-- same name, the patches in sounds/ are the fallback), every cue levelled to
-- its role instead of by ear in isolation, the same cue in one tick plays
-- once, and a bed under everything that ducks when things happen.
--
-- The camera hangs 38 m above the riders, so true distances would make
-- everything faint. Sounds are placed around a listener at the middle of
-- the picture instead: a crash at the screen's edge is quieter and off to
-- that side, one in the middle is close.

local Nature = require("lib/nature")
local abs, min, max = math.abs, math.min, math.max
local clamp = math.clamp
local vec = vector.create

-- db: level; jitter: pitch varies by this share; cooldown: seconds before the
-- same cue plays again; flat: not placed in the world.
local MIX: { [string]: { db: number, jitter: number?, cooldown: number?, flat: boolean? } } = {
	-- Bikes and riders.
	hop = { db = -8, jitter = 0.08, cooldown = 0.08 },
	land = { db = -5, jitter = 0.1, cooldown = 0.06 },
	crash = { db = -1, jitter = 0.08, cooldown = 0.1 },
	thud = { db = -8, jitter = 0.15, cooldown = 0.07 },
	ouch = { db = -4, jitter = 0.18, cooldown = 0.25 },
	knock = { db = -6, jitter = 0.12, cooldown = 0.12 },
	scrape = { db = -9, jitter = 0.15, cooldown = 0.2 },
	splash = { db = -5, jitter = 0.1, cooldown = 0.3 },
	respawn = { db = -9, jitter = 0.03, cooldown = 0.1 },
	-- The mountain.
	horn = { db = -6, jitter = 0.04, cooldown = 0.8 },
	car_hit = { db = 0, jitter = 0.06, cooldown = 0.2 },
	bear = { db = -3, jitter = 0.08, cooldown = 1.5 },
	bear_hit = { db = 0, jitter = 0.06, cooldown = 0.5 },
	sheep = { db = -10, jitter = 0.15, cooldown = 0.5 },
	deer = { db = -10, jitter = 0.12, cooldown = 0.5 },
	hare = { db = -10, jitter = 0.12, cooldown = 0.5 },
	hiker = { db = -8, jitter = 0.2, cooldown = 0.6 },
	hiker_hit = { db = -3, jitter = 0.15, cooldown = 0.3 },
	gate = { db = -4, flat = true },
	cowbell = { db = -6, jitter = 0.03, cooldown = 1.0, flat = true },
	-- Birds and beasts, heard from around the riders (lib/nature.module.luau).
	bird_chaffinch = { db = -17, jitter = 0.03 },
	bird_tit = { db = -18, jitter = 0.03 },
	bird_blackbird = { db = -16, jitter = 0.05 },
	bird_robin = { db = -19, jitter = 0.04 },
	bird_cuckoo = { db = -19, jitter = 0.03 },
	woodpecker = { db = -17, jitter = 0.08 },
	buzzard = { db = -18, jitter = 0.05 },
	raven = { db = -18, jitter = 0.06 },
	marmot = { db = -19, jitter = 0.05 },
	dove = { db = -17, jitter = 0.04 },
	wren = { db = -21, jitter = 0.06 },
	owl = { db = -17, jitter = 0.04 },
	-- The screen.
	count = { db = -6, flat = true },
	go = { db = -4, flat = true },
	life = { db = -6, flat = true, cooldown = 0.15 },
	out = { db = -4, flat = true, cooldown = 0.3 },
	poof = { db = -8, flat = true, cooldown = 0.1 },
	join = { db = -7, flat = true },
	win = { db = -2, flat = true },
	match = { db = -1, flat = true },
}

-- The synth patches are not all equally loud; recordings are (the picker
-- levels each to one loudness). These trims bring every patch to that same
-- loudness (its loudest 0.4 s at -12 dB, from `warp audio render --json`),
-- so a MIX line means the same whichever plays.
local PATCH_TRIM: { [string]: number } = { hop = -0.3, land = -7.3, crash = -7.6, thud = -7.2, ouch = 0.9, knock = -3.1, scrape = -1.5, splash = 4.9, respawn = 1.3, horn = 0.3, car_hit = -6.4, bear = -2.7, bear_hit = -6.7, sheep = 0.0, deer = 8.8, hare = 4.8, hiker = -1.5, hiker_hit = -7.4, gate = -5.3, cowbell = 5.4, count = 2.0, go = 3.3, life = 0.9, out = 3.0, poof = 11.8, join = 0.3, win = 9.2, match = 9.1, bird_chaffinch = -0.2, bird_tit = -0.5, bird_blackbird = -0.7, bird_robin = -0.5, bird_cuckoo = -1.0, woodpecker = 8.1, buzzard = -3.4, raven = 2.1, marmot = -0.4, dove = -0.4, wren = 5.9, owl = -1.7 }

-- The bed per landscape: wind, whistle, leaves, cicadas.
local BEDS: { [string]: { number } } = {
	alpine = { 0.5, 0.15, 0.5, 0 },
	forest = { 0.2, 0, 1.0, 0 },
	autumn = { 0.4, 0.2, 0.9, 0 },
	desert = { 0.45, 0.1, 0, 1 },
	snow = { 0.9, 0.7, 0.15, 0 },
}
-- Beds, for a source at -20 dB RMS; the synth beds are trimmed to that.
-- They are all kinds of noise and add up to hiss, so each stays low: a
-- friendly mountain, heard behind the birds and the bikes.
local MASTER_DB = -3 -- Everything, cues and beds.
local BED_DB, ROLL_DB, CAR_DB = -18 + MASTER_DB, -14 + MASTER_DB, -4 + MASTER_DB
local RAIN_DB = -21 + MASTER_DB
local LEAVES_DB, BROOK_DB = -19 + MASTER_DB, -17 + MASTER_DB
-- Freewheels: a player's own hub is clear, a bot's is in the background.
local HUB_DB, HUB_BOT_DB = -15 + MASTER_DB, -25 + MASTER_DB
local LEAVES_TRIM, BROOK_TRIM, HUB_TRIM = 16.7, 7, 5
local BED_TRIM, ROLL_TRIM, CAR_TRIM = 18.4, 21.0, -9.5

local function gain_of(db: number): number
	return 10 ^ (db / 20)
end

local function new()
	local self = {}
	local last: { [string]: number } = {}
	local time = 0.0
	local listener, centre = vec(0, 0, 0), vec(0, 0, 0)
	local bed: number? = nil
	local rain: number? = nil
	local raining, hush, rain_gain = false, 1.0, 0.0
	local bed_gain, duck = 0.0, 0.0
	local roll: number? = nil
	local roll_state = { speed = 0.0, slip = 0.0, loose = 0.6, soft = 0.2, wet = 0.0, coast = 0.0, gain = 0.0 }
	local car: number? = nil
	local car_gain = 0.0
	local biome = "alpine"
	local leaves: number? = nil
	local leaves_gain = 0.0
	local brook: number? = nil
	local brook_gain = 0.0
	local hubs: { [number]: { voice: number, gain: number } } = {}
	local function bed_trim(name: string, trim: number): number
		return if sound.recorded(name) then 1 else gain_of(trim)
	end

	-- Where a sound at `pos` in the world is heard from.
	local function place(pos: vector): vector
		local off = (pos - centre) * 0.22
		local len = vector.magnitude(off)
		if len > 9.0 then off = off * (9.0 / len) end
		return listener + off
	end

	-- Play cue `name`, at `pos` in the world when given. `level` (0..1 and
	-- up) scales it; returns false when it was held back.
	function self.play(name: string, pos: vector?, level: number?, params: { [string]: number }?): boolean
		local m = MIX[name]
		if not m then error(`audio: no mix line for {name}`) end
		local t = last[name]
		if t and time - t < (m.cooldown or 0.02) then return false end
		last[name] = time
		local opts: { [string]: any } = {}
		if params and not sound.recorded(name) then
			for k, v in params do opts[k] = v end
		end
		local db = m.db + MASTER_DB
		if not sound.recorded(name) then db += PATCH_TRIM[name] or 0 end
		if level then db += 20 * math.log10(clamp(level, 0.05, 2.0)) end
		opts.db = db
		if m.jitter then opts.pitch = 1 + random.range(-m.jitter, m.jitter) end
		if pos and not m.flat then opts.at = place(pos) end
		sound.play(name, opts)
		duck = max(duck, clamp((m.db + 10) / 10, 0, 1))
		return true
	end

	local nature = Nature.new(function(name: string, at: vector)
		local m = MIX[name]
		local db = m.db + MASTER_DB
		if not sound.recorded(name) then db += PATCH_TRIM[name] or 0 end
		sound.play(name, { db = db, pitch = 1 + random.range(-(m.jitter :: number), m.jitter :: number), at = listener + at })
	end)

	-- A bed that lives while it is wanted: returns its voice and new gain.
	local function bed_at(name: string, voice: number?, gain: number, want: number, speed: number, pos: vector?): (number?, number)
		gain += (want - gain) * speed
		if gain < 0.001 and want <= 0.0 then
			if voice then sound.stop(voice) end
			return nil, 0.0
		end
		if not voice then return sound.play(name, { gain = gain, at = pos }), gain end
		sound.set_param(voice, "gain", gain)
		if pos then sound.move_to(voice, pos) end
		return voice, gain
	end

	-- The freewheel of rider `slot`, once a tick: `speed` in m/s while the
	-- wheel turns and nobody pedals, nil otherwise.
	function self.hub(slot: number, speed: number?, pos: vector, own: boolean, dt: number)
		local h = hubs[slot]
		if not speed and not h then return end
		local want = if speed then gain_of(if own then HUB_DB else HUB_BOT_DB) * bed_trim("freewheel", HUB_TRIM) * clamp(speed / 5.0, 0.35, 1.0) else 0.0
		-- The pawls catch at once when the rider pedals again.
		local voice, gain = bed_at("freewheel", h and h.voice, if h then h.gain else 0.0, want, min(1, dt * (if speed then 14 else 30)), place(pos))
		if not voice then
			hubs[slot] = nil
			return
		end
		if speed then
			-- A recording is played faster and slower instead.
			if sound.recorded("freewheel") then
				sound.set_param(voice, "rate", clamp(0.5 + speed / 16.0, 0.55, 1.4))
			else
				sound.set_param(voice, "speed", speed)
			end
		end
		if h then h.voice, h.gain = voice, gain else hubs[slot] = { voice = voice, gain = gain } end
	end

	function self.set_biome(name: string, weather: string?)
		biome = name
		raining = weather == "rain"
		nature.set(name, weather or "clear")
		hush = if weather == "fog" then 0.45 elseif raining then 0.2 else 1.0
		if bed then
			sound.stop(bed)
			bed = nil
		end
	end

	-- Once a tick. `cam` and `focus` are the camera and the point it looks
	-- at; `tyres` describes the riders on screen (speed, slip, loose, soft,
	-- wet, coast, count); `car_pos` is the nearest car, if any.
	function self.update(dt: number, cam: vector, focus: vector, tyres: any, car_pos: vector?, water: vector?)
		time += dt
		centre = focus
		local to = focus - cam
		listener = cam + vector.normalize(to) * 2.0
		-- The bed, ducked under whatever just happened.
		duck = max(0.0, duck - dt * 0.8)
		local want = gain_of(BED_DB - duck * 7) * bed_trim("ambience." .. biome, BED_TRIM)
		bed_gain += (want - bed_gain) * min(1, dt * 3)
		if not bed then
			if sound.recorded("ambience." .. biome) then
				bed = sound.play("ambience." .. biome, { gain = bed_gain })
			else
				local b = BEDS[biome] or BEDS.alpine
				bed = sound.play("ambience", { wind = b[1], whistle = b[2], birds = 0, cicadas = b[4] * hush, gain = bed_gain })
			end
		else
			sound.set_param(bed, "gain", bed_gain)
		end
		-- Leaves, and whoever is calling. The brook is heard only while one
		-- runs through the middle of the picture (full at 7 m, gone at 19).
		local b = BEDS[biome] or BEDS.alpine
		leaves, leaves_gain = bed_at("leaves", leaves, leaves_gain, b[3] * gain_of(LEAVES_DB - duck * 6) * bed_trim("leaves", LEAVES_TRIM), min(1, dt * 2))
		local near = if water then clamp((19.0 - vector.magnitude(water - focus)) / 12.0, 0, 1) else 0.0
		brook, brook_gain = bed_at("brook", brook, brook_gain, near * near * gain_of(BROOK_DB - duck * 4) * bed_trim("brook", BROOK_TRIM), min(1, dt * 3), if water then place(water) else nil)
		nature.update(dt)
		-- Rain on the ground, under the bed.
		local rain_want = if raining then gain_of(RAIN_DB - duck * 4) else 0.0
		rain_gain += (rain_want - rain_gain) * min(1, dt * 2)
		if raining and not rain then
			rain = sound.play("rain", { gain = rain_gain })
		elseif rain then
			if not raining and rain_gain < 0.002 then
				sound.stop(rain)
				rain = nil
			else
				sound.set_param(rain, "gain", rain_gain)
			end
		end
		-- Tyres: one voice for the pack.
		local rs = roll_state
		local k = min(1, dt * 8)
		local riding = tyres.count > 0
		rs.speed += ((if riding then tyres.speed else 0) - rs.speed) * k
		rs.slip += (tyres.slip - rs.slip) * min(1, dt * 14)
		rs.loose += (tyres.loose - rs.loose) * k
		rs.soft += (tyres.soft - rs.soft) * k
		rs.wet += (tyres.wet - rs.wet) * k
		rs.coast += (tyres.coast - rs.coast) * k
		rs.gain += ((if riding then gain_of(ROLL_DB) * bed_trim("roll", ROLL_TRIM) * min(1, 0.5 + tyres.count * 0.25) else 0) - rs.gain) * k
		if not roll then
			if sound.recorded("roll") then
				roll = sound.play("roll", { gain = 0 })
			else
				roll = sound.play("roll", { speed = 0, gain = 0 })
			end
		end
		if sound.recorded("roll") then
			sound.set_param(roll :: number, "gain", rs.gain * clamp(rs.speed / 9, 0, 1.3))
			sound.set_param(roll :: number, "rate", clamp(0.7 + rs.speed / 22, 0.6, 1.5))
		else
			for name, v in rs :: any do
				sound.set_param(roll :: number, name, v)
			end
		end
		-- The nearest car's engine.
		local target = 0.0
		if car_pos then
			local dist = vector.magnitude(car_pos - focus)
			target = gain_of(CAR_DB) * bed_trim("car", CAR_TRIM) * clamp(1.4 - dist / 45, 0, 1)
		end
		car_gain += (target - car_gain) * min(1, dt * 5)
		if car_gain > 0.002 then
			if not car then car = sound.play("car", { gain = car_gain, at = place(car_pos or focus) }) end
			sound.set_param(car :: number, "gain", car_gain)
			if car_pos then sound.move_to(car :: number, place(car_pos)) end
		elseif car then
			sound.stop(car)
			car = nil
		end
	end

	-- Everything goes quiet: a new mountain, or the game starting over.
	function self.silence()
		if rain then sound.stop(rain) end
		rain, rain_gain = nil, 0
		-- Not one table: a nil in it would end the loop early.
		if bed then sound.stop(bed) end
		if roll then sound.stop(roll) end
		if car then sound.stop(car) end
		if leaves then sound.stop(leaves) end
		if brook then sound.stop(brook) end
		for _, h in hubs do sound.stop(h.voice) end
		table.clear(hubs)
		leaves, brook, leaves_gain, brook_gain = nil, nil, 0, 0
		bed, roll, car = nil, nil, nil
		roll_state.gain, car_gain, bed_gain = 0, 0, 0
	end

	return self
end

return { new = new, MIX = MIX }
