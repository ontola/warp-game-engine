-- The whole couch wears the same upgrades, including late arrivals.
-- Jobs unlock two ranks. The third is earned by using the second.
local M = {
	mitt = {label="Digger Mitt", goal="Finish 12 cuts with the pick", target=12,
		effects={"+15% mining speed","+30% mining speed","+45% speed, wider stone cuts"}},
	boot = {label="Post Boots", goal="Run 140 m on the ground", target=140,
		effects={"+10% run speed","+20% run speed","+30% speed, higher jumps"}},
	lantern = {label="Moth Lantern", goal="Spend 180 mana", target=180,
		effects={"Warm light, +2 mana/s","Bright light, +4 mana/s","Wide light, +6 mana/s"}},
}
function M.reset()
	for _,item in {M.mitt,M.boot,M.lantern} do
		item.rank,item.xp,item.master=0,0,nil
	end
end

function M.train(item,amount,k)
	if item.rank~=2 then return end
	item.xp=math.min(item.target,item.xp+amount)
	if item.xp>=item.target then
		item.rank,item.master=3,k
	end
end
return M
