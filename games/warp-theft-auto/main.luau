local city = require("world")
local cape = require("west-cape")
local map = require("map_edit")
local mobility = require("mobility")
local health = require("vehicle_health")
local district = require("district")
local ravioli = require("ravioli")
local interiors = require("interiors")
local room = require("room")
local lift = require("lift")
local traffic = require("traffic")
local drivers = require("traffic_drivers")
local population = require("population")
local impacts = require("impacts")
local harbor = require("harbor")
local daycycle = require("kit/daycycle")
local ambience = require("ambience")
local dispatch = require("dispatch")
local cinematic = require("cinematic")
local director = require("director")
local success = require("objective_success")
local instruments = require("instruments")
local stories = require("story_board")
local waypoint = require("waypoint")
local combat = require("combat")
local wheel = require("weapon_wheel")
local duty = require("duty")
local officer = require("officer")
local cruiser = require("cruiser")
local station = require("station")
local breakables = require("breakables")
local doors = require("doors")
local partnerTip = require("partner_tip")

local function join(player)
	mobility.join(state.fleet, player.id)
	state.fleet.players[player.id].bot = player.bot
end

-- Forward keeps Warp's daylight EV curve. Full meters each view, including
-- streets looking away from a lamp, with a tighter range after civil twilight.
local function outdoorExposure(clock)
	local sinceNoon = math.abs(clock.hour - 12)
	local t = math.clamp((sinceNoon - 6.45) / .70, 0, 1)
	local night = t*t*(3-2*t)
	if clock.exposureNight == night then return end
	clock.exposureNight = night
	light.set({exposure="auto", exposure_min=3+2.5*night, exposure_max=16, adapt_speed=6})
	post.set({bloom=.10-.065*night, saturation=1.04})
end

local function init()
	fx.warm_explosions()
	director.warm()
	state.seed = random.int(1, 1000000)
	local layout, baked = map.initial(state)
	state.city = city.build(state.seed, layout, baked)
	-- Explicit seeds retain the original traffic and delivery replay.
	local fresh = if game.fresh then game.fresh() else state.seed~=773439
	state.city.precinct = fresh
	lift.build(state.city)
	station.build(state.city)
	state.fleet = mobility.new(state.city)
	cruiser.warm(state.fleet)
	if fresh then state.fleet.waitingDriverCar=nil end
	state.interiors = interiors.new(state.city.buildings)
	state.doors = doors.new(state.city)
	traffic.add(state.fleet)
	for _, player in players.list() do join(player) end
	if fresh then
		local wanted,views=interiors.release_unused(state.interiors,state.city,state.fleet.players)
		interiors.load_visible(state.interiors,state.city,wanted,views)
		lift.doors(state.city,state.interiors.active)
	end
	state.population = population.new(state.city, state.seed)
	state.district = district.new()
	ravioli.warm()
	officer.warm()
	duty.warm()
	drivers.bind(state.fleet,state.population)
	state.combat = combat.new(state.fleet, state.population)
	state.clock = daycycle.new(16, 2400, "clear")
	daycycle.tick(state.clock, 0)
	-- A maritime cumulus layer shared by the streets, parks and flight views.
	-- Seed the fair-weather cover and breeze without advancing the city RNG.
	sky.clouds({
		coverage = .44 + .12 * (state.seed % 97) / 96,
		base = 1400, thickness = 1000, far = 36000,
		wind_x = 4 + 2 * (state.seed % 53) / 52, wind_z = 1.5,
		shadow = .5, steps = 36, light_steps = 4, aerial = false,
	})
	city.set_clock(state.city, state.clock.hour)
	stories.warm()
	waypoint.warm()
	state.storyBoard = {choice = 1}
	state.job = dispatch.new(state.city)
	if fresh then
		duty.start(state,"watch")
		cruiser.tick(state.fleet,false)
		partnerTip.start(state)
	end
	waypoint.update(state)
	outdoorExposure(state.clock)
end

