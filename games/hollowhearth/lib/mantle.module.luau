-- Side-view marionette. Pieces are flat and rigid. Only the pins, the grip
-- and the hip travel; the folds and painted details move with their card.
local Art = require("lib/keeper-cutouts")
local Gear = require("lib/heirlooms")
local v = vector.create
local sin, cos, clamp, pi = math.sin, math.cos, math.clamp, math.pi
local M = {}
local slots, wardrobe = {}, {}

function M.init(clock: number)
	table.clear(wardrobe)
	local patterns=Art.outfits(clock)
	for i=1,4 do
		local p=Art.new(i,clock)
		slots[i]=p
		for _,name in {"arm","back","boot","farBoot"} do
			local hand=name=="arm" or name=="back"
			local set={gear=if hand then Gear.mitt else Gear.boot}
			for rank,layers in patterns[if hand then 1 else 2] do
				local id,err=world.mesh(layers,{visible=false,solid=false,tag="heirloom"})
				assert(id,err)
				set[rank]={id}
			end
			wardrobe[p[name]]=set
		end
		-- Each row clips one more layer to the hat in the row above.
		-- All silhouettes are warmed here. A swap only needs visibility.
		local hats={[0]={p.hat}}
		p.hat=nil
		for rank,layers in ipairs(patterns.hats) do
			local id,err=world.mesh(layers,{visible=false,solid=false,tag="keeper-hat"})
			assert(id,err)
			local cards=if rank>4 then table.clone(hats[rank-4]) else {}
			table.insert(cards,id)
			hats[rank]=cards
		end
		wardrobe[p.head]=hats
	end
end

local function stow(set)
	if set and set.last then
		for _,id in set.last do world.set(id,{visible=false}) end
		set.last=nil
	end
end

function M.hide(slot: number)
	for _,id in slots[slot] do
		world.set(id,{visible=false})
		stow(wardrobe[id])
	end
end

local function place(id, face, pos, angle, hat)
	local pose={visible=true, pos=pos, size=v(face,1,1), rot=v(0,0,face*angle)}
	world.set(id,pose)
	local set=wardrobe[id]
	if set then
		local rank=if set.gear then set.gear.rank else hat
		local cards=set[rank or 0]
		if set.last~=cards then stow(set) end
		if cards then
			for _,card in cards do world.set(card,pose) end
			set.last=cards
		end
	end
end

-- Project the physics rig onto the plane for the fall. Keep each cardboard
-- part at the same scale even if a joint has turned away from the viewer.
local function fallen(parts, human, face, hat)
	local hip, chest = humans.joint(human,"hips"), humans.joint(human,"chest")
	if not hip or not chest then return end
	local lean = math.atan2((hip.x-chest.x)*face,chest.y-hip.y)
	local function limb(name, origin, joint, z, offset)
		local dest=humans.joint(human,joint)
		if dest then
			local angle=math.atan2(dest.y-origin.y,(dest.x-origin.x)*face)
			place(parts[name],face,v(origin.x,origin.y,z),angle+offset)
		end
	end
	place(parts.body,face,v(hip.x,hip.y,.50),lean)
	place(parts.scarf,face,v(chest.x,chest.y,.34),lean-.24)
	place(parts.head,face,v(hip.x-.59*sin(lean)*face,hip.y+.59*cos(lean),.58),lean+.14,hat)
	limb("arm",chest,"hand_r",.66,0)
	limb("back",chest,"hand_l",.40,0)
	limb("boot",hip,"foot_r",.44,pi/2)
	limb("farBoot",hip,"foot_l",.30,pi/2)
end

