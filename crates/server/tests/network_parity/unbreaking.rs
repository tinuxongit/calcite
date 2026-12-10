use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, MovePlayer};

use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::sight::punch;
use super::spawned::type_id;

pub const GROUP: &str = "unbreaking";

const ZOMBIE: &str = "minecraft:zombie";
const STAND: [f64; 3] = [0.5, -60.0, 0.5];
const SETTLE: Duration = Duration::from_millis(1500);
const SCENE: &[&str] = &[
    "gamerule natural_health_regeneration false",
    "gamerule mob_drops false",
    "difficulty normal",
    "tp @s 0.5 -60 0.5 -90 0",
    "fill -2 -61 -3 6 -61 3 stone",
    "tick freeze",
    r#"summon zombie 2.5 -60 0.5 {NoAI:1b,Silent:1b,PersistenceRequired:1b,Health:200f,Rotation:[90f,0f],attributes:[{id:"minecraft:max_health",base:200.0d},{id:"minecraft:knockback_resistance",base:1.0d}]}"#,
    r#"item replace entity @s weapon.mainhand with iron_sword[enchantments={"minecraft:unbreaking":3}]"#,
    r#"item replace entity @s armor.chest with iron_chestplate[enchantments={"minecraft:unbreaking":3}]"#,
    r#"item replace entity @s armor.legs with iron_leggings[enchantments={"minecraft:unbreaking":1}]"#,
    "effect give @s minecraft:resistance infinite 4 true",
];
const HITS: usize = 12;
const RECOVER: &str = "tick step 20";
const BLOWS: usize = 6;
const BLOW: &str = "damage @s 4 minecraft:mob_attack by @e[type=zombie,limit=1]";
const LOOKS: &[&str] = &[
    "data get entity @s SelectedItem",
    "data get entity @s equipment",
    "data get entity @e[type=zombie,limit=1] Health",
];
const CLEANUP: &[&str] = &["kill @e[type=zombie]", "clear @s", "effect clear @s", "tick unfreeze"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, wear)])
}

fn run(session: &mut Session, command: &str) {
    session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
}

fn wear(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SCENE {
        run(session, command);
    }
    let kind = type_id(ZOMBIE);
    let zombie = session.transcript.spawned.iter().rev().find(|(_, spawned)| *spawned == kind).map(|(id, _)| *id).expect("the zombie was summoned");
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands still", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    for hit in 0..HITS {
        session.step(&format!("hits the zombie with the Unbreaking sword ({hit})"), &[play::attack(zombie), punch()], SETTLE);
        run(session, RECOVER);
    }
    for _ in 0..BLOWS {
        run(session, BLOW);
        run(session, RECOVER);
    }
    for command in LOOKS.iter().chain(CLEANUP) {
        run(session, command);
    }
}
