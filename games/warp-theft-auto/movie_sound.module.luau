-- One shared dialogue track, even when every couch sees the film.
local movie_sound = {}
local clips={"biscotti_parking","guest_tower","biscotti_tins","gnocchi_mrrp","biscotti_exchange"}
local curves=require("movie_mouth")

function movie_sound.level(scene)
	if scene.asking then
		-- Six syllables with a short pause before "son".
		local level=0
		for _,beat in {.14,.42,.71,.90,1.17,1.78} do
			level=math.max(level,1-math.abs(scene.at-beat)/.17)
		end
		return level*.68
	end
	return movie_sound.clipLevel(clips[scene.line],scene.at)
end

function movie_sound.clipLevel(clip,at)
	local curve=curves[clip]
	if not curve then return 0 end
	local time=at*25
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
	movie_sound.play(scene,clips[scene.line])
end

function movie_sound.play(scene,clip)
	if scene.spoken==clip then return end
	movie_sound.stop(scene)
	scene.spoken=clip
	if clip and sound.recorded(clip) then scene.voice=sound.play(clip,{db=-2}) end
end

return movie_sound
