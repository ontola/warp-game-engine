# Spellstorm sound judge

## Round 0: rework (26)

The player bus is overbearing (70.4% share in calm) due to a piercing synth-chirp soul pickup, a comical cartoon load sound, and a loud bolt. Enemy telegraphs are buried in combat, and the victory stinger sounds like a cheap alarm.

- calm: Player bus dominates at 70.4% share; soul pickup is a piercing high-pitched retro chirp and load sounds like a cartoon boing. at 00:06
- calm: Ambience bed is too quiet (-34 LUFS) and immediately crushed by 6 dB of ducking whenever a bolt fires. at 00:01
- fight: Enemy attacks and telegraphs (enemy_shot, lob, monster_dash) are masked by player bolts and big spell booms. at 00:04
- boss: Impact and bolt machine-gun rapidly (3.8 and 2.5 starts/s), cluttering the midrange and flattening dynamics (LRA 3.5 LU). at 00:07
- boss: Victory sound at the end is a harsh, jarring high-pitched alarm/screech rather than a rewarding stinger. at 00:18

Changes:
- bus player.db = -3: Bring player share well under the 70% hard bound in calm and stop masking enemies and world.
- bus enemies.db = 3: Make enemy attacks and telegraphs cut through spell and player layers in fight and boss.
- bus ambience.db = 12: Raise the chapel room bed so calm feels atmospheric rather than empty.
- master master.duck_db = 3: Reduce ambience ducking from 6 dB to 3 dB so the room tone doesn't vanish on every bolt.
- master master.duck_threshold = -18: Only duck ambience on actual loud combat bursts, not routine footsteps or light casts.
- master master.threshold = -10: Ease master bus compression (currently hitting 7.1 dB GR in boss) to restore punch and LRA.
- sound bolt.db = -11: Bolt fires constantly (2.0-2.5/s) and dominates the player bus; tucking it 3 dB reduces fatigue.
- sound bolt.cooldown = 0.09: Prevent machine-gunning when three wizards spam bolts simultaneously.
- sound impact.db = -12: At 3.8 starts/s in boss, impacts create a harsh transient wall.
- sound impact.cooldown = 0.08: Thin out dense impact clusters during rapid fire.
- sound soul.db = -14: Tuck the loud soul pickup sound so it sits gently in the mix.
- sound enemy_shot.db = -5: Clearer audio telegraph for incoming enemy projectiles.
- sound lob.db = -4: Make enemy lobbed attacks audible over combat chaos.

Chosen again: soul, load, victory
## Round 1: tweak (33)

The bus balance and ambience bed are much healthier now, and the replacement recordings for soul, load, and victory eliminated the worst tonal eyesores. However, high-rate impacts and zaps still machine-gun during the boss fight, and a couple of recordings (bolt and enemy_shot) sound cheap and synthy.

- boss: impact still fires at 3.7 starts/s and creates a dense clattering wall that flattens dynamics (LRA 4.7 LU, compressor hitting 5.7 dB GR). at 00:05
- calm: bolt and zap have cheap, retro-synth laser transients that clash with the dark chapel atmosphere when spammed. at 00:03
- fight: enemy_shot sounds like an 8-bit arcade pew rather than a dangerous dark-fantasy projectile. at 00:08
- calm: soul pickup is a pleasant chime now, but still slightly too dry and pokey at 0.6/s. at 00:13

Changes:
- master master.threshold = -8.0: Reduce master compressor gain reduction in boss (currently 5.7 dB) and open up the 4.7 LU loudness range.
- master master.ratio = 2.0: Gentler compression ratio so big boss slams and novas retain transient punch.
- bus spells.db = -1.5: Spells take 41% share in boss and mask enemies/world; a slight trim creates breathing room.
- bus world.db = 3.0: World prop breaks and chips are buried at 0.3%-2.5% share; bringing them up adds tactile physical detail.
- sound impact.cooldown = 0.14: At 3.7 starts/s in boss, impacts still machine-gun; a longer cooldown forces cleaner spacing.
- sound impact.db = -14.0: Tuck continuous spell hit noise 2 dB further so big signature spells and enemy telegraphs stand out.
- sound bolt.cooldown = 0.13: At 2.5 starts/s in boss, basic bolt firing is still too busy across three bots.
- sound bolt.db = -13.0: Soften basic primary fire another 2 dB so it acts as rhythm rather than lead.
- sound zap.db = -11.0: Zap has a sharp high-frequency transient that pokes out aggressively in calm and boss.
- sound zap.cooldown = 0.14: Prevent rapid zap triggers from stacking into harshness.
- sound soul.db = -17.0: The new chime is much better, just needs to sit 3 dB quieter in the background.
- sound load.cooldown = 0.12: At 1.4 starts/s in boss, weapon loading clicks add unnecessary clutter.

Chosen again: bolt, enemy_shot, zap
## Round 2: tweak (38)

Overall balance, headroom, and dynamics are in a great spot across all three scenarios, with big boss telegraphs and spells landing cleanly. A few dry/synthetic recordings (impact, lob, prop_chip) and some rapid-fire clutter on load and impact still cheapen the texture.

- calm: prop_chip sounds like a dry, hollow wooden tap or mouth pop rather than stone/wood debris chipping in a reverberant chapel. at 00:05
- fight: lob has a cheesy retro synth-sweep character and monster_dash sounds slightly dry and papery. at 00:08
- boss: impact still clusters at 3.0 starts/s with a dry, boxy cardboard thud, while load clicks (1.3/s) add busy mechanical chatter under the spells. at 00:09

Kept round 2's mix in sounds/mix.json.
