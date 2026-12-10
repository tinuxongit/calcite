use std::net::SocketAddr;
use std::time::Duration;

use super::commands::{run, step_ticks_in_phase, synced_command};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "blast-drops";
const SETTLE: Duration = Duration::from_millis(1500);
const BLAST_TICKS: u64 = 2;
const SCENE: &[&str] = &[
    "gamerule natural_health_regeneration false",
    "tp @s 0.5 -60 0.5",
    "fill 10 -61 -2 14 -61 2 minecraft:dirt",
    "fill 11 -60 -1 13 -60 1 minecraft:oak_log",
    "setblock 12 -59 0 minecraft:gravel",
    "tick freeze",
];
const PRIMED: &str = "summon tnt 12.5 -59 2.5 {fuse:1s}";
const LOOKS: &[&str] = &[
    r#"tellraw @s {"nbt":"Pos","entity":"@e[type=item]"}"#,
    r#"tellraw @s {"nbt":"Motion","entity":"@e[type=item]"}"#,
    r#"tellraw @s {"nbt":"Item","entity":"@e[type=item]"}"#,
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, blow_up)])
}

fn blow_up(session: &mut Session) {
    run(session, SCENE);
    let primed = synced_command(session, PRIMED, SETTLE);
    step_ticks_in_phase(session, primed, BLAST_TICKS);
    run(session, LOOKS);
    run(session, &["kill @e[type=item]", "tick unfreeze"]);
}
