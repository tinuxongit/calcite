use std::net::SocketAddr;
use std::path::Path;

use calcite_protocol::play;

use super::commands::{run, suggest};
use super::datapacks::{add_later, run_reloading};
use super::debug_values::{step_with_sorted_values, subscription};
use super::explorer_maps;
use super::pair::Pair;
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

pub const GROUP: &str = "locate";
const DEBUG_STRUCTURES: &str = "minecraft:structures";
const BESIDE_THE_MINESHAFT: &[&str] = &["setblock 120 199 -56 stone", "tp @s 120.5 200 -55.5"];

const STRUCTURES: &[&str] = &[
    "locate structure minecraft:village_plains",
    "locate structure #minecraft:village",
    "locate structure mineshaft",
    "locate structure #minecraft:on_ocean_explorer_maps",
    "locate structure #minecraft:eye_of_ender_located",
    "locate structure minecraft:fortress",
    "execute in minecraft:the_nether run locate structure fortress",
    "execute in minecraft:the_nether run locate structure #minecraft:ruined_portal",
    "locate structure nope",
    "locate structure #minecraft:nope",
    "locate structure Bad",
    "locate structure #",
    "locate structure",
];
const RESHAPED: &str = "reshaped";
const RESHAPED_STRUCTURES: &[&str] = &["locate structure minecraft:monument", "locate structure minecraft:village_plains", "locate structure minecraft:mineshaft"];
const UNSEEN_STRUCTURES: &[&str] = &["locate structure minecraft:village_savanna", "execute positioned 3000 0 3000 run locate structure minecraft:monument", "execute positioned 3000 0 3000 run locate structure minecraft:village_plains", "execute positioned 3000 0 3000 run locate structure minecraft:mineshaft"];
const BIOMES: &[&str] = &[
    "locate biome minecraft:plains",
    "locate biome #minecraft:is_overworld",
    "locate biome #minecraft:is_ocean",
    "locate biome minecraft:the_void",
    "execute in minecraft:the_nether run locate biome #minecraft:is_nether",
    "execute in minecraft:the_end run locate biome minecraft:the_end",
    "locate biome nope",
    "locate biome #minecraft:nope",
];
const POIS: &[&str] = &[
    "setblock ~3 ~ ~ bell",
    "setblock ~-5 ~ ~2 composter",
    "setblock ~ ~ ~7 lodestone",
    "locate poi minecraft:meeting",
    "locate poi #minecraft:acquirable_job_site",
    "locate poi lodestone",
    "locate poi minecraft:nether_portal",
    "locate poi #minecraft:bee_home",
    "locate poi nope",
];
const SUGGESTIONS: &[&str] = &[
    "/locate ",
    "/locate structure ",
    "/locate structure #",
    "/locate structure minecraft:vil",
    "/locate structure #minecraft:v",
    "/locate biome #",
    "/locate biome min",
    "/locate poi ",
    "/locate poi #",
];

pub fn set_up(pair: &mut Pair) {
    explorer_maps::set_up(pair);
}

pub fn compare(pair: &mut Pair) -> Vec<String> {
    let (vanilla, ours) = pair.addresses();
    let mut failures = compare_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, locate)]);
    let dirs = [pair.vanilla.dir.clone(), pair.ours.dir.clone()];
    let servers: [&Path; 2] = [dirs[0].as_path(), dirs[1].as_path()];
    add_later(GROUP, RESHAPED, servers);
    failures.extend(compare_scenarios((vanilla, None), (ours, None), "reshaped tags", &[(OPERATOR, reshape)]));
    failures
}

fn reshape(session: &mut Session) {
    run(session, RESHAPED_STRUCTURES);
    run_reloading(session, &["reload"]);
    run(session, RESHAPED_STRUCTURES);
    run(session, UNSEEN_STRUCTURES);
}

fn locate(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    run(session, STRUCTURES);
    run(session, BIOMES);
    run(session, POIS);
    suggest(session, SUGGESTIONS);
    run(session, BESIDE_THE_MINESHAFT);
    step_with_sorted_values(session, "subscribes to structures", &[play::debug_subscription_request(&[subscription(DEBUG_STRUCTURES)])]);
}
