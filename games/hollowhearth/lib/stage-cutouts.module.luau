-- Tiny dyed-card props shared by the wand crests, spells and their impact confetti.
local v = vector.create
local M = {}
M.inks = { "#cf493b", "#f7d45b", "#e7a25b", "#af85cf", "#e97f3d", "#74c7d2", "#ee603d", "#eac26a" }
local trim = { "#83a54e", "#8d97c8", "#765347", "#e2d4a0", "#77a04c", "#e2f1cc", "#f7c156", "#768cb0" }
local function part(color)
	return { positions = {}, normals = {}, indices = {}, color = color, surface = 75, roughness = 1 }
end

-- Convex scraps overlap slightly on separate depths. The printed face is visible
-- from both sides when the puppet turns left.
local function polygon(p, pts, depth)
	local base = #p.positions
	for i = 1, #pts, 2 do
		table.insert(p.positions, v(pts[i], pts[i+1], depth))
		table.insert(p.normals, v(0, 0, 1))
	end
	for i = 2, #pts/2 - 1 do
		for _, j in {1,i,i+1} do table.insert(p.indices, base+j) end
	end
end

function M.cutout(stage: number, tag: string): number
	local dye, accent, cream = part(M.inks[stage]), part(trim[stage]), part("#f4dfb2")
	local function face(points) polygon(dye, points, 0) end
	local function mark(points) polygon(accent, points, 0.024) end
	local function glint(points) polygon(cream, points, 0.045) end
	if stage == 1 then -- apple lobes, folded leaf and a little brush mark
		face({-.39,.12,-.29,.29,-.06,.31,.05,.22,.07,-.32,-.17,-.37,-.34,-.16})
		face({-.09,.19,.16,.29,.35,.17,.37,-.07,.21,-.31,.04,-.35,-.06,-.25})
		mark({-.02,.21,.10,.46,.39,.51,.25,.31}); glint({-.27,.06,-.23,.20,-.13,.21,-.18,.08})
	elseif stage == 2 then -- forked lightning cut from yellow and lilac stock
		face({-.59,.03,-.12,.34,.06,.33,-.08,.06,-.24,-.04})
		face({-.24,-.04,.02,.22,.17,.16,.48,.23,.05,-.10})
		mark({-.03,.01,.14,.08,.28,-.18,.56,-.30,.22,-.28}); glint({-.45,.08,-.13,.27,-.23,.14})
	elseif stage == 3 then -- train ticket with nibbed corners, tear line and stamped window
		face({-.52,-.12,-.42,-.24,.39,-.24,.51,-.14,.51,.16,.40,.25,-.40,.25,-.52,.14})
		mark({-.27,-.12,-.06,-.12,-.06,.13,-.27,.13})
		for _,y in {-.16,0,.15} do glint({.22,y-.037,.25,y-.037,.25,y+.037,.22,y+.037}) end
	elseif stage == 4 then -- violet toadstool, pleated gills and pale freckles
		face({-.47,.04,-.28,.27,-.04,.45,.16,.38,.42,.13,.48,.03})
		mark({-.15,.04,.16,.04,.10,-.13,.17,-.33,-.16,-.33,-.08,-.12})
		glint({-.23,.16,-.17,.23,-.10,.19,-.15,.13})
		glint({.06,.25,.12,.31,.19,.26,.12,.20})
	elseif stage == 5 then -- torn root with a crown of two green fronds
		face({-.43,.07,.27,-.23,.42,-.10,.42,.13,.23,.20})
		mark({.27,.14,.38,.44,.47,.47,.42,.16})
		mark({.34,.10,.58,.21,.63,.35,.43,.27})
		glint({-.03,.02,.08,.08,.11,.06,.01,-.02})
	elseif stage == 6 then -- open octagonal soap hoop and two paper glints
		for i=0,9 do
			local a,b=i*math.pi/5,(i+1)*math.pi/5
			local function x(t,r) return math.cos(t)*r end
			local function y(t,r) return math.sin(t)*r*.90 end
			polygon(if i<4 then accent else dye, {x(a,.46),y(a,.46),x(b,.46),y(b,.46),x(b,.32),y(b,.32),x(a,.32),y(a,.32)},0)
		end
		glint({-.32,.17,-.23,.34,-.11,.38,-.20,.24})
	elseif stage == 7 then -- three curling tongues with a pale centre
		face({-.53,-.11,-.23,-.29,.14,-.24,.55,.13,.27,.11,-.05,-.09})
		face({-.48,-.10,-.14,.14,.19,.32,.14,.11,-.14,-.19})
		mark({-.39,-.12,-.15,-.20,.17,-.12,.31,.04,-.06,-.04})
		glint({-.34,-.11,-.12,-.15,.08,-.08,-.08,-.08})
	else -- clock star with five points, inked dial and crossed hands
		for i=0,4 do
			local a=math.pi/2+i*math.pi*2/5
			local function xy(t,r) return math.cos(t)*r,math.sin(t)*r end
			local x1,y1=xy(a-.63,.22); local x2,y2=xy(a,.47); local x3,y3=xy(a+.63,.22)
			face({0,0,x1,y1,x2,y2,x3,y3})
		end
		mark({-.12,-.07,0,-.15,.15,-.03,.12,.10,-.03,.15,-.13,.06})
		glint({-.03,-.04,.02,-.04,.05,.12,-.01,.12})
		glint({0,-.04,.10,-.08,.12,-.04,.02,.01})
	end
	local id, err = world.mesh({dye,accent,cream},{tag=tag,visible=false,solid=false})
	assert(id,err)
	return id
end
return M
