-- All three people use their own reserved Warp Human slot. This module
-- attaches the lounge's two costume props to their animated wrists only.
local don={}
local v=vector.create
local crest="assets/lounge/club-crest.glb"

function don.warm()
	world.warm(crest)
end

function don.build(pieces,anchors)
	local b=anchors[1]
	local cast={guards={},headPos=b.pos+v(-.075,1.39,0)}
	b.cast=cast
	for i,side in {-1,1} do
		local a=anchors[i+1]
		local id=world.spawn(crest,{pos=a.pos,visible=false,solid=false,tag="resident_prop"})
		table.insert(pieces,id)
		cast.guards[i]={pos=a.pos,prop=id,joint=if side<0 then "hand_l" else "hand_r"}
	end
end

function don.tick(b,pop,room)
	local cast,ids,t=b.cast,pop.rooms[room],pop.elapsed
	local active=pop.pedestrians.active
	for i,g in cast.guards do
		local id=ids[i+1]
		local c,actor=pop.residents[id],active[id]
		local idle=actor and c.pose=="idle" and not c.impact and not c.panic and not c.dead
		local hand=idle and humans.joint(actor,g.joint)
		if hand then
			local sway=math.sin(t*(.67+.27*i)+i)*.04
			humans.set(actor,{coil=(if i==1 then .14 else -.10)+sway})
			world.set(g.prop,{visible=true,pos=hand+v(-.023,-.05,0),rot=v(.16,c.yaw+sway,0)})
			g.showing=true
		elseif g.showing then
			if actor then humans.set(actor,{coil=0}) end
			world.set(g.prop,{visible=false})
			g.showing=false
		end
	end
	local host,actor=pop.residents[ids[1]],active[ids[1]]
	if actor then cast.headPos=humans.head(actor) or cast.headPos end
	return actor and host.pose=="sit" and not host.panic and not host.impact and not host.dead
end
return don
