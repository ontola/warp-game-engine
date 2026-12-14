-- Data shared by the public registration library and the consumer.
-- Records are rebuilt from checked fields. References stay inside a pack.
local T = require("content/tiles")
local M = {
	api="hollowhearth/1",
	kinds={"items","npcs","biomes","bosses","quests"},
	limits={items=18,npcs=3,biomes=6,bosses=12,quests=15},
}
local materials = {
	wood=T.LOG, stone=T.STONE, dirt=T.DIRT, snow=T.SNOW, mud=T.MUD, ice=T.ICE,
	sand=T.SAND, sandstone=T.SANDSTONE, basalt=T.BASALT, glowcap=T.GLOWCAP,
	amber=T.AMBER, verdigris=T.VERDIGRIS, ironbloom=T.IRONBLOOM,
	sunsteel=T.SUNSTEEL, embersilver=T.EMBERSILVER, crystal=T.CRYSTAL,
}
local soils = {grass=T.GRASS,dirt=T.DIRT,stone=T.STONE,sand=T.SAND,sandstone=T.SANDSTONE,
	snow=T.SNOW,ice=T.ICE,mud=T.MUD,basalt=T.BASALT}
local limits = {speed=40,dig=60,mana=12,jump=3}
local effects = {speed="% run speed",dig="% mining speed",mana=" mana/s",jump=" jump speed"}
local icons = {compass=true,feather=true,acorn=true,heart=true,bell=true,moon=true}
local faces = {fox=4,frog=5,rabbit=6}
local trees = {oak=true,pine=true,glowcap=true,none=true}

local function fields(row,allowed)
	assert(type(row)=="table","expected a record")
	for key in row do
		assert(type(key)=="string" and string.match(key,"^%a+$") and string.find(" "..allowed.." "," "..key.." ",1,true),
			"unknown field "..tostring(key))
	end
end

