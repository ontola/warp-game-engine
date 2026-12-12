-- Public authoring API. Every Warp hook file gets a private library cache.
-- export() returns data, so a failed load can't mutate the running game.
local Schema = require("lib/mod-schema")
local pack = {api=Schema.api}
local M = {}
for _,kind in Schema.kinds do
	local entries = {}
	pack[kind] = entries
	M[kind] = { register = function(definition)
		assert(type(definition)=="table", kind..".register expects a table")
		table.insert(entries,definition)
		return definition.id
	end }
end

function M.export(hooks)
	-- Validate on the mod's own budget. Warp keeps the previous exports
	-- when this fails. The game also checks packs supplied without this API.
	Schema.read(pack,"preview")
	local out = table.clone(hooks or {})
	out.content = pack
	return out
end

return M
