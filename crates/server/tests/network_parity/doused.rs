use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, MovePlayer};

use super::commands::{resave_chunks, run};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "doused";

const STAND: [f64; 3] = [0.5, -60.0, 0.5];
const BESIDE: [f64; 3] = [2.5, -60.0, 0.5];
const SETTLE: Duration = Duration::from_millis(1500);
const SCENE: &[&str] = &[
    "gamerule natural_health_regeneration false",
    "tp @s 0.5 -60 0.5 -90 0",
    "fill -2 -61 -3 6 -61 3 stone",
    "tick freeze",
    "effect give @s minecraft:fire_resistance infinite 0 true",
    "setblock 0 -60 0 fire",
];
const STEP_OUT: &str = "setblock 0 -60 0 air";
const DOUSE: &str = r#"summon splash_potion 2.5 -58 0.5 {Motion:[0.0d,-0.5d,0.0d],Item:{id:"minecraft:splash_potion",count:1,components:{"minecraft:potion_contents":{potion:"minecraft:water"}}}}"#;
const LOOKS: &[&str] = &["data get entity @s Fire", "data get entity @s Health"];
const STEPS: &str = "tick step 10";
const CLEANUP: &[&str] = &["effect clear @s", "tick unfreeze"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, douse)])
}

fn step(session: &mut Session, command: &str) {
    session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
}

fn douse(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SCENE {
        step(session, command);
    }
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands in the fire", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    session.step("burns", &[play::client_tick_end()], SETTLE);
    step(session, STEP_OUT);
    let beside = MovePlayer { position: Some(BESIDE), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("steps out of the fire, still burning", &[play::move_player(&beside), play::client_tick_end()], SETTLE);
    step(session, DOUSE);
    step(session, STEPS);
    run(session, LOOKS);
    run(session, CLEANUP);
    resave_chunks(session, &["1 -60 1"]);
}
