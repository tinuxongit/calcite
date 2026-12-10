use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::Direction;

use super::commands;
use super::interaction::{MAIN_HAND, Sequence};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;
use super::spawned::type_id;
use super::waits::STEP;

const ROLL_TICKS: u64 = 20;
const SETTLE: Duration = Duration::from_millis(1500);
const TOP: [f32; 3] = [0.5, 1.0, 0.5];
const READ: &[&str] = &["Pos", "Motion", "Rotation", "FlippedRotation", "OnGround"];

const SETUP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule max_minecart_speed",
    "tp @s 0.5 -60 12.5 180 0",
    "tick freeze",
    "fill 0 -60 0 14 -60 0 minecraft:rail[shape=east_west]",
    "setblock -1 -60 -4 minecraft:stone",
    "setblock 0 -61 -4 minecraft:redstone_block",
    "fill 0 -60 -4 3 -60 -4 minecraft:powered_rail[shape=east_west]",
    "fill 4 -60 -4 14 -60 -4 minecraft:rail[shape=east_west]",
    "fill 0 -61 -8 3 -61 -8 minecraft:stone",
    "setblock 0 -61 -8 minecraft:rail[shape=east_west]",
    "setblock 1 -61 -8 minecraft:rail[shape=ascending_east]",
    "fill 2 -60 -8 6 -60 -8 minecraft:rail[shape=east_west]",
    "setblock 0 -60 4 minecraft:rail[shape=east_west]",
    "setblock 1 -60 4 minecraft:rail[shape=south_west]",
    "fill 1 -60 5 1 -60 9 minecraft:rail[shape=north_south]",
    "fill 0 -60 -12 14 -60 -12 minecraft:rail[shape=east_west]",
    "fill 0 -60 -16 14 -60 -16 minecraft:rail[shape=east_west]",
    "fill 0 -60 -20 11 -60 -20 minecraft:rail[shape=east_west]",
    "setblock 12 -60 -20 minecraft:stone",
    "fill 0 -60 -24 7 -60 -24 minecraft:rail[shape=east_west]",
    "setblock 8 -60 -24 minecraft:stone",
    "fill 0 -60 -28 6 -60 -28 minecraft:rail[shape=east_west]",
    "setblock 7 -60 -28 minecraft:stone",
    "setblock 0 -60 -32 minecraft:piston[facing=east]",
    "fill 2 -60 -32 7 -60 -32 minecraft:rail[shape=east_west]",
    "fill 3 -60 8 5 -60 8 minecraft:rail[shape=east_west]",
];

const CHEST_CART: &str = r#"summon minecraft:chest_minecart 0.5 -60 -11.5 {Motion:[0.3d,0d,0d],UUID:[I;6,6,6,9],Tags:["rolled"]}"#;

const CARTS: &[&str] = &[
    r#"summon minecraft:minecart 0.5 -60 0.5 {Motion:[0.6d,0d,0d],UUID:[I;6,6,6,1],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart 1.5 -60 -3.5 {UUID:[I;6,6,6,2],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart -0.5 -61 -7.5 {Motion:[0.5d,0d,0d],UUID:[I;6,6,6,3],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart 0.5 -60 4.5 {Motion:[0.4d,0d,0d],UUID:[I;6,6,6,4],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart 0.5 -60 -15.5 {Motion:[0.4d,0d,0d],UUID:[I;6,6,6,5],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart 0.5 -60 -19.5 {Motion:[0.6d,0d,0d],UUID:[I;6,6,6,6],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart 6.5 -60 -19.5 {UUID:[I;6,6,6,7],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart 5.5 -60 -23.5 {UUID:[I;6,6,6,8],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart 0.5 -60 -27.5 {Motion:[0.5d,0d,0d],UUID:[I;6,6,6,10],Tags:["rolled"],Passengers:[{id:"minecraft:pig",NoAI:1b,UUID:[I;6,6,7,1],Tags:["rolled"]}]}"#,
    r#"summon minecraft:minecart 1.5 -60 -31.5 {UUID:[I;6,6,6,12],Tags:["rolled"]}"#,
    r#"summon minecraft:minecart 3.5 -60 8.5 {UUID:[I;6,6,6,13],Tags:["rolled"]}"#,
];

const PISTON_POWER: &str = "setblock -1 -60 -32 minecraft:redstone_block";

const BYSTANDERS: &[&str] = &[
    r#"summon minecraft:pig 6.5 -60 -15.5 {NoAI:1b,UUID:[I;6,6,7,2],Tags:["rolled"]}"#,
    r#"summon minecraft:cow 6.5 -60 -27.5 {NoAI:1b,UUID:[I;6,6,7,3],Tags:["rolled"]}"#,
];

const SHOVING_CART: &str = r#"summon minecraft:chest_minecart 0.5 -60 -23.5 {Motion:[0.6d,0d,0d],UUID:[I;6,6,6,11],Tags:["rolled"]}"#;

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), "new_minecarts", &[(OPERATOR, carts)])
}

fn run(session: &mut Session, command: &str) {
    commands::run(session, &[command]);
}

fn carts(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.hidden_mover_kinds.push(type_id("minecraft:minecart"));
    for command in SETUP {
        run(session, command);
    }
    session.transcript.hidden_mover_kinds.extend(["minecraft:pig", "minecraft:cow"].map(type_id));
    for mob in BYSTANDERS {
        commands::synced_command(session, mob, STEP);
    }
    for cart in CARTS {
        commands::synced_command(session, cart, STEP);
    }
    commands::step_ticks_on_sync(session, session.transcript.time_syncs + 1, ROLL_TICKS);
    session.transcript.hidden_mover_kinds.push(type_id("minecraft:chest_minecart"));
    commands::synced_command(session, CHEST_CART, STEP);
    commands::synced_command(session, SHOVING_CART, STEP);
    commands::step_ticks_on_sync(session, session.transcript.time_syncs + 1, ROLL_TICKS);
    run(session, PISTON_POWER);
    commands::step_ticks_on_sync(session, session.transcript.time_syncs + 1, ROLL_TICKS);
    for uuid in (1..=13).map(|index| [6, index]).chain((1..=3).map(|index| [7, index])) {
        for key in READ.iter().chain(&["Passengers"]) {
            run(session, &format!(r#"tellraw @s {{"nbt":"{key}","entity":"@e[nbt={{UUID:[I;6,6,{},{}]}},limit=1]"}}"#, uuid[0], uuid[1]));
        }
    }
    placing(session);
    run(session, "kill @e[tag=rolled]");
    run(session, "tick unfreeze");
}

fn placing(session: &mut Session) {
    let clicks = Sequence::default();
    run(session, "item replace entity @s weapon.mainhand with minecraft:minecart");
    run(session, "tp @s 4.5 -60 10.5 180 45");
    session.step("can't place a minecart onto another", &[clicks.click(MAIN_HAND, [3, -60, 8], Direction::Up, TOP)], SETTLE);
    session.step("places a minecart on a free rail", &[clicks.click(MAIN_HAND, [5, -60, 8], Direction::Up, TOP)], SETTLE);
    run(session, "kill @e[type=minecart,tag=!rolled]");
    run(session, "clear @s");
}
