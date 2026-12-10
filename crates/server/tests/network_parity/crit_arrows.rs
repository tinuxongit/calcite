use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, ItemAction, MovePlayer};

use super::interaction::{MAIN_HAND, Sequence, single};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "crit-arrows";

const STAND: [f64; 3] = [0.5, -60.0, 0.5];
const SETTLE: Duration = Duration::from_millis(1500);
const FULL_DRAW: Duration = Duration::from_millis(1600);
const AT_PIG: [f32; 2] = [-90.0, 8.0];
const SCENE: &[&str] = &[
    "gamerule natural_health_regeneration false",
    "gamerule mob_drops false",
    "tp @s 0.5 -60 0.5 -90 0",
    "fill -2 -61 -6 14 -61 6 stone",
    "fill 12 -60 -6 12 -56 6 stone",
    r#"summon pig 7.5 -60 0.5 {NoAI:1b,Silent:1b,Health:100f,Tags:["target"],DeathLootTable:"minecraft:empty",attributes:[{id:"minecraft:max_health",base:100.0d},{id:"minecraft:knockback_resistance",base:1.0d}]}"#,
    r#"summon pig 7.5 -60 4.5 {NoAI:1b,Silent:1b,Health:100f,Tags:["side"],DeathLootTable:"minecraft:empty",attributes:[{id:"minecraft:max_health",base:100.0d},{id:"minecraft:knockback_resistance",base:1.0d}]}"#,
    "item replace entity @s weapon.mainhand with bow",
    "item replace entity @s hotbar.1 with arrow 4",
];
const HEALTH: &str = "data get entity @e[tag=target,limit=1] Health";
const SIDE_HEALTH: &str = "data get entity @e[tag=side,limit=1] Health";
const SHOTS: &[(&str, &str, &str)] = &[
    ("a critical arrow hits the pig", r#"summon arrow 3.5 -59.5 0.5 {Motion:[1.0d,0.0d,0.0d],crit:1b}"#, HEALTH),
    ("a fast critical arrow hits it", r#"summon arrow 3.5 -59.5 0.5 {Motion:[2.5d,0.0d,0.0d],crit:1b}"#, HEALTH),
    (
        "a critical arrow from a Power V bow hits it",
        r#"summon arrow 3.5 -59.5 0.5 {Motion:[1.5d,0.0d,0.0d],crit:1b,weapon:{id:"minecraft:bow",components:{"minecraft:enchantments":{"minecraft:power":5}}}}"#,
        HEALTH,
    ),
    ("a critical spectral arrow hits the other pig", r#"summon spectral_arrow 3.5 -59.5 4.5 {Motion:[1.5d,0.0d,0.0d],crit:1b}"#, SIDE_HEALTH),
    ("a critical arrow sticks in the wall", r#"summon arrow 9.5 -58.5 -3.5 {Motion:[1.5d,0.1d,0.0d],crit:1b}"#, "data get entity @e[type=arrow,limit=1] crit"),
];
const CLEANUP: &[&str] = &["kill @e[type=!player]", "clear @s"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, shoot)])
}

fn shoot(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SCENE {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
    }
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands still", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    for (label, command, look) in SHOTS {
        session.step(label, &[play::chat_command(command)], SETTLE);
        session.step(&format!("/{look}"), &[play::chat_command(look)], SETTLE);
    }
    let hand = Sequence::default();
    session.step("draws the bow fully at the pig", &[hand.use_item(MAIN_HAND, AT_PIG)], FULL_DRAW);
    session.step("looses a critical arrow", &[single(ItemAction::ReleaseUseItem)], SETTLE);
    session.step(&format!("/{HEALTH}"), &[play::chat_command(HEALTH)], SETTLE);
    for command in CLEANUP {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
    }
}
