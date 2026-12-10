use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, MovePlayer};

use super::interaction::{MAIN_HAND, Sequence};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

const STAND: [f64; 3] = [2.5, -60.0, 8.5];
const LANDED: [f64; 3] = [5.5, -60.0, 8.5];
const SETTLE: Duration = Duration::from_millis(1500);
const FLIGHT: Duration = Duration::from_millis(2500);
const QUICK: Duration = Duration::from_millis(300);
const UP: [f32; 2] = [-90.0, -90.0];
const SCENE: &[&str] = &[
    "tp @s 2.5 -60 8.5 -90 0",
    "gamerule natural_health_regeneration false",
    "summon pig 9.5 -60 10.5 {NoAI:1b,Silent:1b,attributes:[{id:\"minecraft:knockback_resistance\",base:1.0d}]}",
    "item replace entity @s weapon.mainhand with ender_pearl 4",
];
const PEARL: &str = "@e[type=ender_pearl,limit=1]";
const CHORUS_SHELL: &[&str] = &["fill 32 -61 32 48 -50 48 stone", "fill 32 -60 32 47 -57 47 air"];
const CHORUS_ROOM: std::ops::Range<i32> = 32..48;
const CHORUS_STAND: [f64; 3] = [40.5, -59.0, 40.5];
const CHORUS_FLOOR: &str = r#"execute at @e[type=marker,tag=chorus] run summon shulker ~ ~ ~ {NoAI:1b,Silent:1b,Rotation:[0f,0f],AttachFace:0b,Peek:0b,DeathLootTable:"minecraft:empty"}"#;
const CHORUS_MEAL: Duration = Duration::from_millis(2500);
const CHORUS_GONE: &[&str] = &["tp @s 2.5 -60 8.5", "kill @e[type=shulker]", "fill 32 -60 32 48 -50 48 air", "fill 32 -61 32 48 -61 48 grass_block"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), "pearls", &[(OPERATOR, throw_pearls), (OPERATOR, leave_a_pearl), (OPERATOR, find_the_pearl)])
}

fn command(session: &mut Session, command: &str, quiet: Duration) {
    session.step(&format!("/{command}"), &[play::chat_command(command)], quiet);
}

fn hover(session: &mut Session, at: &str, uuid: i32, owner: &str) {
    command(session, &format!("summon ender_pearl {at} {{NoGravity:1b,UUID:[I;{uuid},{uuid},{uuid},{uuid}]}}"), SETTLE);
    command(session, &format!("data modify entity {PEARL} Owner set from entity {owner} UUID"), SETTLE);
}

fn drop_pearl(session: &mut Session) {
    command(session, &format!("data merge entity {PEARL} {{Motion:[0.0d,-1.0d,0.0d]}}"), FLIGHT);
}

fn throw_pearls(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for line in SCENE {
        command(session, line, SETTLE);
    }
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands still", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    let hand = Sequence::default();
    session.step("throws a pearl straight up", &[hand.use_item(MAIN_HAND, UP)], QUICK);
    session.step("throws again during the cooldown", &[hand.use_item(MAIN_HAND, UP)], SETTLE);
    command(session, "kill @e[type=ender_pearl]", SETTLE);
    hover(session, "5.5 -56 8.5", 1, "@s");
    drop_pearl(session);
    let landed = MovePlayer { position: Some(LANDED), ..stand };
    session.step("lands", &[play::move_player(&landed), play::client_tick_end()], SETTLE);
    hover(session, "9.5 -55 5.5", 2, "@e[type=pig,limit=1]");
    drop_pearl(session);
    command(session, "kill @e[type=pig]", FLIGHT);
    command(session, "kill @e[type=item]", SETTLE);
    eat_chorus_among_shulkers(session);
    lose_a_pearl_to_death(session);
}

fn lose_a_pearl_to_death(session: &mut Session) {
    command(session, "clear @s", SETTLE);
    hover(session, "6.5 -55 8.5", 4, "@s");
    command(session, "kill @s", SETTLE);
    command(session, "execute if entity @e[type=ender_pearl]", SETTLE);
    session.defer_teleports();
    session.step("respawns", &[play::client_command(play::PERFORM_RESPAWN)], SETTLE);
    session.confirm_teleport();
    session.step("has arrived", &[], SETTLE);
    session.transcript.confirm_teleports = true;
    command(session, "tp @s 2.5 -60 8.5", SETTLE);
    let stand = MovePlayer { position: Some(STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands still again", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
}

fn eat_chorus_among_shulkers(session: &mut Session) {
    for line in CHORUS_SHELL {
        command(session, line, SETTLE);
    }
    let markers: Vec<Vec<u8>> = CHORUS_ROOM
        .flat_map(|x| CHORUS_ROOM.map(move |z| (x, z)))
        .map(|(x, z)| play::chat_command(&format!("summon marker {x}.5 -60 {z}.5 {{Tags:[\"chorus\"]}}")))
        .collect();
    session.step("marks a floor", &markers, SETTLE);
    command(session, CHORUS_FLOOR, SETTLE);
    command(session, "kill @e[type=marker,tag=chorus]", SETTLE);
    command(session, &format!("tp @s {} {} {}", CHORUS_STAND[0], CHORUS_STAND[1], CHORUS_STAND[2]), SETTLE);
    let stand = MovePlayer { position: Some(CHORUS_STAND), rotation: None, on_ground: true, horizontal_collision: false };
    session.step("stands on a shulker", &[play::move_player(&stand), play::client_tick_end()], SETTLE);
    command(session, "item replace entity @s weapon.mainhand with chorus_fruit", SETTLE);
    let hand = Sequence::default();
    session.step("eats a chorus fruit with a shulker under every landing", &[hand.use_item(MAIN_HAND, UP)], CHORUS_MEAL);
    for line in CHORUS_GONE {
        command(session, line, SETTLE);
    }
}

const KEPT_PEARL: &str = r#"tellraw @s [{"nbt":"Pos","entity":"@e[type=ender_pearl]"},{"nbt":"NoGravity","entity":"@e[type=ender_pearl]"}]"#;

fn leave_a_pearl(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    hover(session, "4.5 -55 6.5", 3, "@s");
}

fn find_the_pearl(session: &mut Session) {
    command(session, KEPT_PEARL, SETTLE);
    command(session, "kill @e[type=ender_pearl]", SETTLE);
}
