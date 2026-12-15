-- One device-specific glyph over the usable object in this player's view.
local station = require("station")
local panel = require("lift_panel")
local hint = {}

local function anchor(city, seat, job, menu)
	if seat.inLift then
		local c=city.towers[seat.inLift].car
		if not (c.dest or seat.finger or seat.quick or seat.impact) then
			return panel.anchor(c)
		end
	elseif not (menu.owner or job.pendingReport or job.wanted or job.review) and station.near(city,seat) then
		-- Just above the centre photograph, below the dispatch sign.
		return city.station.pos+vector.create(.11,.52,.17)
	end
end

function hint.draw(city,seat,job,menu,x,y,w,h,s)
	local at=anchor(city,seat,job,menu)
	if not at then return end
	local px,py=hud.project(at,seat.id)
	if not px then return end
	local size=math.max(18,30*s)
	local key=hud.key(seat.id,"Y")
	local width=if key then math.max(size,hud.measure(key,size*.56)+size*.6) else size
	local left=px-width*.5
	local top=py-size*.5+math.sin(game.time()*3)*size*.075
	local rim=size*.085
	if left-rim<x or left+width+rim>x+w or top-rim<y or top+size+2*rim>y+h then return end
	hud.box(left-rim,top-rim,width+2*rim,size+2*rim,"#101a2beb",if key then size*.28 else size)
	hud.button(seat.id,"Y",left,top,size)
end

return hint
