-- Soil, timber, stone and ore share the handle knock. Harder surfaces ring longer.
length(0.16)
local material = param("material", 2)
local hard = clamp(material - 1, 0, 1)
local wood = clamp(material, 0, 1) - hard
local ore = clamp(material - 2, 0, 1)
local pitch = rand(0.93, 1.08)
local handle = sine(sweep(335, 139, 162) * pitch) * decay(0.088, 2)
local panel = sine((230 + wood * 123 + hard * 265) * pitch) * decay(0.066, 2)
local grain = bandpass(noise(), (880 + wood * 630 + hard * 1630) * pitch, 0.86)
local bite = grain * decay(0.046, 3) * (0.40 - hard * 0.10)
local ring = sine((1207 + ore * 459) * pitch) * decay(0.104, 3) * hard
local glint = sine(2318 * pitch) * decay(0.155, 2) * ore
return handle * 0.19 + panel * 0.135 + bite + ring * 0.079 + glint * 0.042
