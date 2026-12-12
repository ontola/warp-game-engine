-- Print the inventory stamps on small pieces of card for the near mitten.
-- Stamp coordinates are in pixels, measured down from the centre of the icon.
local T = require("content/tiles")
local R = require("content/recipes")
local Cut = require("lib/cut-paper")
local Materials = require("lib/material-stamps")
local Workshop = require("lib/workshop-stamps")
local v = vector.create
local M = {}
local cards, held = {}, {}

local function printCard(id, surface)
	local b = { byColor = {}, layers = {} }
	local p = {}
	local depth = 0
	local scale = if id==T.TORCH then .030 elseif id==T.LOG then .023 else .019
	-- Put the origin on a stem or handle. Palm-sized finds sit against
	-- the inside of the thumb with their painted face towards the camera.
	local gx,gy = -7,5
	if id==T.TORCH then gx,gy=-6,8
	elseif id==T.GLOWCAP then gx,gy=-1,9
	elseif id==R.items.POULTICE or id==R.items.IDOL then gx,gy=-5,8 end

	function p.cut(color, points, rim)
		local xy = {}
		for i=1,#points,2 do
			xy[i],xy[i+1]=(points[i]-gx)*scale,(gy-points[i+1])*scale
		end
		local triangles = Cut.triangles(xy)
		if rim then
			Cut.face(b,"#392936",xy,triangles,.011,-.023,depth,surface,false)
			Cut.face(b,"#c78c54",xy,triangles,.006,-.013,depth+.001,surface,false)
			depth+=.002
		end
		Cut.face(b,color,xy,triangles,0,0,depth,surface,false)
		depth+=.001
	end

	function p.dot(color,x,y,radius,rim)
		local xy = {}
		for i=0,9 do
			local angle=i*math.pi/5
			table.insert(xy,x+radius*math.cos(angle))
			table.insert(xy,y+radius*math.sin(angle))
		end
		p.cut(color,xy,rim)
	end

	function p.line(color,x,y,tx,ty,width,rim)
		local dx,dy=tx-x,ty-y
		local s=.5*width/math.sqrt(dx*dx+dy*dy)
		local a,bx=-dy*s,dx*s
		p.cut(color,{x+a,y+bx, tx+a,ty+bx, tx-a,ty-bx, x-a,y-bx},rim)
	end

	local stamps = if id==R.items.IDOL or id==R.items.POULTICE then Workshop else Materials
	stamps.draw(p,id,1)
	return b.layers
end

function M.init(surface: number, ids: {number})
	table.clear(cards)
	table.clear(held)
	for _,id in ids do
		-- Cut each pattern once. Four Keepers can carry the same item.
		local parts=printCard(id,94+surface)
		local copies={}
		for slot=1,4 do
			local card,err=world.mesh(parts,{visible=false,solid=false,tag="parcel"})
			assert(card,err)
			copies[slot]=card
		end
		cards[id]=copies
	end
end

function M.show(slot: number,id: number?,hand: vector?,face: number?)
	local card=if id and hand and cards[id] then cards[id][slot] else nil
	if held[slot] and held[slot]~=card then world.set(held[slot],{visible=false}) end
	held[slot]=card
	if card and hand then
		world.set(card,{visible=true, pos=hand-v(0,0,.027), size=v(face or 1,1,1)})
	end
end

return M
