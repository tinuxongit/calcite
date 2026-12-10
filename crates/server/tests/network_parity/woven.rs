use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, MovePlayer};

use super::commands::{resave_chunks, run};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "woven";

const STAND: [f64; 3] = [0.5, -60.0, 0.5];
const SETTLE: Duration = Duration::from_millis(1500);
const HURT_COOLDOWN: Duration = Duration::from_millis(700);
const SCENE: &[&str] = &[
    "gamerule natural_health_regeneration false",
    "gamerule show_death_messages false",
    "tp @s 0.5 -60 0.5 -90 0",
    "fill -4 -61 -4 4 -61 4 stone",
    "forceload add -16 -16 15 15",
    "tick freeze",
    "effect give @s minecraft:infested 120 0",
];
const HITS: usize = 16;
const HIT: &str = "damage @s 0.5 minecraft:generic";
const WOVEN: &[&str] = &["effect give @s minecraft:weaving 120 0"];
const DIE: &str = "kill @s";
const LOOKS: &[&str] = &[
    "execute store result score @s woven if entity @e[type=silverfish]",
    "scoreboard players get @s woven",
    "execute store result score @s woven run fill -4 -60 -4 4 -57 4 air replace cobweb",
    "scoreboard players get @s woven",
];
const CLEANUP: &[&str] = &["tp @e[type=silverfish] 2.5 -60 2.5", "kill @e[type=silverfish]", "scoreboard objectives remove woven", "effect clear @s", "forceload remove all", "tick unfreeze"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, weave)])
}

fn step(session: &mut Session, command: &str, wait: Duration) {
    session.step(&format!("/{command}"), &[play::chat_command(command)], wait);
}

fn weave(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SCENE {
        step(session, command, SETTLE);
    }
    run(session, &["scoreboard objectives add woven dummy"]);
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands still", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    for _ in 0..HITS {
        step(session, HIT, HURT_COOLDOWN);
    }
    run(session, WOVEN);
    step(session, DIE, SETTLE);
    session.defer_teleports();
    session.step("respawns", &[play::client_command(play::PERFORM_RESPAWN)], SETTLE);
    session.confirm_teleport();
    session.step("has arrived", &[], SETTLE);
    session.transcript.confirm_teleports = true;
    run(session, LOOKS);
    run(session, CLEANUP);
    resave_chunks(session, &["1 -60 1"]);
}
