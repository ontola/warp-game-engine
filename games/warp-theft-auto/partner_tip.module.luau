-- The game is written for a duo. Someone who starts alone gets one short
-- card about it. It never pauses play, takes input or comes back later on.
local tip={}
local SHOWN=9
local FADE=.35
local title,line="BEST IN CO-OP","Frank's partner seat is free. Bring a second player!"

function tip.start(state) state.partnerTip={left=SHOWN} end

local function solo()
	local people,id=0,nil
	for _,p in players.list() do
		if not p.bot then people+=1; id=p.id end
	end
	return if people==1 then id else nil
end

-- The card waits behind anything that fills the view: the case board,
-- a film, the lift panel, an arrest.
local function covered(state,id)
	local seat=state.fleet.players[id]
	return not seat or seat.respawnIn or seat.inLift or seat.donutBreak or seat.weaponWheelOpen
		or state.storyBoard.owner==id or state.job.review==id
		or (state.director and state.director[id])
end

function tip.tick(state,dt)
	local card=state.partnerTip
	if not card then return end
	local id=solo()
	-- A partner joined, or everyone already sat down together.
	if not id then state.partnerTip=nil; return end
	card.hidden=if covered(state,id) then true else nil
	if card.hidden then return end
	card.left-=dt
	if card.left<=0 then state.partnerTip=nil end
end

function tip.draw(state,x,y,w,h)
	local card=state.partnerTip
	if not card or card.hidden then return end
	local s=math.max(.49,math.min(h/610,w/810,1.7))
	local alpha=math.clamp(math.min(card.left,SHOWN-card.left)/FADE,0,1)
	local width=math.min(w-30*s,math.max(hud.measure(title,24*s),hud.measure(line,18*s))+36*s)
	local size=math.min(18*s,18*s*(width-36*s)/hud.measure(line,18*s))
	local left,top=x+(w-width)/2,y+52*s
	hud.box(left,top,width,72*s,{.063,.118,.149,.93*alpha},8*s)
	hud.text(title,x+(w-hud.measure(title,24*s))/2,top+10*s,{size=24*s,color={1,.83,.38,alpha}})
	hud.text(line,x+(w-hud.measure(line,size))/2,top+42*s,{size=size,color={1,.965,.875,alpha}})
end

return tip
