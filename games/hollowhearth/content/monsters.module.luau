-- Monster numbers. Every attack has a warning (`tell`, seconds) before it
-- lands. Numbers apply at once; a new kind at the next world.

return {
	mite = {
		name = "Burrowmite", hp = 18, speed = 3.4, damage = 9,
		size = { 0.9, 0.6 },
		tell = 0.55, -- glows red and shivers before it leaps
		leap = { 8.5, 8.0 }, -- speed out and up
		cooldown = 1.6, range = 4.5,
		color = "#5a4330", tell_color = "#ff3b2f",
	},
	hollowed = {
		name = "Hollowed", hp = 55, speed = 1.7, night_speed = 2.2, damage = 20,
		size = { 0.7, 1.8 },
		tell = 0.75, -- winds up (coil) with a red glow in its hand
		reach = 1.7, cooldown = 1.4,
	},
	rootmother = {
		name = "The Rootmother", hp = 520, per_player = 0.45, -- hp x (1 + per_player x (people - 1))
		speed = 1.2,
		spike = { tell = 0.95, damage = 24, every = 2.6, width = 1.6, height = 4.0 },
		slam = { tell = 0.9, damage = 30, radius = 4.5, every = 5.0 },
		brood = { tell = 0.7, count = 2, every = 9.0 },
		color = "#5b3a24", core = "#ff6a3d",
	},
	-- How many at once, per person in the world.
	cap_day = 5, cap_night = 9,
	-- Seconds between spawn tries per person.
	spawn_every = 1.3,
	-- Where: tiles from the person (out of view), and never near a Hearth.
	day_ring = { 22, 40 }, night_ring = { 13, 21 }, hearth_safe = 14,
}
