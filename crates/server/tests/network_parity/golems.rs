use std::net::SocketAddr;
use std::time::Duration;

use super::commands::{self as console, command_in_phase, step_ticks_in_phase, synced_command};
use super::farm::{alone, commands, freeze};
use super::interaction::select;
use super::join::Session;
use super::mobs::use_on;
use super::party::{Party, compare_parties};
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;
use super::spawned::type_id;

const SETTLE: Duration = Duration::from_millis(1500);
const IRON_GOLEM: &str = "minecraft:iron_golem";
const SNOW_GOLEM: &str = "minecraft:snow_golem";
const INGOT: i16 = 0;
const SHEARS: i16 = 1;
const STOCK: &[&str] = &["fill ~1 ~-1 ~-5 ~6 ~-1 ~5 minecraft:stone", "give @s minecraft:iron_ingot 2", "give @s minecraft:shears"];
const GOLEMS: &[&str] = &[
    "summon iron_golem ~3 ~ ~-2 {NoAI:1b,Health:60f,UUID:[I;7,7,2,1],Rotation:[0f,0f],Tags:[\"cracked\"]}",
    "summon iron_golem ~3 ~ ~2 {NoAI:1b,UUID:[I;7,7,2,2],Rotation:[0f,0f],Tags:[\"whole\"]}",
    "summon snow_golem ~2 ~ ~4 {NoAI:1b,UUID:[I;7,7,2,3],Rotation:[0f,0f],Tags:[\"snowy\"]}",
    "summon snow_golem ~2 ~ ~-4 {NoAI:1b,Pumpkin:0b,UUID:[I;7,7,2,4],Rotation:[0f,0f],Tags:[\"bare\"]}",
    "summon iron_golem ~5 ~ ~ {NoAI:1b,UUID:[I;7,7,2,5],PlayerCreated:1b,anger_end_time:5000L,angry_at:[I;1,2,3,4],Rotation:[0f,0f],Tags:[\"built\"]}",
];
const CRACK: &[&str] = &["damage @e[tag=cracked,limit=1] 30 minecraft:generic by @s", "damage @e[tag=whole,limit=1] 10 minecraft:generic by @s"];
const LOOKS: &[&str] = &[
    "data get entity @e[tag=cracked,limit=1] Health",
    "data get entity @e[tag=whole,limit=1] Health",
    "data get entity @e[tag=cracked,limit=1] PlayerCreated",
    "data get entity @e[tag=cracked,limit=1] anger_end_time",
    "data get entity @e[tag=built,limit=1] PlayerCreated",
    "data get entity @e[tag=built,limit=1] anger_end_time",
    "data get entity @e[tag=built,limit=1] angry_at",
    "data get entity @e[tag=snowy,limit=1] Pumpkin",
    "data get entity @e[tag=bare,limit=1] Pumpkin",
    "clear @s",
];
const ARENA: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamemode creative",
    "time set 18000",
    "tp @s 20.5 -60 0.5 -90 0",
    "tick freeze",
    "fill 22 -60 -3 31 -56 3 minecraft:glass hollow",
];
const PREY: &str = r#"summon zombie 29.5 -59 0.5 {NoAI:1b,Silent:1b,Health:1f,PersistenceRequired:1b,Rotation:[0f,0f],attributes:[{id:"minecraft:knockback_resistance",base:1.0d}]}"#;
const GUARD: &str = "summon iron_golem 24.5 -59 0.5 {Silent:1b,Rotation:[-90f,0f]}";
const SETTLE_TICKS: u64 = 1;
const FIGHT_TICKS: u64 = 300;
const FIGHT_CHECKS: &[&str] = &["execute if entity @e[type=zombie]", "execute if entity @e[type=iron_golem,nbt={Health:100.0f}]"];
const TARGET: &str = r#"summon zombie 29.5 -59 0.5 {NoAI:1b,Silent:1b,PersistenceRequired:1b,Rotation:[90f,0f],attributes:[{id:"minecraft:knockback_resistance",base:1.0d}]}"#;
const THROWER: &str = "summon snow_golem 24.5 -59 0.5 {Silent:1b,Rotation:[-90f,0f]}";
const THROW_TICKS: u64 = 200;
const THROW_CHECKS: &[&str] = &["execute if entity @e[type=zombie,nbt={HurtTime:0s}]", "execute if entity @e[type=snowball]"];
const CELL: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamemode creative",
    "tp @s 20.5 -60 0.5 -90 0",
    "tick freeze",
    "fill 25 -60 -1 27 -56 1 minecraft:glass hollow",
];
const TRAILER: &str = "summon snow_golem 26.5 -59 0.5 {Rotation:[0f,0f]}";
const TRAIL_TICKS: u64 = 40;
const TRAIL_CHECKS: &[&str] = &["execute if block 26 -59 0 minecraft:snow[layers=1]", "execute if block 25 -59 0 minecraft:glass"];
const POOL: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamemode creative",
    "tp @s 20.5 -60 0.5 -90 0",
    "tick freeze",
    "fill 22 -60 -2 30 -56 2 minecraft:glass hollow",
    "fill 23 -59 -1 29 -59 1 minecraft:water",
];
const SOAKED: &str = "summon snow_golem 26.5 -59 0.5 {NoAI:1b,Rotation:[0f,0f]}";
const DROWN_TICKS: u64 = 70;
const DROWN_CHECKS: &[&str] = &["execute if entity @e[type=snow_golem]"];
const WORKSHOP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamemode survival",
    "tp @s 26.5 -60 3.5 -90 0",
    "tick freeze",
    "setblock 24 -60 0 minecraft:snow_block",
    "setblock 24 -59 0 minecraft:snow_block",
    "setblock 24 -58 0 minecraft:carved_pumpkin",
    "setblock 28 -60 0 minecraft:iron_block",
    "fill 27 -59 0 29 -59 0 minecraft:iron_block",
    "setblock 28 -58 0 minecraft:jack_o_lantern[facing=west]",
    "setblock 32 -60 0 minecraft:iron_block",
    "fill 32 -59 -1 32 -59 1 minecraft:iron_block",
    "setblock 32 -58 0 minecraft:carved_pumpkin",
    "setblock 36 -60 0 minecraft:iron_block",
    "fill 35 -59 0 37 -59 0 minecraft:iron_block",
    "setblock 35 -60 0 minecraft:stone",
    "setblock 36 -58 0 minecraft:carved_pumpkin",
    "setblock 40 -60 0 minecraft:snow_block",
    "setblock 40 -59 0 minecraft:carved_pumpkin",
    "setblock 40 -58 0 minecraft:snow_block",
];
const BUILT: &str = "setblock 40 -61 0 minecraft:snow_block";
const BUILT_CHECKS: &[&str] = &[
    "execute positioned 24.5 -59.95 0.5 if entity @e[type=snow_golem,distance=..0.001]",
    "execute positioned 28.5 -59.95 0.5 if entity @e[type=iron_golem,distance=..0.001]",
    "execute positioned 32.5 -59.95 0.5 if entity @e[type=iron_golem,distance=..0.001]",
    "execute if block 36 -58 0 minecraft:carved_pumpkin",
    "execute if block 28 -58 0 minecraft:air",
    "execute if entity @e[type=iron_golem,nbt={PlayerCreated:1b}]",
];
const DYING_TICKS: u64 = 25;
const CLEAR: &[&str] = &["kill @e[type=!player]"];
const RESAVE: &[&str] = &[
    "setblock 24 -64 -8 minecraft:obsidian",
    "setblock 24 -64 -8 minecraft:bedrock",
    "setblock 24 -64 8 minecraft:obsidian",
    "setblock 24 -64 8 minecraft:bedrock",
    "setblock 40 -64 -8 minecraft:obsidian",
    "setblock 40 -64 -8 minecraft:bedrock",
    "setblock 40 -64 8 minecraft:obsidian",
    "setblock 40 -64 8 minecraft:bedrock",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), "golems", &[(OPERATOR, fight), (OPERATOR, throw), (OPERATOR, trail), (OPERATOR, drown), (OPERATOR, build)])
}

