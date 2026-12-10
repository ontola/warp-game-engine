-- A small seeded generator (xorshift32), one per mountain, bot or prop
-- stream, so building the next mountain in the background never touches
-- the game's own `random` and a seed always gives the same mountain.
local bxor, lshift, rshift = bit32.bxor, bit32.lshift, bit32.rshift

local function new(seed: number)
	local s = bxor(math.floor(seed) % 4294967296, 0x9E3779B9)
	if s == 0 then s = 0x1234567 end
	local self = {}
	local function u32(): number
		s = bxor(s, lshift(s, 13))
		s = bxor(s, rshift(s, 17))
		s = bxor(s, lshift(s, 5))
		return s
	end
	-- A few rounds so nearby seeds diverge at once.
	for _ = 1, 8 do u32() end
	local function float(): number return u32() / 4294967296 end
	self.u32 = u32
	self.float = float
	function self.range(lo: number, hi: number): number return lo + (hi - lo) * float() end
	function self.int(lo: number, hi: number): number return lo + (u32() % (hi - lo + 1)) end
	function self.chance(p: number): boolean return float() < p end
	function self.pick(list) return list[1 + (u32() % #list)] end
	return self
end

return { new = new }
