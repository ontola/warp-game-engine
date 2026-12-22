local missions = require("missions")
local opening = require("opening")
local Cast = require("story_cast")
local passenger = require("story_passenger")
local race = require("story_race")
local duty = require("duty")
local station = require("station")
local board = {warm=missions.warm}
local rally = require("story_rally")
local shots = require("mission_shots")
local cases = {"bank","air","beat","beat"}
local examples = {[5]=passenger,[6]=race,[7]=rally}
board.titles = {"Bank Run","Air Support","Walking the Beat","Next street call",passenger.title,race.title,rally.title,"Undercover at the Tower","Harbor dispatch"}

function board.clear(state)
	if state.story then missions.stop(state.story, state.storyCast) end
	duty.stop(state)
	opening.stop(state.job)
	state.story, state.storyCast = nil, nil
end

function board.start(state, definition, owner)
	if state.job.pendingReport or state.job.wanted or state.job.review then return nil,"Case notes unavailable during an investigation" end
	local checked, err = missions.validate(definition)
	if not checked then return nil, err end
	if not owner then
		for _, player in players.list() do if not player.bot then owner = player.id; break end end
	end
	if not owner or not state.fleet.players[owner] then return nil, "Join a local seat before starting a story" end
	local cast = Cast.new(state.fleet, state.population)
	local active, message = missions.start(checked, state.fleet, cast, owner, state.population.avatars)
	if not active then cast:clear(); return nil, message end
	board.clear(state)
	state.storyCast, state.story = cast, active
	state.storyBoard.owner = nil
	shots.storyStart(state, active)
	return active.title
end

-- The board uses the same interact button as the lift and vehicles.
-- The separate route shortcut only applies away from the board.
function board.input(state, input)
	local locked=state.job.pendingReport or state.job.wanted or state.job.review
	for _,p in state.fleet.players do
		p.atStation=p.building==state.city.station.room
		p.byNotes=station.near(state.city,p)
		if p.byNotes or locked then p.locateHQ=nil end
	end
	if locked then state.storyBoard.owner=nil; return end
	state.storyBoard = state.storyBoard or {choice=1}
	local menu = state.storyBoard
	if menu.owner then
		local reader=state.fleet.players[menu.owner]
		if not reader or not reader.byNotes or reader.bot then menu.owner=nil end
	end
	for _, player in players.list() do
		local id = player.id
		local keys = input[id] and input[id].pressed
		if player.bot or not keys then continue end
		local p=state.fleet.players[id]
		if menu.owner == id then
			if keys.north or keys.east then menu.owner = nil
			elseif keys.left then menu.choice=(menu.choice-2)%#board.titles+1
			elseif keys.right then menu.choice=menu.choice%#board.titles+1
			elseif keys.up then menu.choice=(menu.choice-4)%#board.titles+1
			elseif keys.down then menu.choice=(menu.choice+2)%#board.titles+1
			elseif keys.south then
				if examples[menu.choice] then
					local _, err = board.start(state, examples[menu.choice], id)
					menu.message = err
				else
					board.clear(state)
					if cases[menu.choice] then
						duty.start(state,cases[menu.choice],menu.choice==4)
						if menu.choice==4 then state.job.nextCall=0 end
					elseif menu.choice==8 then state.job.intro=opening.new(state.city) end
					menu.owner = nil
				end
			end
			input[id] = {}
		elseif p and p.byNotes and keys.north then
			-- A simultaneous second press must not fall through to a vehicle.
			if not menu.owner then menu.owner,menu.message=id,nil end
			input[id]={}
		elseif not menu.owner and p and not p.byNotes and not p.inLift and keys.west then
			p.locateHQ=not p.locateHQ
			input[id]={}
		end
	end
end

function board.layoutChanged(state)
	missions.layoutChanged(state.story,state.storyCast)
end

function board.tick(state, dt, input)
	if not state.story then return end
	local before = state.story.status
	missions.tick(state.story, state.fleet, state.storyCast, dt, input)
	if before == "active" and state.story.status ~= "active" then shots.storyEnd(state, state.story) end
end

return board
