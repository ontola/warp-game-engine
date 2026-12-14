//! A host in the same program as the lobby (the browser page, the Android
//! app: host/src/lib.rs), instead of the GameNight daemon over a
//! websocket. What it can do is said outright in [`Caps`], never guessed
//! from how it is reached, and what the lobby asks of it are typed
//! [`Request`]s it takes after each tick.

use serde_json::Value;

/// What the host around the lobby can do.
#[derive(Clone, Debug, Default)]
pub struct Caps {
    /// It closes with its page or app, so the room offers no Quit (no Quit
    /// item in Start menus, no quitting exit door for the mouse).
    pub no_quit: bool,
    /// It starts no game without a player in the room, so the mouse's Play
    /// does not light up in an empty room.
    pub play_needs_player: bool,
    /// It can follow another room itself (`/play/?follow=CODE`); without, a
    /// visit opens that page in the system browser.
    pub follows_rooms: bool,
    /// No keyboard to join with (a phone or tablet): the room's controller
    /// card offers a controller or a phone only.
    pub no_keyboard: bool,
}

/// Something the lobby asks of the host around it.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    /// A party command, as the daemon would take it ({"type": "next"}, ...).
    Command(Value),
    /// The controller was absent for the whole grace period. A reserved
    /// seat can be reused here, unlike an explicit departure or removal.
    ControllerTimeout(String),
    /// A player took a phone profile from a door: `pending` is its pickup.
    RoomPickup { pending: String, player_id: String, swap: bool },
    /// Go to the room with this code (only with [`Caps::follows_rooms`]).
    VisitRoom(String),
}

/// The host in the same program: what it can do, and what it was asked.
#[derive(Debug, Default)]
pub struct Embedded {
    pub caps: Caps,
    pub requests: Vec<Request>,
}

impl Embedded {
    pub fn new(caps: Caps) -> Self { Embedded { caps, requests: vec![] } }

    /// The requests since the last take, oldest first.
    pub fn take(&mut self) -> Vec<Request> { std::mem::take(&mut self.requests) }
}
