-- Splitscreen Club declarations and validation are game policy, not engine code.
-- When an edit applies: at the next start of the game (the settings list is read
-- once); each setting's label says when its value applies (live or next race).
local ships={"Interceptor","Phantom","Arrow","Titan","Viper","Comet"}
local specs={
 {key="race_mode",label="Race mode (next race)",kind="choice",default="Party",options={"Party","Grand Prix"}},
 {key="ship_1",label="Player 1 ship (next race)",kind="choice",default="Interceptor",options=ships},
 {key="ship_2",label="Player 2 ship (next race)",kind="choice",default="Interceptor",options=ships},
 {key="ship_3",label="Player 3 ship (next race)",kind="choice",default="Interceptor",options=ships},
 {key="ship_4",label="Player 4 ship (next race)",kind="choice",default="Interceptor",options=ships},
 {key="laps",label="Laps (next race)",kind="number",default=3,min=1,max=5},
 {key="difficulty",label="Difficulty (next race)",kind="choice",default="normal",options={"easy","normal","hard"}},
 {key="biome",label="World (next race)",kind="choice",default="random",options={"random","city","forest","cell","desert","ocean"}},
 {key="seed",label="Track seed, 0 = random (next race)",kind="number",default=0,min=0,max=99999},
 {key="ai_players",label="AI racers: auto is none with several players (next race)",kind="choice",default="auto",options={"auto","0","1","2","3","4","5"}},
 {key="quality",label="Graphics (live)",kind="choice",default="high",options={"performance","balanced","high"}},
 {key="boost_cost",label="Boost energy cost (live)",kind="number",default=22,min=5,max=50},
 {key="boost_duration",label="Boost duration % (next boost)",kind="number",default=100,min=50,max=200},
 {key="energy_refill",label="Energy regeneration % (live)",kind="number",default=100,min=0,max=300},
 {key="respawn_seconds",label="Crash recovery seconds (live)",kind="number",default=2,min=1,max=5},
 {key="weapon_pickups",label="Weapon pickups (next race)",kind="toggle",default=true},
 {key="base_speed",label="Cruise speed km/h (live)",kind="number",default=1000,min=600,max=1400},
 {key="wall_penalty",label="Wall hit penalty % (live)",kind="number",default=35,min=0,max=100},
 {key="wall_bounce",label="Wall bounce % (live)",kind="number",default=20,min=0,max=100},
 {key="centering",label="Nose centering when you let go % (live)",kind="number",default=0,min=0,max=100},
 {key="infinite_boost",label="Infinite boost: hold to boost, free (live)",kind="toggle",default=false},
}
local function validate(c)
 for _,s in ipairs(specs) do if s.key==c.key then
  if s.kind=="number" then return type(c.value)=="number" and c.value%1==0 and c.value>=s.min and c.value<=s.max end
  if s.kind=="toggle" then return type(c.value)=="boolean" end
  for _,v in ipairs(s.options) do if v==c.value then return true end end
 end end
 return false
end
local function live(c)
 return {cost=c.boost_cost,duration=1.25*c.boost_duration/100,refill=c.energy_refill/100,recovery=c.respawn_seconds,
  lod=c.quality=="performance" and 2.5 or (c.quality=="balanced" and 1.5 or 1),
  blur=c.quality~="performance",near_shadows=c.quality~="performance",
  infinite_boost=c.infinite_boost,
  -- 850 km/h is the sim's own cruise (TOP_SPEED 315 x 2.7 km/h per unit).
  speed_scale=c.base_speed/850.5,
  rail_penalty=c.wall_penalty/100,
  -- 100 is the original bounce; low values slide along the rail.
  rail_bounce=(c.wall_bounce or 100)/100,
  -- 0: the nose keeps its angle after you let go (no auto steer).
  centering=(c.centering or 0)/100}
end
return {specs=specs,validate=validate,live=live}
