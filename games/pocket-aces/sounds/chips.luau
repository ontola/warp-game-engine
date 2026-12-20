-- A stack of chips pushed in: a short run of clicks. 0.4 s.
length(0.4)
local function c(at, f)
	return after(at, bandpass(noise(), f * rand(0.92, 1.08), 3) * decay(0.035, 2))
end
return (c(0, 3800) + c(0.04, 4300) + c(0.09, 3600) + c(0.13, 4600) * 0.8 + c(0.2, 4000) * 0.6) * 0.45
