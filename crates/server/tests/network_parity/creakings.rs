use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::registry;
use calcite_protocol::Reader;

use super::commands::{self as console, step_ticks_in_phase, synced_command};
use super::interaction::Sequence;
use super::join::Session;
use super::normalize::hex;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;
use super::spawned::type_id;

pub const GROUP: &str = "creakings";

const SETTLE: Duration = Duration::from_millis(1500);
const CREAKING: &str = "minecraft:creaking";
const PARTICLE_TYPES: &str = "minecraft:particle_type";
const TRAIL: &str = "minecraft:trail";
const POSITION_BYTES: usize = 24;
const FLAG_BYTES: usize = 2;
const DYING_TICKS: u64 = 25;
const SENSING_TICKS: u64 = 40;
const GLANCE_TICKS: u64 = 2;
const SPAWN_TICKS: u64 = 2;
const SIGNAL_TICKS: u64 = 4;
const EMITTER_TICKS: u64 = 100;
const DAWN_TICKS: u64 = 40;
const BOUND_TICKS: u64 = 2;
const TEARING_TICKS: u64 = 50;
const FAR_TICKS: u64 = 3;
const HEART: [i32; 3] = [60, -59, 20];

const SHAFT: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "difficulty normal",
    "gamemode creative @s",
    "clear @s",
    "tp @s 44.5 -60 0.5 90 0",
    "tick freeze",
    "fill 49 -60 -1 51 -58 1 minecraft:stone",
    "fill 50 -60 0 50 -58 0 minecraft:air",
    "setblock 49 -58 0 minecraft:air",
];
const STARER: &str = "summon creaking 50.5 -60 0.5 {UUID:[I;7,40,1,1],Rotation:[90f,0f]}";
const STARER_LOOKS: &[&str] = &[
    "attribute 00000007-0000-0028-0000-000100000001 minecraft:max_health get",
    "attribute 00000007-0000-0028-0000-000100000001 minecraft:movement_speed get",
    "attribute 00000007-0000-0028-0000-000100000001 minecraft:attack_damage get",
    "attribute 00000007-0000-0028-0000-000100000001 minecraft:follow_range get",
    "attribute 00000007-0000-0028-0000-000100000001 minecraft:step_height get",
    "data get entity 00000007-0000-0028-0000-000100000001 home_pos",
    "gamemode survival @s",
];
const FACE: &[&str] = &["tp @s 44.5 -60 0.5 -90 0"];
const TURN: &[&str] = &["tp @s 44.5 -60 0.5 90 0"];
const DISGUISE: &[&str] = &["item replace entity @s armor.head with minecraft:carved_pumpkin", "tp @s 44.5 -60 0.5 -90 0"];
const UNMASK: &[&str] = &["item replace entity @s armor.head with minecraft:air"];
const CREATIVE: &[&str] = &["gamemode creative @s"];
const STARER_HURT: &[&str] = &[
    "damage 00000007-0000-0028-0000-000100000001 0.5 minecraft:generic",
    "data get entity 00000007-0000-0028-0000-000100000001 Health",
    "kill 00000007-0000-0028-0000-000100000001",
];
const SHAFT_CLEAR: &[&str] = &["fill 49 -60 -1 51 -58 1 minecraft:air", "tick unfreeze"];

