-- The crowd clock is absolute so an unloaded pedestrian needs no ticks.
-- Keep the existing square-block schedules. In the winding streets a leg's
-- travel time depends on its length, with the same short rest at each turn.
local footpath = {}

function footpath.prepare(path)
	local length=0
	for _,leg in path do
		leg.start,leg.length=length,vector.magnitude(leg.delta)
		length+=leg.length
	end
end

local function rate(path,c)
	-- The two lanes of a regular block keep companions abreast.
	return if #path==4 then c.walkTime/path[1].length else 1/c.walkSpeed
end

function footpath.clock(path,c,cursor)
	local i=math.floor(cursor)
	local leg=path[i+1]
	return (leg.start+leg.length*(cursor-i))*rate(path,c)+i*(c.segment-c.walkTime)
end

function footpath.sample(path,c,t)
	if #path==4 then
		return path[1+math.floor(t/c.segment)%4],math.min(1,(t%c.segment)/c.walkTime)
	end
	local last=path[#path]
	local pace,pause=rate(path,c),c.segment-c.walkTime
	t%=(last.start+last.length)*pace+#path*pause
	for _,leg in path do
		local walk=leg.length*pace
		if t<walk+pause then return leg,math.min(1,t/walk) end
		t-=walk+pause
	end
	return last,1
end

return footpath
