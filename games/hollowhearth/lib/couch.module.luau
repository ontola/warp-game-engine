-- Keep nearby players on the same piece of scenery. A party can split into
-- several groups. A folded map or recipe sheet belongs to just one seat.
local Keepers = require("lib/keepers")
local Frontier = require("lib/frontier")
local v = vector.create
local abs, min, max = math.abs, math.min, math.max
local M = { groups = {} }
local home

function M.reset(x0, y0)
	home = v(x0 + 3.5, y0 + 1, 0)
	table.clear(M.groups)
end

local function fits(g, k)
	local b = k.body
	-- A longer parting distance prevents flicker at the join boundary.
	local together = k.viewKey == g.leader.viewKey
	local w = max(b.x, g.r) - min(b.x, g.l)
	local h = max(b.y, g.t) - min(b.y, g.b)
	return w < (if together then 19 else 14) and h < (if together then 9 else 6)
end

local function group_views()
	local groups = M.groups
	table.clear(groups)
	local assignment = {}
	for _, k in Keepers.list() do
		local x,y = k.body.x,k.body.y
		local private = k.alive and (k.guide or k.mode == "make" or k.mode=="talk")
		local g
		if not private then
			for _, group in groups do
				if not group.private and fits(group,k) then g = group break end
			end
		end
		if not g then
			g = { members={}, leader=k, private=private, l=x,r=x,b=y,t=y, index=#groups+1 }
			table.insert(groups,g)
		end
		g.l,g.r = min(g.l,x),max(g.r,x)
		g.b,g.t = min(g.b,y),max(g.t,y)
		table.insert(g.members,k)
		k.panel = g.index
		assignment[k.id] = g.index
	end
	return assignment
end

local function frame(g,dt)
	local a = g.leader
	local shared = #g.members>1
	local split = #M.groups==2
	local dx,dy = (g.l+g.r)*.5-home.x,(g.t+g.b)*.5-home.y
	local near = math.clamp(min(15-abs(dx),10-abs(dy))*.2,0,1)
	local f = min(1,dt*6)
	local entering = a.viewKey~=a.id or a.shared~=shared or a.panels~=#M.groups
	-- Leave the bottom third clear for the speech card. Centre the
	-- conversation between the two puppets, also in a tall seat.
	if a.mode=="talk" and a.talking then
		local n=a.talking
		local goal=v((n.poseX+a.body.x)*.5,(n.y+a.body.y)*.5+.28,0)
		local z=if split then 6.85 else 5.85
		local f=if entering then 1 else math.min(1,dt*11)
		a.cam+=(goal-a.cam)*f
		a.couchZoom=z
		a.viewKey,a.shared,a.panels=a.id,false,#M.groups
		camera.set(a.id,{pos=a.cam+v(0,.04*z,z),target=a.cam,fov=50})
		return
	end
	if not shared and near<=0 and not entering then
		Frontier.camera(a,dt)
		a.couchZoom = nil
		return
	end
	-- At home include the roof and yard. Frame the whole stage at a bell.
	local x,y = home.x+dx,home.y+dy
	local s = Frontier.near(a)
	local z = 23*Keepers.zoom
	if s then
		x += math.clamp(s.x-x,-3,3)
		y += math.clamp(s.y-y,-1,1)
		z = if split then 21 else 13
	elseif near>0 then
		x -= math.clamp(dx*.45,-2.8,2.8)*near
		z += ((if split then 17.5 else 13.4)-23)*Keepers.zoom*near
	elseif shared then
		z = 15*Keepers.zoom
	end
	y += 1.6+.32*near
	-- The next doorway can be on the far edge of an extended house.
	-- Include everyone's blueprint without pulling the other players offscreen.
	local left,right=g.l,g.r
	for _,k in g.members do
		if k.ghost then
			left=min(left,k.ghost.x0)
			right=max(right,k.ghost.x0+k.ghost.w)
		end
	end
	if left<g.l or right>g.r then
		local half=if split then .37 else .76
		z=max(z,math.min(26,(right-left+3)/2/half))
		x=math.clamp(x,math.min(right+1.5-z*half,(left+right)*.5),math.max(left-1.5+z*half,(left+right)*.5))
	end
	local goal = v(x,y,0)
	-- Two side-by-side panels have half the horizontal field of view.
	if shared then
		local span = g.r-g.l + 2*abs((g.r+g.l)*.5-x)
		z = max(z,(span+6)*(if split then 1.30 else .68),(g.t-g.b+7)*1.25)
	end
	-- A hard cut on a split keeps the player on screen, even on a recall
	-- from a remote cavern. Smooth movement inside a panel.
	if entering or vector.magnitude(a.cam-goal)>20 then f = 1 end
	local cam = a.cam + (goal-a.cam)*f
	local last = a.couchZoom or 23*Keepers.zoom
	z = last + (z-last)*f
	local view = {pos=cam+v(0,.067*z,z),target=cam,fov=50}
	for _,k in g.members do
		camera.set(k.id,view)
		k.viewKey,k.shared,k.panels = a.id,shared,#M.groups
		k.cam,k.couchZoom,k.stageZoom = cam,z,if s then 1 else 0
	end
end

function M.tick(dt)
	local grouped = group_views()
	if not next(grouped) then return end
	-- Write each seat's actual camera, including a nonleader who may
	-- receive just their own camera in a streamed frame. Group only at draw.
	local seats = {}
	for i,k in Keepers.list() do seats[k.id]=i end
	camera.views(seats)
	for _,g in M.groups do frame(g,dt) end
	if #M.groups<#Keepers.list() then camera.views(grouped) end
end

return M