const GROVE: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "difficulty normal",
    "gamemode creative @s",
    "clear @s",
    "tp @s 60.5 -60 45.5 180 0",
    "tick freeze",
    "fill 59 -61 19 61 -57 21 minecraft:stone",
    "setblock 60 -60 20 minecraft:pale_oak_log[axis=y]",
    "setblock 60 -58 20 minecraft:pale_oak_log[axis=y]",
    "setblock 60 -59 20 minecraft:creaking_heart[axis=y,creaking_heart_state=awake,natural=true]",
    "setblock 61 -59 20 minecraft:comparator[facing=west]",
    "setblock 61 -58 20 minecraft:air",
    "tp @s 60.5 -30 20.5 180 0",
    "gamerule spawn_mobs true",
];
const DUSK: &str = "time set 13100";
const SPAWNED: &[&str] = &[
    "gamerule spawn_mobs false",
    "data merge entity @e[type=creaking,limit=1] {NoAI:1b}",
    "tp @e[type=creaking,limit=1] 60.5 -60 30.5 0 0",
    "tp @s 60.5 -60 45.5 180 0",
    "data get entity @e[type=creaking,limit=1] home_pos",
    "data get entity @e[type=creaking,limit=1] PersistenceRequired",
];
const GUARDED: &[&str] = &[
    "data get block 61 -59 20 OutputSignal",
    "execute if block 60 -59 20 minecraft:creaking_heart[creaking_heart_state=awake]",
    "damage @e[type=creaking,limit=1] 1 minecraft:player_attack by @s",
    "execute if block 61 -58 20 minecraft:resin_clump[west=true]",
    "data get entity @e[type=creaking,limit=1] Health",
];
const SHRUGGED: &[&str] = &[
    "damage @e[type=creaking,limit=1] 1 minecraft:generic",
    "damage @e[type=creaking,limit=1] 1 minecraft:player_attack by @s",
    "data get entity @e[type=creaking,limit=1] Health",
];
const DAWN: &[&str] = &["time set day"];
const DAWNED: &[&str] = &[
    "execute if entity @e[type=creaking]",
    "data get block 61 -59 20 OutputSignal",
    "execute if block 60 -59 20 minecraft:creaking_heart[creaking_heart_state=dormant]",
];
const GROVE_CLEAR: &[&str] = &[
    "kill @e[type=creaking]",
    "fill 59 -61 19 61 -57 21 minecraft:air",
    "fill 59 -61 19 61 -61 21 minecraft:grass_block",
    "kill @e[type=item]",
    "tick unfreeze",
];

const PILLAR: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "difficulty normal",
    "gamemode creative @s",
    "clear @s",
    "tp @s 60.5 -60 23.5 180 0",
    "tick freeze",
    "setblock 60 -60 20 minecraft:pale_oak_log[axis=y]",
    "setblock 60 -58 20 minecraft:pale_oak_log[axis=y]",
];
const BOUND: &str = "summon creaking 64.5 -60 20.5 {NoAI:1b,PersistenceRequired:1b,UUID:[I;7,40,2,1],Rotation:[90f,0f],home_pos:[I;60,-59,20]}";
const BOUND_HEART: &[&str] = &["setblock 60 -59 20 minecraft:creaking_heart[axis=y,creaking_heart_state=dormant,natural=true]{creaking:[I;7,40,2,1]}"];
const BOUND_LOOKS: &[&str] = &[
    "data get block 60 -59 20 creaking",
    "damage 00000007-0000-0028-0000-000200000001 1 minecraft:generic",
    "damage 00000007-0000-0028-0000-000200000001 1 minecraft:player_attack by @s",
    "data get entity 00000007-0000-0028-0000-000200000001 Health",
];
const TEARING: &[&str] = &["data get entity 00000007-0000-0028-0000-000200000001 Health", "execute if block 60 -59 20 minecraft:air"];
const TORN: &[&str] = &["execute if entity 00000007-0000-0028-0000-000200000001"];
const PILLAR_CLEAR: &[&str] = &["fill 60 -60 20 60 -58 20 minecraft:air", "tick unfreeze"];

const DISTANT: &str = "summon creaking 60.5 -60 60.5 {NoAI:1b,PersistenceRequired:1b,UUID:[I;7,40,3,1],Rotation:[0f,0f],home_pos:[I;60,-59,20]}";
const DISTANT_HEART: &[&str] = &["setblock 60 -59 20 minecraft:creaking_heart[axis=y,creaking_heart_state=dormant,natural=true]{creaking:[I;7,40,3,1]}"];
const STRAY_WATCH: &[&str] = &["tp @s 60.5 -60 40.5 180 0"];
const STRAYED: &[&str] = &["execute if entity 00000007-0000-0028-0000-000300000001", "data get block 60 -59 20"];

