-- Two errands per neighbour. Letters change hands at their destination,
-- so any Keeper can finish a route that someone else started.
return {
	{
		name="Bram", face="bram", place="Hearth", pitch=.78, item="mitt",
		{
			title="Stone Soup", goal="Bring Bram 3 stone", target=3,
			offer="My soup pot fell right through the stove!",
			tip="Dig by the tree east of the Hearth.",
			thanks="Three feet for the pot. Steady as a rock!"
		},
		{
			title="An Extra Chair", goal="Add a Room or Workshop at home",
			offer="Four hungry guests and only one chair.",
			tip="Press X in the yard. A Room will do.",
			thanks="Pull up a chair! I saved you the crust."
		},
	},
	{
		name="Pip", face="pip", place="Applefall", pitch=1.38, item="boot", site=1,
		{
			title="First Class", goal="Take Pip's letter to Bram", to=1,
			offer="Bram ordered a recipe. My wings are wet!",
			tip="Bram waits west of the Hearth door.",
			arrival="Is that my recipe? It smells of apples!",
			thanks="Pie for supper! Pip left you these boots."
		},
		{
			title="The Night Post", goal="Take Pip's letter to Lumi", to=3,
			offer="One more? Lumi's afraid I forgot her.",
			tip="Follow the western trail to Mooncap Wood.",
			arrival="My invitation! Who put glitter inside?",
			thanks="A dance! Let me stitch wings on your boots."
		},
	},
	{
		name="Lumi", face="lumi", place="Mooncap Wood", pitch=1.12, item="lantern", site=4,
		{
			title="Little Lights", goal="Touch the 3 fireflies above the caps", target=3,
			offer="My little lights flew off during rehearsal.",
			tip="Bounce on the pink caps to reach them.",
			thanks="All three! Take this lamp. They trust you."
		},
		{
			title="The Clock Below", goal="Carry the lamp into Clockwork Vault",
			offer="Something ticks under my stage. Go look?",
			tip="Climb down the well west of the bell.",
			thanks="A clock! Now we can dance in time."
		},
	},
}
