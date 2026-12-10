use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, MovePlayer};

use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::sight::punch;
use super::spawned::type_id;

pub const GROUP: &str = "thorns";

const ZOMBIE: &str = "minecraft:zombie";
const STAND: [f64; 3] = [0.5, -60.0, 0.5];
const SETTLE: Duration = Duration::from_millis(1500);
const SCENE: &[&str] = &[
    "gamerule natural_health_regeneration false",
    "difficulty normal",
    "tp @s 0.5 -60 0.5 -90 0",
    "fill -2 -61 -3 6 -61 3 stone",
    "tick freeze",
    r#"summon zombie 2.5 -60 0.5 {NoAI:1b,Silent:1b,PersistenceRequired:1b,Health:100f,Rotation:[90f,0f],DeathLootTable:"minecraft:empty",attributes:[{id:"minecraft:max_health",base:100.0d},{id:"minecraft:knockback_resistance",base:1.0d}],equipment:{chest:{id:"minecraft:diamond_chestplate",count:1,components:{"minecraft:enchantments":{"minecraft:thorns":3}}},legs:{id:"minecraft:iron_leggings",count:1,components:{"minecraft:enchantments":{"minecraft:thorns":1}}}}}"#,
    "item replace entity @s weapon.mainhand with stone_sword",
];
const STRIKES: usize = 8;
const RECOVER: &str = "tick step 20";
const LOOKS: &[&str] = &[
    "data get entity @s Health",
    "data get entity @e[type=zombie,limit=1] Health",
    "data get entity @e[type=zombie,limit=1] equipment",
    "data get entity @s SelectedItem",
];
const CLEANUP: &[&str] = &["kill @e[type=zombie]", "clear @s", "effect clear @s", "tick unfreeze"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, strike)])
}

fn run(session: &mut Session, command: &str) {
    session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
}

fn strike(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SCENE {
        run(session, command);
    }
    let kind = type_id(ZOMBIE);
    let zombie = session.transcript.spawned.iter().rev().find(|(_, spawned)| *spawned == kind).map(|(id, _)| *id).expect("the zombie was summoned");
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands still", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    for strike in 0..STRIKES {
        session.step(&format!("hits the thorny zombie ({strike})"), &[play::attack(zombie), punch()], SETTLE);
        run(session, RECOVER);
    }
    for command in LOOKS.iter().chain(CLEANUP) {
        run(session, command);
    }
}