-- Aim is in world coordinates. Work right-facing until the last transform
-- so the shoulder still meets the mitten when mirror-facing left.
function M.show(k: any, ranged: boolean, climbing: boolean, carrying: boolean?): (vector?, vector?)
	local p=slots[k.wslot]
	local b,face=k.body,k.face
	if not k.alive then
		fallen(p,k.human,face,k.hat)
		return nil,nil
	end
	local hook=k.hook
	local hanging=hook and hook.attached
	local wing=k.lift
	local beat=wing*sin(k.flap)
	local stroke=k.stroke
	if stroke then
		face=stroke.face
	elseif (k.fold or 0)>0 and not ranged then
		face=k.foldFace
	end
	local wind=if stroke then stroke.wind else 0
	local drive=if stroke then stroke.drive else 0
	local snap=if stroke then stroke.recoil else 0
	-- Card stays rigid. Let the ankle, hip and scarf absorb the landing
	-- in that order, with a much smaller spring back up.
	local landing=1-(k.land or 0)/.22
	local squash=(.32+.68*(k.weight or 0))*math.max(0,1-landing)*sin(landing*5.6+.5)
	local fold=sin(math.min(1,(k.fold or 0)/.24)*pi)
	local speed=clamp(math.abs(b.vx)/6.7,0,1)
	local air=not b.grounded and not climbing
	local t=math.floor(game.time()*16)/16
	local breath=sin(t*3.6+k.wslot)
	local hurt=clamp((k.hurt_t or 0)/.35,0,1)
	local step=if climbing then sin(b.y*4.5) else sin(k.stride or 0)*speed
	local turn=if k.roll>0 then clamp(1-k.roll/.26,0,1) else 0
	local curl=sin(turn*pi)
	local pivot=-2*pi*turn
	local lean=-.14*speed+.34*hurt+.026*breath
	lean+=.24*wind-.44*drive+.12*snap-.26*squash-.19*fold
	local walk=if air then .32+clamp(b.vy/30,-.24,.24) else step*.52
	local lift=if b.grounded then -.053*math.abs(step) else 0
	local aim=if ranged then math.atan2(k.aim[2],math.abs(k.aim[1])) else 0
	local kick=if ranged then clamp(k.swing/.12,0,1) else 0
	local root=.59+lift+.18*curl-.16*squash-.103*drive+.045*wind
	-- The body trails the line as a pendulum. Boots tuck up on the
	-- downbeat of the paper wings and hang loose on the return stroke.
	local sway=if hanging then clamp((hook.x-b.x)*face/math.max(1,hook.length),-.85,.85) else 0
	lean-=.36*sway+wing*.14
	walk+=wing*.27+beat*.16+(if hanging then .19 else 0)
	root+=.04*beat
	local c,s=cos(pivot),sin(pivot)
	local function at(x,y,z)
		return v(b.x+face*(c*x-s*(y-.88)),b.y+.88+s*x+c*(y-.88),z)
	end
	local function coat(x,y,z)
		return at(x*cos(lean)-y*sin(lean),root+x*sin(lean)+y*cos(lean),z)
	end
	-- Opposing boots take their stride from actual distance travelled.
	place(p.farBoot,face,at(-.108,root+.13*math.max(step,0),.32),pivot-walk-.13-.49*curl-.50*squash-.28*drive)
	place(p.boot,face,at(.094,root+.13*math.max(-step,0),.44),pivot+walk+.065+.64*curl+.49*squash+.19*drive)
	place(p.body,face,coat(0,0,.50),pivot+lean)
	local flutter=sin(t*6.2)*.10+sin(t*9.5)*.045+.32*snap-.39*squash-.29*drive
	place(p.scarf,face,coat(-.12,.51,.37),pivot+lean+.23-.37*speed+flutter-clamp(b.vy/38,-.3,.3))
	local nod=lean*.65+clamp(.19*aim,-.17,.23)-.09*kick-.13*curl-.12*snap
	if hook and not k.working then nod+=.19 end
	nod+=.08*beat
	local shoulder=coat(-.082+.052*drive,.418,.66)
	local direction=0
	if stroke then
		local d=stroke.target-shoulder
		direction=math.atan2(d.y,math.max(.04,d.x*face))
		nod+=.26*direction
	end
	place(p.head,face,coat(.018,.58+.018*breath-.072*curl,.58),pivot+nod,k.hat)
	local reach=if ranged then aim*.62+.035*breath+.17*kick elseif carrying then -.28-step*.13 else -.88-step*.24
	local other=if ranged then -.35+aim*.6 else -1.92+step*.5
	if stroke then
		-- An upward scoop uses the other folded point. In either
		-- direction the leading tip and sleeve line up at contact.
		local sign=if stroke.target.y-b.y-1 > math.abs(stroke.target.x-b.x)*.45 then -1 else 1
		local rest=1-drive-wind
		reach=rest*reach+wind*(if sign>0 then 2.03 else -1.32)+drive*direction+sign*.25*snap
		other=-1.92+.83*wind-.76*drive+.3*snap
		stroke.angle=rest*1.28+wind*(if sign>0 then 2.32 else -.82)
			+drive*(direction+sign*.55)+sign*.34*snap
	elseif fold>0 then
		reach,other=reach+1.24*fold,other+1.33*fold
	elseif climbing then
		reach,other=.2+step*1.1,.2-step*1.1
	elseif k.swing>0 and not ranged then
		reach=-.74+1.86*clamp(k.swing/.32,0,1)
	elseif not ranged then
		local rise=if air then clamp(b.vy/15,-1,1) else 0
		reach+=.59*rise-.37*squash
		other-=.49*rise+.25*squash
	end
	local back=coat(.115,.388,.39)
	local grip=nil
	if hook then
		other=math.atan2(hook.y-back.y,(hook.x-back.x)*face)
		grip=back+v(.48*cos(other)*face,.48*sin(other),0)
		if not k.working then reach=-1.42-.42*sway end
	elseif wing>0 and not stroke and not ranged then
		reach+=.53*wing-.27*beat
		other-=.42*wing+.17*beat
	end
	place(p.back,face,back,pivot+other)
	local angle=pivot+reach+.62*hurt-.39*curl
	place(p.arm,face,shoulder,angle)
	return shoulder+v(.48*cos(angle)*face,.48*sin(angle),0),grip
end

return M
