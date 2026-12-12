-- Use the same hand-cut silhouette on a ticket, a recipe and a full-size
-- portrait. Bake the ink edges once per design in the artist's 30-unit space.
local Material = require("lib/material-stamps")
local Workshop = require("lib/workshop-stamps")
local Faces = require("lib/neighbour-stamps")
local Heirlooms = require("lib/heirloom-stamps")
local Magic = require("lib/magic-stamps")
local M = {}
local cache = {}
local ink = "#402631"

local function printBlock(id,tier)
	local pieces, p = {}, {}
	local function face(c,pts)
		table.insert(pieces,{color=c,points=pts})
	end
	function p.cut(color,pts,rim)
		if rim then
			local x,y=0,0
			for i=1,#pts,2 do x+=pts[i] y+=pts[i+1] end
			x*=2/#pts
			y*=2/#pts
			local edge={}
			for i=1,#pts,2 do
				local dx,dy=pts[i]-x,pts[i+1]-y
				local d=1+.95/math.max(.5,math.sqrt(dx*dx+dy*dy))
				edge[i],edge[i+1]=x+dx*d,y+dy*d+.24
			end
			face(ink,edge)
		end
		face(color,pts)
	end
	function p.dot(c,x,y,r,rim)
		if rim then table.insert(pieces,{color=ink,x=x,y=y+.23,r=r+.74}) end
		table.insert(pieces,{color=c,x=x,y=y,r=r})
	end
	function p.line(c,x,y,a,b,w,rim)
		local dx,dy=a-x,b-y
		local d=math.max(.001,math.sqrt(dx*dx+dy*dy))
		local nx,ny=-dy/d*w*.5,dx/d*w*.5
		if rim then p.line(ink,x,y+.22,a,b+.22,w+1.55) end
		face(c,{x+nx,y+ny,a+nx,b+ny,a-nx,b-ny,x-nx,y-ny})
	end
	if id=="bram" or id=="pip" or id=="lumi" then
		Faces.draw(p,id,tier)
	elseif id=="mitt" or id=="boot" or id=="lantern" or id=="mail" then
		Heirlooms.draw(p,id,tier)
	elseif type(id)=="string" or id==100 or id==101 then
		Workshop.draw(p,id,tier)
	elseif id>=110 then Magic.draw(p,id)
	else Material.draw(p,id) end
	return pieces
end

function M.draw(id,tier,x,y,size,angle)
	local key=if type(id)=="string" then id..(tier or 1) else id
	local pieces=cache[key]
	if not pieces then
		pieces=printBlock(id,tier)
		cache[key]=pieces
	end
	if angle then hud.tilt(x,y,angle) end
	local pts={}
	for _,part in pieces do
		if part.r then
			hud.circle(x+part.x*size,y+part.y*size,part.r*size,part.color)
		else
			table.clear(pts)
			for i=1,#part.points,2 do
				pts[i],pts[i+1]=x+part.points[i]*size,y+part.points[i+1]*size
			end
			hud.polygon(pts,part.color)
		end
	end
	if angle then hud.tilt() end
end

function M.product(recipe)
	local g=recipe.gives
	return g.gear or g.item or (if g.pick then "pick" else "blade"), g.pick or g.blade or 1
end

return M
