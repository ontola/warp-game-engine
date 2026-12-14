-- Brass Trail. A self-contained Hollowhearth content mod.
local mod = require("lib/mod")
local items, npcs, quests = mod.items, mod.npcs, mod.quests

items.register {
	id="compass", name="Trail Compass", icon="compass", color="#259cbd",
	stat="speed", ranks={5,10,20},
}
items.register {
	id="acorn", name="Amber Acorn", icon="acorn", color="#efa539",
	stat="dig", ranks={5,10,15}, cost={wood=2},
}
items.register {
	id="feather", name="Owl Feather", icon="feather", color="#9655bd",
	stat="jump", ranks={1.5},
}

npcs.register {
	id="fenn", name="Fenn", face="fox", site=0,
	greeting="The trail's open again! Save a warm seat for me.",
}
mod.biomes.register {
	id="vale", name="Frostpetal Vale", top="snow", under="ice", depth=5,
	tree="glowcap", trees=.28, sky="#6a5d8c", offset=4, amp=5, rough=1,
}
mod.bosses.register {
	id="owl", name="The Button-Eyed Owl", site=1, puppet=4,
	hp=85, tempo=1.12, reward="feather",
}

quests.register {
	id="frame", npc="fenn", title="A Wobbly Needle",
	offer="My compass still points north. The rest fell off!",
	goal={kind="bring", material="wood", count=2},
	thanks="A snug little case. Hold it up to the sun!", reward="compass",
}
quests.register {
	id="snow", npc="fenn", title="Petals in the Snow",
	offer="Mushrooms in the snow? See if my map is right.",
	goal={kind="explore", biome="vale"},
	thanks="They do grow there! I'll ink in the path.", reward="compass",
}
quests.register {
	id="buttons", npc="fenn", title="Who Took the Buttons?",
	offer="That owl stole my buttons. Ring the right bell in Applefall!",
	goal={kind="defeat", boss="owl"},
	thanks="My coat buttons up again. Take the brass one!", reward="compass",
}

return mod.export()
