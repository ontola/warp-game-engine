-- Use the profile actually allocated by spawnAvatar, including its fitted
-- sleeve and index finger. Keep a separate hand per view even if two
-- actors share a face in the browser.
local officer=require("officer")
local hand={}
function hand.build()
	local tools,arms={},{}
	for i=0,3 do
		tools[i]={}
		if humans.pointing_arm then arms[i]=humans.pointing_arm(officer.profile(i)) end
	end
	return tools,arms
end

function hand.show(c,tool,view,look,pos,rot,scale)
	-- Older preview engines still allow selection via the engraved highlight.
	local arm=c.arms[look]
	tool.mesh=arm
	if arm then
		world.set(arm,{hide_views=255-2^view,visible=true,pos=pos,rot=rot,
			size=vector.create(scale,scale,scale)})
		c.showingArms=true
	end
end

function hand.cleanup(c)
	if not c.showingArms then return end
	c.showingArms=false
	for _,arm in c.arms do
		local used=false
		for _,tool in c.tools do
			if tool.used and tool.mesh==arm then used=true; break end
		end
		if not used then world.set(arm,{visible=false})
		else c.showingArms=true end
	end
end
return hand
