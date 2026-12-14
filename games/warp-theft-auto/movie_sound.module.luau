-- One shared dialogue track, even when every couch sees the film.
local movie_sound = {}
local clips={"biscotti_parking","guest_tower","biscotti_tins","gnocchi_mrrp","biscotti_exchange"}
local curves=require("movie_mouth")

function movie_sound.level(scene)
	local curve=curves[clips[scene.line]]
	if not curve then return 0 end
	local time=scene.at*25
	local i=math.floor(time)+1
	if i>=#curve then return 0 end
	local a=tonumber(string.sub(curve,i,i),16)
	local b=tonumber(string.sub(curve,i+1,i+1),16)
	return (a+(b-a)*(time%1))/15
end

function movie_sound.stop(scene)
	if scene.voice then sound.stop(scene.voice) end
	scene.voice,scene.spoken=nil,nil
end

function movie_sound.tick(scene,dt)
	if scene.spoken==scene.line then return end
	movie_sound.stop(scene)
	scene.spoken=scene.line
	local clip=clips[scene.line]
	if clip and sound.recorded(clip) then scene.voice=sound.play(clip,{db=-2}) end
end

return movie_sound
