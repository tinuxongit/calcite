use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play;

use super::commands::run;
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "orb-merges";

const SETTLE: Duration = Duration::from_millis(1500);
const SCENE: &[&str] = &[
    "gamerule random_tick_speed 0",
    "tp @s 0.5 -60 0.5 -90 0",
    "fill 18 -61 -2 22 -61 2 stone",
    "tick freeze",
];
const BREAKS: usize = 48;
const GROW: &str = "setblock 20 -60 0 sculk";
const BREAK: &str = "setblock 20 -60 0 air destroy";
const SPAWNER: &[&str] = &["setblock 20 -60 0 spawner", "setblock 20 -60 0 air destroy"];
const MERGE_SCANS: &str = "tick step 45";
const LOOKS: &[&str] = &[
    "execute store result score @s orbs if entity @e[type=experience_orb]",
    "scoreboard players get @s orbs",
    "data get entity @e[type=experience_orb,limit=1,sort=furthest] count",
    "data get entity @e[type=experience_orb,limit=1,sort=nearest] count",
];
const CLEANUP: &[&str] = &["kill @e[type=experience_orb]", "scoreboard objectives remove orbs", "tick unfreeze"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, merge)])
}

fn step(session: &mut Session, command: &str) {
    session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
}

fn merge(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SCENE {
        step(session, command);
    }
    run(session, &["scoreboard objectives add orbs dummy"]);
    for _ in 0..BREAKS {
        run(session, &[GROW, BREAK]);
    }
    run(session, SPAWNER);
    step(session, MERGE_SCANS);
    run(session, LOOKS);
    run(session, CLEANUP);
}