pub fn compare_care(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_parties((vanilla, None), (ours, None), "golem-care", care)
}

fn care(party: &mut Party<'_>) {
    alone(party);
    commands(party, STOCK, SETTLE);
    freeze(party);
    let golems = commands(party, GOLEMS, SETTLE);
    party.step_for(OPERATOR, "repairs the cracked golem", &[select(INGOT), use_on(golems[0])], SETTLE);
    party.step_for(OPERATOR, "offers iron to the whole golem", &[use_on(golems[1])], SETTLE);
    party.step_for(OPERATOR, "shears the snow golem", &[select(SHEARS), use_on(golems[2])], SETTLE);
    party.step_for(OPERATOR, "shears the bare snow golem", &[use_on(golems[3])], SETTLE);
    commands(party, CRACK, SETTLE);
    commands(party, LOOKS, SETTLE);
}

fn finish(session: &mut Session, summoned: u64) {
    console::run(session, CLEAR);
    step_ticks_in_phase(session, summoned, DYING_TICKS);
    console::run(session, RESAVE);
}

fn fight(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, ARENA);
    let summoned = synced_command(session, PREY, SETTLE);
    step_ticks_in_phase(session, summoned, SETTLE_TICKS);
    command_in_phase(session, summoned, GUARD, SETTLE);
    step_ticks_in_phase(session, summoned, FIGHT_TICKS);
    console::run(session, FIGHT_CHECKS);
    finish(session, summoned);
}

fn throw(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, ARENA);
    let summoned = synced_command(session, TARGET, SETTLE);
    step_ticks_in_phase(session, summoned, SETTLE_TICKS);
    command_in_phase(session, summoned, THROWER, SETTLE);
    step_ticks_in_phase(session, summoned, THROW_TICKS);
    console::run(session, THROW_CHECKS);
    finish(session, summoned);
}

fn trail(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, CELL);
    let summoned = synced_command(session, TRAILER, SETTLE);
    step_ticks_in_phase(session, summoned, TRAIL_TICKS);
    console::run(session, TRAIL_CHECKS);
    finish(session, summoned);
}

fn drown(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, POOL);
    let summoned = synced_command(session, SOAKED, SETTLE);
    step_ticks_in_phase(session, summoned, DROWN_TICKS);
    console::run(session, DROWN_CHECKS);
    finish(session, summoned);
}

fn build(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.hidden_mover_kinds.extend([type_id(IRON_GOLEM), type_id(SNOW_GOLEM)]);
    session.transcript.attributes_last = true;
    console::run(session, WORKSHOP);
    let summoned = synced_command(session, BUILT, SETTLE);
    console::run(session, BUILT_CHECKS);
    finish(session, summoned);
}