local function tick(dt, input)
	health.tick(state,dt)
	daycycle.tick(state.clock, dt)
	local movie = cinematic.input(state,input)
	director.input(state,input)
	lift.input(state,input,dt)
	wheel.input(state, input)
	stories.input(state, input)
	duty.input(state,input,dt)
	mobility.tick(state.fleet, dt, input)
	breakables.tick(state.city.breakables, state.fleet, dt)
	drivers.tick(state.fleet,dt)
	district.tick(state,input,dt)
	-- Runtime stories can move all four players between the city and woods in
	-- one tick. Release the previous rooms and trunks before filling either pool.
	local wanted, views = interiors.release_unused(state.interiors,state.city,state.fleet.players)
	cape.update(state.city.cape,state.fleet.players)
	interiors.load_visible(state.interiors,state.city,wanted,views)
	lift.doors(state.city,state.interiors.active)
	mobility.cameras(state.fleet,dt,input)
	cinematic.tick(state,movie,dt)
	director.tick(state,dt)
	partnerTip.tick(state,dt)
	state.population.scene = if movie and not movie.done then movie else nil
	doors.tick(state.doors, state.city, state.fleet.players, state.population, dt)
	population.tick(state.population, state.city, state.fleet.players, dt, state.clock.hour, state.interiors)
	room.animatePets(state.interiors,state.population,dt)
	interiors.shadows(state.interiors,state.city,state.population,state.fleet.players)
	if state.storyCast then state.storyCast:tick(dt) end
	impacts.tick(state.population, state.fleet, dt)
	harbor.tick(state.fleet,city.on_land)
	combat.tick(state, dt, input)
	duty.tick(state,dt)
	if state.city.precinct then cruiser.tick(state.fleet,state.job.chase~=nil) end
	if state.story then stories.tick(state, dt, input)
	else dispatch.tick(state.job,state.fleet,dt,state) end
	success.tick(state.story or state.job)
	waypoint.update(state)
	ambience.headlights(state.fleet, state.clock)
	if game.tick() % 15 == 0 then
		outdoorExposure(state.clock)
		city.set_clock(state.city, state.clock.hour)
	end
	local film,relight=director.lights(state)
	ambience.engines(state.fleet)
	if relight or game.tick() % 4 == 0 then
		ambience.tick(state.fleet)
		ambience.lamps(state.city,state.fleet.players,state.clock,state.job.custody and state.fleet.internalAffairs,film)
	end
	ambience.weaponLights(state.clock,state.combat.players)
end

local function draw()
	for _, player in players.list() do
		if player.bot then continue end
		local x,y,w,h=hud.view(player.id)
		if director.draw(state,player.id,x,y,w,h) then continue end
		instruments.draw(state.city, state.fleet, state.job, player, state.story, state.storyBoard, stories.titles, state.combat.players[player.id])
		partnerTip.draw(state,x,y,w,h)
	end
end

-- The active case is available on request in the start menu.
local function caseSummary(top)
	if not state.job or not state.fleet then return end
	local w,h=hud.size()
	local k=math.min(hud.unit(),w/435,math.max(0,h-top)/132)
	if k<=0 then return end
	local width=390*k
	instruments.caseFile(state,(w-width)*.5,top+14*k,width,k)
end

return {
	interact_i = true,
	menu = caseSummary,
	init = init, tick = tick, draw = draw, player_joined = join,
	reload = function()
		map.reload(state)
		traffic.reload(state.fleet)
		drivers.bind(state.fleet,state.population)
		combat.reload(state)
	end,
	set_shop_lights = function(buildingId, enabled) return city.set_shop_lights(state.city, buildingId, enabled) end,
	get_layout = function() return map.definition(state) end,
	apply_layout = function(definition) return map.apply(state, definition) end,
	apply_story = function(definition)
		if definition.kind == "west-cape-layout" then return map.apply(state, definition) end
		local title, err = stories.start(state, definition)
		if title then waypoint.update(state) end
		return title, err
	end,
	player_left = function(player) mobility.leave(state.fleet, player.id) end,
}
