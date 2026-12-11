-- Printed attack props. Each convex clipping is backed by a dark ink cut;
-- smaller, overlapping faces leave a physical rim around the painted stock.
local Art = require("lib/stage-cutouts")
local v = vector.create
local M = {}
local function stock(ink)
	return { color=ink, surface=75, roughness=1, positions={}, normals={}, indices={} }
end

local function face(part, points, z, scale)
	local start = #part.positions
	for i = 1, #points, 2 do
		table.insert(part.positions, v(points[i]*scale, points[i+1]*scale, z))
		table.insert(part.normals, v(0,0,1))
	end
	for i = 2, #points/2-1 do
		table.insert(part.indices,start+1)
		table.insert(part.indices,start+i)
		table.insert(part.indices,start+i+1)
	end
end

local function mesh(parts)
	local id, err = world.mesh(parts,{solid=false, visible=false, tag="guardian-prop"})
	assert(id,err)
	return id
end

function M.warning()
	local paper, ink = stock("#efbc79"), stock("#964d48")
	-- An open bracket at each end and three brush marks across the danger zone.
	for _, side in {-1,1} do
		face(paper,{side*.34,-.16,side*.44,-.16,side*.51,.20,side*.42,.10},0,1)
	end
	for _, x in {-.23,0,.23} do
		face(ink,{x-.06,-.12,x+.025,-.12,x+.065,.10,x-.02,.10},.012,1)
	end
	return mesh({paper,ink})
end

function M.attack(id)
	if id==1 or id==5 or id==7 then return Art.cutout(id,"guardian-prop") end
	local palette = ({
		[2]={"#bd5848","#f4bf83"}, [3]={"#bdada1","#f7dfb4"},
		[4]={"#907bbc","#e3d3b1"}, [6]={"#4f97a8","#c7e4dc"},
		[8]={"#af7e44","#e9bc6c"},
	})[id]
	local ink, dye, light = stock("#463942"), stock(palette[1]), stock(palette[2])
	local function cut(points)
		face(ink,points,0,1)
		face(dye,points,.015,.90)
	end
	local function brush(points) face(light,points,.034,1) end
	if id==2 then -- A pair of opposing jaws meets at a rivet.
		cut({-.48,-.17,-.41,.12,-.22,.30,.02,.28,.14,.08,.08,-.13,-.14,-.27})
		cut({-.08,.20,.14,.34,.51,.30,.30,.11,.08,.08})
		cut({-.08,-.17,.23,-.27,.53,-.08,.14,-.09,.02,-.02})
		brush({-.31,.10,-.23,.16,-.16,.11,-.2,.03})
	elseif id==3 then -- Three puffs from the locomotive's paper chimney.
		cut({-.53,-.09,-.5,.1,-.35,.20,-.17,.12,-.12,-.06,-.28,-.20})
		cut({-.3,-.13,-.24,.19,-.09,.42,.13,.43,.28,.26,.27,-.11})
		cut({.09,-.16,.13,.09,.28,.23,.47,.16,.53,-.07,.35,-.24})
		brush({-.2,.10,-.10,.28,.04,.32,-.06,.16})
	elseif id==4 then -- Kinked owl quill with two torn barbs and a pale shaft.
		cut({-.49,-.13,-.35,.05,.06,.24,.49,.30,.28,.06,-.20,-.12})
		cut({-.35,-.12,-.04,-.23,.30,-.10,.45,.17,.10,.03})
		brush({-.51,-.20,-.43,-.21,.36,.19,.39,.24})
	elseif id==6 then -- Paired scalloped crests with open air between their tips.
		cut({-.46,-.50,-.22,-.47,-.15,.05,-.21,.30,-.46,.47,-.34,.12})
		cut({-.25,-.50,.11,-.50,.31,.11,.50,.34,.34,.46,.10,.28})
		brush({-.12,-.42,-.02,-.37,.19,.23,.11,.17})
		brush({-.35,.20,-.45,.40,-.38,.35,-.26,.19})
	else -- Brass pendulum bob, two clock hands and a cut loop for the cord.
		cut({-.39,-.19,-.37,.16,-.18,.37,.14,.38,.38,.19,.40,-.13,.20,-.41,-.14,-.41})
		cut({-.10,.29,.12,.29,.10,.51,-.07,.49})
		brush({-.04,-.01,-.01,.22,.04,.26,.02,.02})
		brush({-.02,-.015,.00,.05,.22,-.07,.22,-.13})
	end
	return mesh({ink,dye,light})
end
return M