local function array(list,label,max)
	assert(type(list)=="table" and #list<=max,label.." must be an array of at most "..max)
	local n=0
	for i in list do
		assert(type(i)=="number" and i%1==0 and i>=1 and i<=#list,label.." must be a dense array")
		n+=1
	end
	assert(n==#list,label.." has missing entries")
	return list
end

local function text(s,label,max)
	assert(type(s)=="string" and #s<=max and string.find(s,"%S") and not string.find(s,"%c")
		and utf8.len(s),label.." needs a single line of up to "..max.." bytes")
	return s
end

local function id(s)
	assert(type(s)=="string" and #s<=40 and string.match(s,"^[a-z0-9][a-z0-9-]*$"),
		"expected a lowercase id (a-z, 0-9 and hyphens, max 40)")
	return s
end

local function num(value,label,lo,hi,default)
	if value==nil then value=default end
	assert(type(value)=="number" and value>=lo and value<=hi,label.." must be in "..lo..".."..hi)
	return value
end

local function int(value,label,lo,hi,default)
	value=num(value,label,lo,hi,default)
	assert(value%1==0,label.." must be an integer")
	return value
end

local function color(s)
	assert(type(s)=="string" and string.match(s,"^#%x%x%x%x%x%x$"),"expected a #rrggbb colour")
	return s
end

local function choice(options,value,label)
	assert(type(value)=="string" and options[value],"unknown "..label.." "..tostring(value))
	return options[value]
end

local read = {}

function read.items(d,r)
	fields(d,"id name icon color stat ranks cost workbench")
	choice(icons,d.icon,"icon")
	local max=choice(limits,d.stat,"stat")
	r.icon,r.color,r.stat=d.icon,color(d.color or "#25aeaf"),d.stat
	r.ranks,r.effects,r.rank={},{},0
	for i,n in array(d.ranks,"ranks",3) do
		r.ranks[i]=num(n,"rank",.1,max)
		assert(n>(r.ranks[i-1] or 0),"ranks must increase")
		r.effects[i]="+"..n..effects[d.stat]
	end
	assert(#r.ranks>0,"an item needs at least one rank")
	assert(d.workbench==nil or type(d.workbench)=="boolean","workbench must be a boolean")
	if d.cost~=nil then
		assert(type(d.cost)=="table","cost must be a material table")
		r.cost,r.workbench={},d.workbench
		local count=0
		for mat,n in d.cost do
			r.cost[choice(materials,mat,"material")]=int(n,"cost",1,999)
			count+=1
		end
		assert(count>=1 and count<=2,"a recipe needs one or two materials")
	end
end

function read.npcs(d,r)
	fields(d,"id name face site greeting")
	r.actor=choice(faces,d.face,"face")
	r.face=d.face
	r.site=int(d.site,"site",0,8,0)
	r.greeting=text(d.greeting or "Good to see you!","greeting",96)
	r.quests={}
end

function read.biomes(d,r)
	fields(d,"id name top under depth tree trees sky offset amp freq rough night")
	r.top=choice(soils,d.top,"top")
	r.under=choice(soils,d.under,"under")
	r.depth=int(d.depth,"depth",2,16,6)
	choice(trees,d.tree or "none","tree")
	if d.tree~="none" then r.tree=d.tree end
	r.trees=num(d.trees,"trees",0,.35,if r.tree then .18 else 0)
	r.sky=color(d.sky or "#9ccbe6")
	r.offset=num(d.offset,"offset",-12,18,0)
	r.amp=num(d.amp,"amp",0,20,6)
	r.freq=num(d.freq,"freq",.01,.05,.024)
	r.rough=num(d.rough,"rough",0,5,1.5)
	assert(d.night==nil or type(d.night)=="boolean","night must be a boolean")
	r.night=d.night==true
end

function read.bosses(d,r,refs)
	fields(d,"id name site puppet hp tempo reward")
	r.site=int(d.site,"site",1,8)
	r.puppet=int(d.puppet,"puppet",1,8,r.site)
	r.hp=int(d.hp,"hp",20,1000,160)
	r.tempo=num(d.tempo,"tempo",.6,1.6,1)
	if d.reward~=nil then r.reward=choice(refs.items,d.reward,"reward").key end
end

function read.quests(d,r,refs)
	fields(d,"id npc title offer thanks goal reward")
	local npc=choice(refs.npcs,d.npc,"npc")
	r.title=text(d.title,"title",36)
	r.offer=text(d.offer,"offer",96)
	r.thanks=text(d.thanks,"thanks",96)
	r.reward=choice(refs.items,d.reward,"reward").key
	local g=d.goal
	assert(type(g)=="table","quest needs a goal")
	r.kind,r.target=g.kind,1
	if g.kind=="bring" or g.kind=="mine" then
		fields(g,if g.kind=="bring" then "kind count material" else "kind count")
		r.target=int(g.count,"goal count",1,999)
		if g.kind=="bring" then
			r.material=choice(materials,g.material,"material")
			r.goal="Bring "..npc.name.." "..r.target.." "..g.material
		else r.goal="Finish "..r.target.." cuts with the pick" end
	elseif g.kind=="visit" then
		fields(g,"kind site")
		r.site=int(g.site,"site",1,8)
	elseif g.kind=="explore" then
		fields(g,"kind biome")
		local b=choice(refs.biomes,g.biome,"biome")
		r.biome,r.goal=b.key,"Explore "..b.name
	elseif g.kind=="defeat" then
		fields(g,"kind boss")
		local b=choice(refs.bosses,g.boss,"boss")
		r.boss,r.site,r.goal=b.key,b.site,"Defeat "..b.name
	else error("unknown quest goal "..tostring(g.kind)) end
	assert(#npc.quests<5,"at most five quests per neighbour")
	table.insert(npc.quests,r)
end

function M.read(pack,owner)
	assert(pack.api==M.api,"unsupported Hollowhearth content version")
	fields(pack,"api items npcs quests bosses biomes")
	local result,refs={},{}
	for _,kind in M.kinds do
		result[kind],refs[kind]={},{}
		for i,d in array(pack[kind] or {},kind,M.limits[kind]) do
			assert(type(d)=="table",kind.." entries must be records")
			local name=id(d.id)
			assert(not refs[kind][name],"duplicate "..kind.." id "..name)
			local record={key=owner..":"..name}
			if kind~="quests" then record.name=text(d.name,"name",if kind=="npcs" then 16 else 32) end
			read[kind](d,record,refs)
			result[kind][i],refs[kind][name]=record,record
		end
	end
	return result
end

return M
