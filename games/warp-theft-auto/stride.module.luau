-- A look keeps its proportions across distance changes. Individual effort
-- belongs to the resident, including when two neighbours share a look.
local stride = {}
local builds = {}

local function build(pop,c,id)
	-- Reserved workers have one authored body each. The ordinary street
	-- roster can be alarmed before kit/crowd has assigned the first look.
	local look = if c.profile then 0 else c.look
	if look==nil then
		local _,_,_,count = humans.room("resident")
		local key = id-1 + pop.seed%9973
		look = (key*31 + math.floor(key/8) + math.floor(key/64))%count
	end
	local pool = c.profile or c.pool or "resident"
	local key = if pool=="resident" then look else pool.."/"..look
	if builds[key] then return builds[key] end
	local speed,radius
	if humans.measure then
		local body = humans.measure(pool,look)
		-- Game tuning in metres and seconds. Taller runners cover a longer
		-- stride. Allow more space for the actual scaled silhouette.
		speed = 5.2 + 1.4*(body.height-1.75) + 1.45*(body.muscle-.5)
			- 2.6*(body.breadth-.94) - .029*math.max(0,body.age-42)
		radius = math.clamp(.015+.21*body.height*body.breadth,.32,.40)
	else
		-- Live games can reload scripts before the next engine launch.
		speed = 4.46 + (look*41%73)/72
		radius = .33 + .06*(look*29%73)/72
	end
	builds[key] = {speed=speed,radius=radius}
	return builds[key]
end

function stride.forResident(pop,c,id)
	if c.stride then return c.stride end
	local body = build(pop,c,id)
	-- No shared random stream: alarm order and camera selection can vary.
	local n = (pop.seed%2147483647 + id*7385609)%2147483647
	n = bit32.bxor(n,bit32.rshift(n,16))
	local effort = ((n*48271)%2147483647*16807)%2147483647 / 2147483647
	c.stride = {
		speed = math.clamp(body.speed+1.76*(effort-.5),3.05,6.2),
		radius = body.radius,
	}
	return c.stride
end

return stride
