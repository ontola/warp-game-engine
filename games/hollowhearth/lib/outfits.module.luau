-- The four columns are independent patterns. An unlocked pattern stays
-- in its seat's wardrobe for this world even when someone unplugs a pad.
local World = require("lib/world")
local Stores = require("lib/stores")
local T = require("content/tiles")
local M = { list={}, byId={} }
local wardrobes = {}

local function add(id, family, name, kind, tier, color, lines, cost, unlock)
	local item = { id=id, family=family, name=name, type=kind, tier=tier, color=color,
		lines=lines, cost=cost, unlock=unlock }
	M.byId[id] = item
	table.insert(M.list,item)
end

local function hat(family,color,site,names,rows)
	for tier=1,3 do
		local cost = if tier==1 then {[T.LOG]=2}
			elseif tier==2 then {[T.LOG]=3,[T.STONE]=3}
			else {[T.IRONBLOOM]=4}
		add(family..tier,family,names[tier],"hat",tier,color,rows[tier],cost,if tier>1 then site else nil)
	end
end

hat("lion","#dc3241",3,{"Lion Cub","Red Mane","Sun King"},{
	{"Swing your blade three times", "in a row to roar for 16 damage", "on both sides."},
	{"Every third swing roars for 26.", "Roll to ready a roar at once.", "Hit with a roar to heal 5 HP."},
	{"Roar on your third swing or", "right after a roll. Deal 42", "and heal nearby friends for 8."}
})
hat("swift","#14b7a9",2,{"Kite Cap","Gale Plume","Sky Dancer"},{
	{"Float while drawing the bow.", "A full draw calls down a", "ribbon of lightning."},
	{"Float while drawing the bow.", "At full draw, fork lightning", "to both sides of the arrow."},
	{"Float while drawing. Release", "at full draw for three bolts,", "a lift and your arrow back."}
})
hat("prism","#7942c8",4,{"Star Glass","Moon Prism","Aurora"},{
	{"Spend 24 mana with any wand", "to cast a star. It can hit", "again on the way back."},
	{"Every 24 mana casts a star", "and a spore that blooms on hit.", "Get 6 mana back."},
	{"Every 24 mana casts two stars", "and a blooming spore. Restore", "10 mana to everyone nearby."}
})
hat("hive","#ffcb2b",1,{"Bee Bonnet","Honeycomb","Queen Bee"},{
	{"A little bee fights for you,", "even while you dig or build.", "10 damage per dive."},
	{"Each dive deals 18 and heals", "the weakest nearby Keeper", "for 3 HP."},
	{"Dives deal 28 and heal 3 HP.", "Every third hit splashes honey", "for 36 damage instead."}
})

-- Display tiers in rows, ordered by family within each row.
local rows = {}
for i,item in M.list do rows[(item.tier-1)*4 + math.ceil(i/3)] = item end
M.list = rows

local function pin(id,name,color,lines,cost,site)
	add(id,id,name,"pin",1,color,lines,cost,site)
end
pin("spring","Spring Step","#ed548d",
	{"Press A again in midair", "for a second jump. Land", "to wind the spring."}, {[T.LOG]=2})
pin("spool","Tumbleweed","#22baae",
	{"Roll twice per second.", "Each roll deals 12 damage", "in a gust of thread."}, {[T.LOG]=2,[T.STONE]=1})
pin("bud","Heartleaf","#66b84c",
	{"Stand still to take root.", "Heal everyone close by", "for 4 HP every second."}, {[T.LOG]=4,[T.STONE]=2},5)
pin("shell","Pearl Guard","#376fcd",
	{"Block a hit every 8 seconds.", "The heavy shell costs you", "15% running speed."}, {[T.STONE]=4,[T.IRONBLOOM]=1},6)
pin("comet","Firefall","#f37526",
	{"Land hard to shake the earth.", "The longer you fall, the more", "it hurts. Up to 60 damage!"}, {[T.STONE]=3,[T.IRONBLOOM]=2},7)
pin("clock","Quick Tick","#e7ad24",
	{"Recover 5 mana per tile run.", "Natural mana recovery is", "cut in half."}, {[T.IRONBLOOM]=2,[T.LOG]=3},8)

function M.reset()
	table.clear(wardrobes)
end

function M.join(k)
	local seat = k.wslot or k.id
	local w = wardrobes[seat] or { sewn={}, nextGuard=0 }
	wardrobes[seat] = w
	k.wardrobe = w
	k.look, k.hat, k.pin, k.gearPage = 1, 0, 0, false
	k.combo, k.chainTime, k.weave, k.beeHits = 0, 0, 0, 0
	k.pinMeter, k.rootTime = 1, 0
	k.bursts, k.pinUses = 0, 0
end

function M.owned(k,i)
	return k.wardrobe.sewn[i]==true
end

function M.worn(k,i)
	return i==k.hat or i==k.pin
end

function M.status(k,i)
	local item = M.list[i]
	if M.worn(k,i) then return "Take off",true,"Equipped" end
	if M.owned(k,i) then return "Equip",true,"In your wardrobe" end
	if item.tier>1 and not M.owned(k,i-4) then
		return "Locked",false,"Make "..M.list[i-4].name.." first"
	end
	if item.unlock then
		local site = World.places[item.unlock]
		if not site.found then return "Locked",false,"Discover "..site.name end
		if item.tier==3 and not site.cleared then return "Locked",false,"Beat the guardian in "..site.name end
	end
	if item.type=="hat" and not k.wardrobe.first then return "Make & wear",true,"First hat is free" end
	if not Stores.has(k,item.cost) then return "Need supplies",false,"Gather the missing materials" end
	return "Make & wear",true,if Stores.near(k) then "Bag + Hearth stock" else "From your bag"
end

function M.choose(k)
	local i = k.look
	local item = M.list[i]
	local _,ready = M.status(k,i)
	if not ready then return false end
	if not M.owned(k,i) then
		local free = item.type=="hat" and not k.wardrobe.first
		if not free and not Stores.pay(k,item.cost) then return false end
		if free then k.wardrobe.first = i end
		k.wardrobe.sewn[i] = true
	end
	if item.type=="hat" then
		k.combo,k.chainTime,k.weave,k.beeHits = 0,0,0,0
	else
		k.rootTime = 0
	end
	k[item.type] = if M.worn(k,i) then 0 else i
	k.menuAge = 0
	sound.play("stitch",{at=vector.create(k.body.x,k.body.y+1,0),pitch=if M.worn(k,i) then 1 else .79})
	players.rumble(k.id,.17,.06)
	return true
end

function M.move(k,dx,dy)
	local row = math.min(3,(k.look-1)//4)
	local col = (k.look-1)-row*4
	if dy==0 then
		col = (col+dx) % (if row==3 then 6 else 4)
	else
		row = (row+dy)%4
		if row~=3 then col=math.min(3,col) end
	end
	k.look = 1+row*4+col
end

return M
