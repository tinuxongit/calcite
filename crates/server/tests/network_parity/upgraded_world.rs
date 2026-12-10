use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play;

use super::pair::Pair;
use super::party::{Party, drive_parties};
use super::players::OPERATOR;
use super::sight::short_view;

pub const GROUP: &str = "upgraded-world";
pub const VIEW_DISTANCE: u8 = 2;
const CONSOLE: &[&str] = &["gamerule random_tick_speed 0", "tick freeze"];
const GENERATION: Duration = Duration::from_secs(20);
const TO_THE_EDGE: &str = "tp @s ~-96 ~ ~";

pub fn set_up(pair: &mut Pair) {
    pair.run_console_answered(CONSOLE);
}

pub fn drive(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    drive_parties((vanilla, None), (ours, None), GROUP, explore)
}

fn explore(party: &mut Party<'_>) {
    party.join(OPERATOR);
    party.step(OPERATOR, "shortens view", &[short_view()]);
    party.confirm_teleports(OPERATOR);
    party.step_while_generating(OPERATOR, "watches the saved terrain load", &[play::chat_command("gamemode spectator")], GENERATION);
    party.step_while_generating(OPERATOR, "flies to the edge of the saved terrain", &[play::chat_command(TO_THE_EDGE)], GENERATION);
    party.leave(OPERATOR);
}