const BLASTED: &str = "summon creaking 64.5 -60 20.5 {NoAI:1b,PersistenceRequired:1b,UUID:[I;7,40,4,1],Rotation:[90f,0f],home_pos:[I;60,-59,20]}";
const BLASTED_HEART: &[&str] = &[
    "gamerule block_drops false",
    "setblock 60 -59 20 minecraft:creaking_heart[axis=y,creaking_heart_state=dormant,natural=true]{creaking:[I;7,40,4,1]}",
    "summon tnt 60.5 -59 20.5 {fuse:1s}",
];
const BLASTED_LOOKS: &[&str] = &[
    "data get entity 00000007-0000-0028-0000-000400000001 Health",
    "data get entity 00000007-0000-0028-0000-000400000001 Pos",
    "execute if block 60 -59 20 minecraft:air",
];
const BLASTED_TORN: &[&str] = &["execute if entity 00000007-0000-0028-0000-000400000001", "gamerule block_drops true"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios(
        (vanilla, None),
        (ours, None),
        GROUP,
        &[(OPERATOR, stares), (OPERATOR, protects), (OPERATOR, broken), (OPERATOR, strays), (OPERATOR, blasted)],
    )
}

pub fn masked_trail(packet: &[u8]) -> Option<String> {
    let mut reader = Reader::new(packet);
    reader.varint().ok()?;
    let particle = reader.varint().ok()?;
    if registry(PARTICLE_TYPES)?.name_of(usize::try_from(particle).ok()?)? != TRAIL {
        return None;
    }
    reader.bytes(POSITION_BYTES).ok()?;
    let color = reader.i32().ok()?;
    reader.varint().ok()?;
    let flags = hex(reader.bytes(FLAG_BYTES).ok()?);
    reader.bytes(POSITION_BYTES).ok()?;
    Some(format!("level_particles trail color {color:x} flags {flags} then {}, target duration position masked", hex(reader.rest())))
}

fn glance(session: &mut Session, summoned: u64, commands: &[&str]) {
    console::run(session, commands);
    step_ticks_in_phase(session, summoned, GLANCE_TICKS);
}

fn stares(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, SHAFT);
    let summoned = synced_command(session, STARER, SETTLE);
    console::run(session, STARER_LOOKS);
    step_ticks_in_phase(session, summoned, SENSING_TICKS);
    glance(session, summoned, FACE);
    glance(session, summoned, TURN);
    glance(session, summoned, DISGUISE);
    glance(session, summoned, UNMASK);
    glance(session, summoned, CREATIVE);
    console::run(session, STARER_HURT);
    step_ticks_in_phase(session, summoned, DYING_TICKS);
    console::run(session, SHAFT_CLEAR);
}

fn protects(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.scattered_kinds.push(type_id(CREAKING));
    console::run(session, GROVE);
    let dusk = synced_command(session, DUSK, SETTLE);
    step_ticks_in_phase(session, dusk, SPAWN_TICKS);
    console::run(session, SPAWNED);
    step_ticks_in_phase(session, dusk, SIGNAL_TICKS);
    console::run(session, GUARDED);
    step_ticks_in_phase(session, dusk, EMITTER_TICKS);
    console::run(session, SHRUGGED);
    step_ticks_in_phase(session, dusk, EMITTER_TICKS);
    console::run(session, DAWN);
    step_ticks_in_phase(session, dusk, DAWN_TICKS);
    console::run(session, DAWNED);
    console::run(session, GROVE_CLEAR);
}

fn broken(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, PILLAR);
    let summoned = synced_command(session, BOUND, SETTLE);
    console::run(session, BOUND_HEART);
    step_ticks_in_phase(session, summoned, BOUND_TICKS);
    console::run(session, BOUND_LOOKS);
    step_ticks_in_phase(session, summoned, BOUND_TICKS);
    let hand = Sequence::default();
    session.step("breaks the heart", &[hand.start(HEART)], SETTLE);
    console::run(session, TEARING);
    step_ticks_in_phase(session, summoned, TEARING_TICKS);
    console::run(session, TORN);
    console::run(session, PILLAR_CLEAR);
}

fn strays(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, PILLAR);
    console::run(session, STRAY_WATCH);
    let summoned = synced_command(session, DISTANT, SETTLE);
    console::run(session, DISTANT_HEART);
    step_ticks_in_phase(session, summoned, FAR_TICKS);
    console::run(session, STRAYED);
    console::run(session, PILLAR_CLEAR);
}

fn blasted(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, PILLAR);
    let summoned = synced_command(session, BLASTED, SETTLE);
    console::run(session, BLASTED_HEART);
    step_ticks_in_phase(session, summoned, BOUND_TICKS);
    console::run(session, BLASTED_LOOKS);
    step_ticks_in_phase(session, summoned, TEARING_TICKS);
    console::run(session, BLASTED_TORN);
    console::run(session, PILLAR_CLEAR);
}
