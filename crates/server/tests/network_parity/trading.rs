use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::registry;
use calcite_protocol::play::{self, ClickInput, InteractRequest};

use super::clicks::{click, container_clicks};
use super::commands::run;
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;
use super::waits::STEP;
use ClickInput::{Pickup, QuickMove};

const SETTLE: Duration = Duration::from_millis(1500);
const ENTITY_TYPES: &str = "minecraft:entity_type";
const VILLAGER: &str = "minecraft:villager";

const SETUP: &[&str] = &[
    "tp @s 0.5 -60 0.5 -90 0",
    "clear",
    "item replace entity @s inventory.0 with emerald 64",
    "item replace entity @s inventory.1 with coal 30",
    "item replace entity @s inventory.2 with iron_ingot 20",
    "item replace entity @s hotbar.0 with emerald 5",
];
const CALM: &[&str] = &["effect clear @e[type=villager] minecraft:regeneration"];
const ARMORER: &str = r#"summon villager 2.5 -60 0.5 {NoAI:1b,Silent:1b,Rotation:[90f,0f],VillagerData:{type:"minecraft:plains",profession:"minecraft:armorer",level:1}}"#;
const FARMER: &str = r#"summon villager 1.5 -60 -1.5 {NoAI:1b,Silent:1b,Rotation:[90f,0f],VillagerData:{type:"minecraft:plains",profession:"minecraft:farmer",level:1},Offers:{Recipes:[{buy:{id:"minecraft:emerald",count:3},sell:{id:"minecraft:bread",count:6},maxUses:2,xp:12,rewardExp:0b,priceMultiplier:0.05f},{buy:{id:"minecraft:coal",count:15},buyB:{id:"minecraft:emerald",count:1},sell:{id:"minecraft:emerald",count:2},maxUses:4,rewardExp:0b,priceMultiplier:0.05f}]}}"#;
const LIBRARIAN: &str = r#"summon villager 2.5 -60 2.5 {NoAI:1b,Silent:1b,Rotation:[90f,0f],VillagerData:{type:"minecraft:desert",profession:"minecraft:librarian",level:1}}"#;
const STRIKES: &[&str] = &[
    r#"damage @e[type=villager,limit=1,nbt={VillagerData:{profession:"minecraft:farmer"}}] 1 minecraft:player_attack by @s"#,
    r#"damage @e[type=villager,limit=1,nbt={VillagerData:{profession:"minecraft:farmer"}}] 100 minecraft:player_attack by @s"#,
];
const BABY: &str = "summon villager 2.5 -60 -1.5 {NoAI:1b,Age:-24000,Rotation:[90f,0f]}";
const JOBLESS: &str = "summon villager 0.5 -60 2.5 {NoAI:1b,Rotation:[180f,0f]}";

fn villager_type() -> i32 {
    registry(ENTITY_TYPES).and_then(|types| types.id_of(VILLAGER)).expect("vanilla has villagers") as i32
}

fn summon(session: &mut Session, command: &str) -> i32 {
    session.step(&format!("/{command}"), &[play::chat_command(command)], SETTLE);
    let kind = villager_type();
    session.transcript.spawned.iter().rev().find(|(_, spawned)| *spawned == kind).map(|(id, _)| *id).expect("a villager was summoned")
}

fn talk(session: &mut Session, label: &str, villager: i32) {
    let request = InteractRequest { entity: villager, hand: 0, location: [0.0, 1.0, 0.0], secondary: false };
    session.step(label, &[play::interact(&request)], STEP);
}

fn select(session: &mut Session, label: &str, index: i32) {
    session.step(label, &[play::select_trade(index)], STEP);
}

fn close(session: &mut Session, label: &str) {
    let container = session.transcript.container;
    session.step(label, &[play::container_close(container)], STEP);
}

fn market(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.scattered_drops = true;
    run(session, SETUP);
    let baby = summon(session, BABY);
    talk(session, "talks to a baby villager", baby);
    let jobless = summon(session, JOBLESS);
    talk(session, "talks to an unemployed villager", jobless);
    let armorer = summon(session, ARMORER);
    talk(session, "opens the armorer's trades", armorer);
    select(session, "picks the first trade", 0);
    select(session, "picks a trade out of range", 40);
    container_clicks(session, &[click("shifts the payment out", 0, 0, QuickMove, &[], "")]);
    close(session, "closes the armorer's trades");
    let farmer = summon(session, FARMER);
    talk(session, "opens the farmer's trades", farmer);
    select(session, "picks the bread", 0);
    container_clicks(session, &[click("takes the bread", 2, 0, Pickup, &[], ""), click("puts it away", 20, 0, Pickup, &[], "")]);
    run(session, CALM);
    select(session, "picks the coal trade", 1);
    container_clicks(session, &[click("shifts the emeralds out", 2, 0, QuickMove, &[], "")]);
    select(session, "picks the bread again", 0);
    container_clicks(session, &[click("shifts the last bread out", 2, 0, QuickMove, &[], "")]);
    close(session, "closes the farmer's trades");
    talk(session, "opens the farmer's trades again", farmer);
    close(session, "closes them again");
    let librarian = summon(session, LIBRARIAN);
    talk(session, "opens the librarian's trades", librarian);
    close(session, "closes the librarian's trades");
    talk(session, "opens the farmer's trades a last time", farmer);
    run(session, STRIKES);
    session.step("lets the farmer's body vanish", &[], SETTLE);
}

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scenarios((vanilla, None), (ours, None), "trading", &[(OPERATOR, market)])
}
