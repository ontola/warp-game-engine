--!strict
-- Who lives on this mountain, and when it is heard. One animal calls at a
-- time from a spot around the riders; a songbird stays on its perch and
-- repeats its song a few times before the next one takes over.

local vec = vector.create
local TAU = 2 * math.pi

-- { cue, how often, fewest and most calls from one perch, seconds between }
type Voice = { any }
local LIFE: { [string]: { gap: number, voices: { Voice } } } = {
	alpine = { gap = 3.5, voices = { { "bird_chaffinch", 4, 2, 4, 5.0 }, { "bird_robin", 2, 2, 3, 4.0 }, { "marmot", 2, 1, 2, 3.0 }, { "buzzard", 2, 1, 3, 3.5 }, { "bird_cuckoo", 1, 1, 2, 5.0 } } },
	forest = { gap = 1.8, voices = { { "bird_chaffinch", 4, 2, 4, 5.0 }, { "bird_tit", 4, 2, 4, 3.0 }, { "bird_blackbird", 4, 2, 4, 4.0 }, { "bird_robin", 3, 2, 4, 4.0 }, { "woodpecker", 2, 2, 3, 3.5 }, { "bird_cuckoo", 1, 1, 2, 5.0 } } },
	autumn = { gap = 3.5, voices = { { "bird_robin", 4, 2, 4, 4.0 }, { "bird_tit", 2, 1, 3, 3.0 }, { "woodpecker", 2, 1, 2, 3.5 }, { "raven", 2, 1, 3, 2.5 }, { "buzzard", 1, 1, 2, 3.5 } } },
	desert = { gap = 5.0, voices = { { "dove", 3, 1, 3, 5.0 }, { "wren", 3, 1, 2, 4.0 }, { "buzzard", 2, 1, 2, 3.5 } } },
	snow = { gap = 8.0, voices = { { "raven", 3, 1, 3, 2.5 }, { "bird_tit", 2, 1, 2, 3.0 }, { "woodpecker", 1, 1, 1, 3.5 } } },
}
-- Few animals speak up in bad weather; when the light goes the owl does.
local SHY = { clear = 1.0, dusk = 1.6, fog = 2.2, rain = 4.0 }

-- `call(name, at)` plays a cue `at` metres from the listener.
local function new(call: (string, vector) -> ())
	local self = {}
	local life, shy, dusk = LIFE.alpine, 1.0, false
	local voice: Voice? = nil
	local left, wait, perch = 0, 2.0, vec(8, 3, 0)

	function self.set(biome: string, weather: string)
		life, shy, dusk = LIFE[biome] or LIFE.alpine, (SHY :: any)[weather] or 1.0, weather == "dusk"
		voice, left, wait = nil, 0, 1.0
	end

	local function pick(): Voice
		if dusk and random.float() < 0.45 then return { "owl", 1, 1, 3, 5.0 } end
		local sum = 0.0
		for _, v in life.voices do sum += v[2] end
		local roll = random.float() * sum
		for _, v in life.voices do
			roll -= v[2]
			if roll <= 0.0 then return v end
		end
		return life.voices[1]
	end

	function self.update(dt: number)
		wait -= dt
		if wait > 0.0 then return end
		if left <= 0 then
			voice = pick()
			left = random.int(voice[3], voice[4])
			local a, far = random.float() * TAU, random.range(5.0, 14.0)
			perch = vec(math.cos(a) * far, 3.0, math.sin(a) * far)
		end
		local v = voice :: Voice
		call(v[1], perch)
		left -= 1
		wait = if left > 0 then v[5] * random.range(0.8, 1.3) else (2.5 + life.gap * random.range(0.5, 1.5)) * shy
	end

	return self
end

return { new = new, LIFE = LIFE }
