-- All paints of a body style use the same scorched shell. Its descriptors reference the
-- original geometry so part names, dent influence and wheel pivots still match.
local BASE = "assets/cars/"
local charred = {body = BASE .. "wreck.gltf"}

function charred.model(id)
	return if not id or id=="sedan" then charred.body else BASE..id.."-wreck.gltf"
end

function charred.wheel(x, burnt, finish)
	local side = if x < 0 then "left" else "right"
	local prefix = if finish then finish.."-" else ""
	if burnt then
		-- Factory gold and silver are finishes on the same Toyama alloy.
		prefix = if finish=="silver" then "wreck-" else prefix.."wreck-"
	end
	return BASE .. prefix .. "wheel-" .. side .. ".gltf"
end

function charred.piece(id, modelId, wheelFinish)
	local shape = world.get(id).shape
	local suffix = string.match(shape, "(#part%-.+)$")
	local target
	if suffix then
		target = charred.model(modelId) .. suffix
	elseif string.match(shape,"wheel%-left%.gltf$") then
		target = charred.wheel(-1, true, wheelFinish)
	elseif string.match(shape,"wheel%-right%.gltf$") then
		target = charred.wheel(1, true, wheelFinish)
	end
	if target and target ~= shape then world.set(id, {shape = target}) end
end

function charred.apply(car)
	if car.charred then return end
	car.charred, car.model = true, charred.model(car.bodyStyle or car.modelId)
	world.set(car.body, {shape = car.model})
	for _, wheel in car.wheels do charred.piece(wheel, nil, car.wheelFinish) end

	-- Changing the mesh releases its old detailed dent slot. Keep missing
	-- panels off the replacement even when it is using the cheap distant shell.
	local mask = car.missingParts or 0
	if car.dentActive and world.dent(car.body, car.damage.dents or {}, mask) then
		car.damageDirty, car.shellMask = false, nil
	else
		world.dent(car.body, nil, mask)
		car.dentActive, car.damageDirty, car.shellMask = nil, true, mask
	end
end

return charred
