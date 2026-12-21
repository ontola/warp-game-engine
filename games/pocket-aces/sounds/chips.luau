-- A stack of chips pushed in: a short run of clicks. 0.4 s.
length(0.4)
local function c(at, f)
	-- Give each impact its own attack. after() gates an already running
	-- decay, so the later clicks would all have decayed before opening.
	local hit = env{ {at, 0}, {at + 0.001, 1}, {at + 0.012, 0.36}, {at + 0.035, 0} }
	local pitch = f * rand(0.92, 1.08)
	return (bandpass(noise(), pitch, 3) + sine(pitch * 0.56) * 0.16) * hit
end
return (c(0, 3800) + c(0.04, 4300) + c(0.09, 3600) + c(0.13, 4600) * 0.8 + c(0.2, 4000) * 0.6) * 0.45
