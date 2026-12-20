-- Joep, 20 Dec: no fight going on means unlimited mana, so players can try
-- out a new tome or element. Calm: no living monster within CALM_R metres of
-- any living wizard. No memory between ticks, so rollback and replays agree.
local CALM_R = 25

return {
	tick = function(g)
		local wizards = g:wizards()
		for _, id in wizards do
			if g:alive(id) and #g:near(g:pos(id), CALM_R) > 0 then return end
		end
		for _, id in wizards do
			if g:alive(id) then g:set_mana(id, 1e6) end
		end
	end,
}
