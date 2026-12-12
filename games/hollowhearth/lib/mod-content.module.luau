-- The main script owns this catalogue. A mod only supplies data.
local Schema = require("lib/mod-schema")
local R = require("content/recipes")
local baseRecipes = #R.recipes
local M = {catalog={},items={},cuts=0,awards={},bonus={speed=0,dig=0,mana=0,jump=0}}
local function recalculate()
	-- Multiple packs can affect the same stat. Keep movement and animation
	-- within the range of the best equipped charm of each kind.
	for stat in M.bonus do M.bonus[stat]=0 end
	for _,item in M.items do
		M.bonus[item.stat]=math.max(M.bonus[item.stat],item.ranks[item.rank] or 0)
	end
end

function M.mined()
	M.cuts+=1
end

function M.grant(key)
	local item=M.items[key]
	if not item or item.rank>=#item.ranks then return false end
	item.rank+=1
	recalculate()
	table.insert(M.awards,item)
	return true
end

-- Merge each file atomically, in Warp's module order. Conflicting actors
-- cannot share a puppet or stand in front of one another at the same bell.
local function merge(dest,used,pack)
	local reserved={}
	local function reserve(key)
		assert(not used[key] and not reserved[key],"already in use: "..key)
		reserved[key]=true
	end
	for _,kind in Schema.kinds do
		assert(#dest[kind]+#pack[kind]<=Schema.limits[kind],"too many "..kind)
		for _,r in pack[kind] do reserve(kind.."/"..r.key) end
	end
	for _,n in pack.npcs do
		reserve("puppet/"..n.face)
		if n.site>0 then reserve("neighbour at site "..n.site) end
	end
	for key in reserved do used[key]=true end
	for _,kind in Schema.kinds do
		for _,r in pack[kind] do table.insert(dest[kind],r) end
	end
end

local function notices(catalog)
	local list,featured={},{}
	for _,npc in catalog.npcs do table.insert(list,{npc=npc}) end
	for _,boss in catalog.bosses do table.insert(list,{boss=boss}) end
	for _,item in catalog.items do
		if item.cost then table.insert(list,{recipe=item}) end
	end
	for _,q in catalog.quests do
		if q.biome then featured[q.biome]=true end
	end
	for _,b in catalog.biomes do
		if not featured[b.key] then table.insert(list,{biome=b}) end
	end
	M.notices,M.pages=list,2+math.ceil(#list/3)
end

function M.install(packs,reset)
	local catalog,used={files={},errors={}},{}
	for _,kind in Schema.kinds do catalog[kind]={} end
	for _,file in packs do
		local data=file.content
		if type(data)~="table" or type(data.api)~="string" or not string.match(data.api,"^hollowhearth/") then continue end
		local ok,err=pcall(function()
			merge(catalog,used,Schema.read(data,file.id))
		end)
		if ok then table.insert(catalog.files,file.source)
		else
			local msg=file.source.."  "..tostring(err)
			table.insert(catalog.errors,msg)
			game.log(msg)
		end
	end
	if reset then M.cuts=0 end
	table.clear(M.awards)
	local previous=M.items
	M.catalog,M.items=catalog,{}
	for i=#R.recipes,baseRecipes+1,-1 do R.recipes[i]=nil end
	for _,item in catalog.items do
		local old=previous[item.key]
		if not reset and old then item.rank=math.min(old.rank,#item.ranks) end
		M.items[item.key]=item
		if item.cost then
			table.insert(R.recipes,{name=item.name,cost=item.cost,gives={charm=item.key},
				needs=if item.workbench then "workbench" else nil})
		end
	end
	recalculate()
	notices(catalog)
	return catalog
end

return M
