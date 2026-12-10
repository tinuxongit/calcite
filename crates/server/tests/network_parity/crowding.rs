use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, MovePlayer};

use super::boats::run;
use super::commands::{step_ticks_on_sync, synced_command};
use super::waits::STEP;
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;

pub const GROUP: &str = "crowding";

const SETTLE: Duration = Duration::from_millis(1500);
const PUSH_TICKS: u64 = 3;
const CRAMMING_TICKS: u64 = 40;
const DEATH_TICKS: u64 = 25;
const PIG: &str = r#"NoAI:1b,Silent:1b,DeathLootTable:"minecraft:empty""#;

const SETUP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamemode survival",
    "tp @s 0.5 -60 0.5 0 0",
    "tick freeze",
    "setblock 30 -60 1 minecraft:stone",
    "setblock 30 -60 0 minecraft:ladder[facing=north]",
    "fill 70 -60 0 72 -59 2 minecraft:stone",
    "fill 71 -60 1 71 -59 1 minecraft:air",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, crowding)])
}

fn crowding(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    for command in SETUP {
        run(session, command);
    }
    pigs(session);
    teams(session);
    climbing(session);
    player_and_pig(session);
    player_and_boat(session);
    walking_into_boat(session);
    crammed(session);
    run(session, "kill @e[type=item]");
    run(session, "tick unfreeze");
}

fn pig(session: &mut Session, at: &str, tag: &str, uuid: i32) -> u64 {
    synced_command(session, &format!(r#"summon pig {at} {{{PIG},Tags:["{tag}"],UUID:[I;9,9,9,{uuid}]}}"#), STEP)
}

fn show(session: &mut Session, selector: &str) {
    for key in ["Pos", "Motion"] {
        run(session, &format!(r#"tellraw @s {{"nbt":"{key}","entity":"{selector}"}}"#));
    }
}

fn pigs(session: &mut Session) {
    pig(session, "20.5 -60 0.5", "left", 1);
    pig(session, "20.9 -60 0.7", "right", 2);
    let sync = pig(session, "20.6 -60 0.9", "third", 3);
    step_ticks_on_sync(session, sync + 1, PUSH_TICKS);
    for tag in ["left", "right", "third"] {
        show(session, &format!("@e[tag={tag},limit=1]"));
    }
    run(session, "kill @e[type=pig]");
}

fn teams(session: &mut Session) {
    run(session, "team add walls");
    for (rule, x) in [("never", 20), ("pushOwnTeam", 24), ("pushOtherTeams", 28)] {
        let uuid = x * 10;
        run(session, &format!("team modify walls collisionRule {rule}"));
        pig(session, &format!("{x}.5 -60 6.5"), "member", uuid + 1);
        pig(session, &format!("{x}.9 -60 6.5"), "member", uuid + 2);
        let sync = pig(session, &format!("{x}.5 -60 6.9"), "outsider", uuid + 3);
        run(session, "team join walls @e[tag=member]");
        step_ticks_on_sync(session, sync + 2, PUSH_TICKS);
        show(session, "@e[tag=member,limit=1,sort=furthest]");
        show(session, "@e[tag=member,limit=1,sort=nearest]");
        show(session, "@e[tag=outsider,limit=1]");
        run(session, "kill @e[type=pig]");
    }
    run(session, "team remove walls");
}

fn climbing(session: &mut Session) {
    pig(session, "30.5 -60 0.5", "climber", 7);
    let sync = pig(session, "30.9 -60 0.5", "beside", 8);
    step_ticks_on_sync(session, sync + 1, PUSH_TICKS);
    show(session, "@e[tag=climber,limit=1]");
    show(session, "@e[tag=beside,limit=1]");
    run(session, "kill @e[type=pig]");
}

fn player_and_pig(session: &mut Session) {
    run(session, "tp @s 40.5 -60 0.5 0 0");
    let sync = pig(session, "40.8 -60 0.6", "neighbour", 9);
    step_ticks_on_sync(session, sync + 1, PUSH_TICKS);
    show(session, "@s");
    show(session, "@e[tag=neighbour,limit=1]");
    run(session, "kill @e[type=pig]");
}

fn player_and_boat(session: &mut Session) {
    run(session, "tp @s 50.5 -60 0.5 0 0");
    let sync = synced_command(session, r#"summon oak_boat 50.9 -60 0.6 {Tags:["shover"]}"#, STEP);
    step_ticks_on_sync(session, sync + 1, PUSH_TICKS);
    show(session, "@s");
    show(session, "@e[tag=shover,limit=1]");
    run(session, "kill @e[tag=shover]");
}

fn walking_into_boat(session: &mut Session) {
    run(session, "tp @s 60.5 -60 0.5 270 0");
    run(session, r#"summon oak_boat 62.0 -60 0.5 {Tags:["wall"]}"#);
    for (label, x) in [("walks into the boat", 61.2), ("steps back from the boat", 60.9)] {
        let movement = MovePlayer { position: Some([x, -60.0, 0.5]), rotation: None, on_ground: true, horizontal_collision: false };
        session.step(label, &[play::move_player(&movement), play::client_tick_end()], SETTLE);
    }
    show(session, "@s");
    run(session, "kill @e[tag=wall]");
    run(session, "tp @s 0.5 -60 0.5 0 0");
}

fn crammed(session: &mut Session) {
    run(session, "gamerule max_entity_cramming 3");
    for uuid in 11..14 {
        pig(session, "71.5 -60 1.5", "crammed", uuid);
    }
    let sync = pig(session, "71.5 -60 1.5", "crammed", 14);
    step_ticks_on_sync(session, sync + 1, CRAMMING_TICKS);
    for uuid in 11..15 {
        run(session, &format!("data get entity 00000009-0000-0009-0000-0009{uuid:08x} Health"));
    }
    run(session, "execute if entity @e[tag=crammed]");
    run(session, "gamerule max_entity_cramming 24");
    let killed = synced_command(session, "kill @e[type=pig]", STEP);
    step_ticks_on_sync(session, killed + 1, DEATH_TICKS);
}
