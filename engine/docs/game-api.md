# Game integration

## Local sessions

Hosts call Game::join_player. Only Joined receives controls immediately.
Queued means the game recorded a place for the next round. Rejected means
it made no reservation. The legacy boolean callback reports immediate joins only.
For games with fixed simulation slots, keep a session::RoundRoster per round.
Pass the original slot count to active, leave and queue. Reset the roster
when installing the next round. SpaceRacer keeps bots in departed slots.
