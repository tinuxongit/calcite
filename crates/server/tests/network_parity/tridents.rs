use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, ItemAction, MovePlayer};

use super::commands::{run, step_ticks_in_phase};
use super::interaction::{MAIN_HAND, Sequence, single};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::stepping::synced_step;

const STAND: [f64; 3] = [0.5625, -60.0, 0.5625];
const SETTLE: Duration = Duration::from_millis(1500);
const RETURN_TICKS: u64 = 60;
const DOWN: [f32; 2] = [-90.0, 90.0];
const SCENE: &[&str] = &[
    "gamerule natural_health_regeneration false",
    "gamemode creative",
    "tp @s 0.5625 -60 0.5625 -90 0",
    "fill -6 -61 -6 14 -61 6 stone",
    "fill 12 -60 -6 12 -56 6 stone",
    r#"summon pig 6.5 -60 2.5 {NoAI:1b,Silent:1b,UUID:[I;1,2,3,4]}"#,
    "item replace entity @s weapon.mainhand with trident",
    r#"item replace entity @s hotbar.1 with trident[enchantments={"minecraft:loyalty":2}]"#,
    r#"setblock -3 -60 -3 dispenser[facing=down]{Items:[{Slot:0b,id:"minecraft:trident",count:1}]}"#,
];
const SHOTS: &[(&str, &str)] = &[
    ("a trident hits the pig and bounces off", r#"summon trident 3.5 -59.5 2.5 {Motion:[1.0d,0.0d,0.0d]}"#),
    ("a trident sticks in the wall", r#"summon trident 9.5 -58.5 -3.5 {Motion:[1.0d,0.1d,0.0d]}"#),
    ("a dispenser shoots a trident into the floor", "setblock -4 -60 -3 redstone_block"),
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), "tridents", &[(OPERATOR, throw)])
}

fn throw(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SCENE {
        session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
    }
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands still", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    let hand = Sequence::default();
    session.step("raises the trident at its feet", &[hand.use_item(MAIN_HAND, DOWN)], SETTLE);
    session.step("throws it and picks it up", &[single(ItemAction::ReleaseUseItem)], SETTLE);
    session.step("raises it again and lets go at once", &[hand.use_item(MAIN_HAND, DOWN), single(ItemAction::ReleaseUseItem)], SETTLE);
    session.step("takes the loyal trident", &[play::set_carried_item(1)], SETTLE);
    run(session, &["tick freeze"]);
    session.step("raises the loyal trident", &[hand.use_item(MAIN_HAND, DOWN)], SETTLE);
    let thrown = synced_step(session, "throws it", &[single(ItemAction::ReleaseUseItem)], SETTLE);
    step_ticks_in_phase(session, thrown, RETURN_TICKS);
    run(session, &["tick unfreeze"]);
    for (label, command) in SHOTS {
        session.step(label, &[play::chat_command(command)], SETTLE);
    }
    session.step("kills the pig and the tridents", &[play::chat_command("kill @e[type=!player]")], SETTLE);
}
