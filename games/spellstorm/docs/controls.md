# Spellstorm controls

Pads and keyboard plus mouse both play the whole game. The start and pause
menu shows the keys as soon as someone plays on the keyboard (`menu.rs`,
from `mouse::CONTROLS`).

## Keyboard and mouse (`app/src/mouse.rs`)

| Input | Pad | Does |
| --- | --- | --- |
| WASD | left stick | walk |
| mouse | right stick | aim at the floor under the cursor |
| 1 2 3 4 | A B X Y | load an element |
| Shift + 1-4 | LB + face | the second element of that pair |
| middle button + flick | face | up lightning (Y), down poison (A), left water (X), right fire (B); Shift for the second set |
| LMB (hold) | right stick pushed | staff bolts |
| RMB | RT | cast ahead |
| F | RB | sword; hold and let go: burst |
| Space | LT | dodge roll |
| Q | LS | plant a trap |
| E | RS | enchant; hold: shake the staff empty |
| R, Z, C | D-pad up, left, right | last spell, saved spells |
| Esc / Enter | Start | menu (in the menu: Space or Enter choose, Backspace back) |
| Tab | Back | the host's (lobby) |

The mouse aims absolutely: the ray under the cursor meets the floor at the
wizard's height and the wizard aims there. The pointer itself is the
system's crosshair (`Game::crosshair`): drawn by the browser or the OS at
the screen's rate, it never lags behind a slow frame, which a reticle drawn
in the game did (Joep). The mouse takes the aim once it moves; a pushed
stick takes it back. While the middle button is held the aim stays put and
a cross of the four elements shows round the pointer.
The keyboard player is the host seat bound to the keyboard
(`app::seat_device`), or the first seat when no host says.

The engine side: `Game::key_layout` gives a game its own keys for the whole
keyboard (Spellstorm switches between its play and menu layouts), and
`Game::crosshair` turns the system pointer into a crosshair while the mouse is free.
