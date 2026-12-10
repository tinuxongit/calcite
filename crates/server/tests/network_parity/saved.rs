use std::fmt::Write;
use std::fs;
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;
use serde_json::Value;
use calcite_nbt::{Accounter, Tag, read_named};

const FOLDERS: [(&str, bool); 4] = [("players/data", false), ("players/stats", false), ("players/advancements", false), ("data/minecraft/maps", true)];
const SAVED_DATA: [&str; 14] = [
    "data/minecraft/scheduled_events.dat",
    "data/minecraft/game_rules.dat",
    "data/minecraft/scoreboard.dat",
    "data/minecraft/world_clocks.dat",
    "data/minecraft/weather.dat",
    "data/minecraft/random_sequences.dat",
    "data/minecraft/stopwatches.dat",
    "data/minecraft/command_storage.dat",
    "data/minecraft/custom_boss_events.dat",
    "data/other/command_storage.dat",
    "data/test/command_storage.dat",
    "dimensions/minecraft/overworld/data/minecraft/world_border.dat",
    "dimensions/minecraft/the_nether/data/minecraft/world_border.dat",
    "dimensions/minecraft/the_end/data/minecraft/world_border.dat",
];
const RAIDS_DATA: [&str; 3] = [
    "dimensions/minecraft/overworld/data/minecraft/raids.dat",
    "dimensions/minecraft/the_nether/data/minecraft/raids.dat",
    "dimensions/minecraft/the_end/data/minecraft/raids.dat",
];
const RAIDS_MASKED: [&str; 1] = ["tick"];
const BACKUP: &str = ".dat_old";
const LEVEL_DAT: &str = "level.dat";
const LEVEL_MASKED: [&str; 2] = ["LastPlayed", "Time"];
const MASKED_NBT: [&str; 8] = [
    "XpSeed",
    "DeathTime",
    "ticks_since_last_hurt_by_mob",
    "trigger_time",
    "ticks_since_last_warning",
    "clear_weather_time",
    "rain_time",
    "thunder_time",
];
const HASTY_PLAYER_FILE: &str = "dff81bb8-7d9f-3846-8e69-94049db47c2a.dat";
const HASTY_MASKED: [&str; 1] = ["OnGround"];
const SORTED_NBT: [&str; 5] = ["attributes", "active_effects", "recipes", "toBeDisplayed", "PlayerScores"];
const MASKED_STATS: [&str; 5] = [
    "minecraft:play_time",
    "minecraft:total_world_time",
    "minecraft:time_since_death",
    "minecraft:time_since_rest",
    "minecraft:sneak_time",
];
const DATE_SHAPE: &str = "dddd-dd-dd dd:dd:dd sdddd";
const PROGRESS_ENTRY: &str = "  \"";

pub fn compare(vanilla: &Path, ours: &Path) -> Vec<String> {
    let mut failures = Vec::new();
    for (folder, saved_data) in FOLDERS {
        let vanilla_names = names(&vanilla.join("world").join(folder));
        let our_names = names(&ours.join("world").join(folder));
        if vanilla_names != our_names {
            failures.push(format!(
                "{folder}: vanilla wrote {vanilla_names:?}, we wrote {our_names:?}"
            ));
            continue;
        }
        for name in vanilla_names.into_iter().filter(|name| !name.ends_with(BACKUP)) {
            let read = |root: &Path| {
                fs::read(root.join("world").join(folder).join(&name)).expect("saved files are readable")
            };
            let normalized = |root: &Path| if saved_data { normalize_saved_data(&read(root), &[]) } else { normalize(&name, &read(root)) };
            let (left, right) = (normalized(vanilla), normalized(ours));
            if left != right {
                failures.push(difference(&format!("{folder}/{name}"), &left, &right));
            }
        }
    }
    let saved = SAVED_DATA.iter().map(|file| (*file, &[][..])).chain(RAIDS_DATA.iter().map(|file| (*file, &RAIDS_MASKED[..])));
    for (file, masked) in saved {
        let read = |root: &Path| fs::read(root.join("world").join(file)).ok().map(|bytes| normalize_saved_data(&bytes, masked));
        let (left, right) = (read(vanilla), read(ours));
        if left != right {
            let show = |side: Option<String>| side.unwrap_or_else(|| "no file\n".to_owned());
            failures.push(difference(file, &show(left), &show(right)));
        }
    }
    let read = |root: &Path| fs::read(root.join("world").join(LEVEL_DAT)).ok().map(|bytes| normalize_saved_data(&bytes, &LEVEL_MASKED));
    let (left, right) = (read(vanilla), read(ours));
    if left != right {
        let show = |side: Option<String>| side.unwrap_or_else(|| "no file\n".to_owned());
        failures.push(difference(LEVEL_DAT, &show(left), &show(right)));
    }
    failures
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn read_nbt(bytes: &[u8]) -> Tag {
    let mut raw = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut raw).expect("NBT files are gzip");
    Tag::Compound(read_named(&raw, &mut Accounter::unlimited()).expect("NBT files are NBT"))
}

fn normalize_saved_data(bytes: &[u8], masked: &[&str]) -> String {
    let mut out = String::new();
    dump(&read_nbt(bytes), "", 0, true, masked, &mut out);
    out
}

fn normalize(name: &str, bytes: &[u8]) -> String {
    if name.ends_with(".dat") || name.ends_with(".dat_old") {
        let masked: &[&str] = if name == HASTY_PLAYER_FILE { &HASTY_MASKED } else { &[] };
        let mut out = String::new();
        dump(&read_nbt(bytes), "", 0, false, masked, &mut out);
        return out;
    }
    let text = String::from_utf8_lossy(bytes).into_owned();
    if name.ends_with(".json") && text.contains("\"stats\"") {
        let mut stats: Value = serde_json::from_str(&text).expect("stats files are JSON");
        if let Some(custom) = stats
            .pointer_mut("/stats/minecraft:custom")
            .and_then(Value::as_object_mut)
        {
            for key in MASKED_STATS {
                if let Some(value) = custom.get_mut(key) {
                    *value = Value::from(0);
                }
            }
        }
        return format!("{stats:#}");
    }
    sort_progress(&mask_dates(&text))
}

fn sort_progress(text: &str) -> String {
    let mut head = Vec::new();
    let mut entries: Vec<Vec<&str>> = Vec::new();
    for line in text.lines() {
        if line.starts_with(PROGRESS_ENTRY) {
            entries.push(vec![line]);
        } else if let Some(entry) = entries.last_mut() {
            entry.push(line);
        } else {
            head.push(line);
        }
    }
    let last = entries.pop();
    entries.sort();
    entries.extend(last);
    head.into_iter()
        .chain(entries.into_iter().flatten())
        .map(|line| format!("{line}\n"))
        .collect()
}

pub fn dump(tag: &Tag, key: &str, depth: usize, sort_keys: bool, masked: &[&str], out: &mut String) {
    let pad = "  ".repeat(depth);
    match tag {
        Tag::Compound(compound) => {
            out.push_str("{\n");
            let mut entries: Vec<_> = compound.iter().collect();
            if sort_keys {
                entries.sort_by_key(|(name, _)| *name);
            }
            for (name, value) in entries {
                write!(out, "{pad}  {name}: ").expect("strings grow");
                dump(value, name, depth + 1, sort_keys, masked, out);
            }
            writeln!(out, "{pad}}}").expect("strings grow");
        }
        Tag::List(values) => {
            let mut items: Vec<String> = values
                .iter()
                .map(|value| {
                    let mut item = String::new();
                    dump(value, "", depth + 1, sort_keys, masked, &mut item);
                    item
                })
                .collect();
            if SORTED_NBT.contains(&key) {
                items.sort();
            }
            out.push_str("[\n");
            for item in items {
                write!(out, "{pad}  {item}").expect("strings grow");
            }
            writeln!(out, "{pad}]").expect("strings grow");
        }
        _ if MASKED_NBT.contains(&key) || masked.contains(&key) => out.push_str("masked\n"),
        other => writeln!(out, "{other:?}").expect("strings grow"),
    }
}

fn mask_dates(text: &str) -> String {
    let characters: Vec<char> = text.chars().collect();
    let shape: Vec<char> = DATE_SHAPE.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < characters.len() {
        let window = characters.get(index..index + shape.len());
        let is_date = window.is_some_and(|window| {
            window.iter().zip(&shape).all(|(found, wanted)| match wanted {
                'd' => found.is_ascii_digit(),
                's' => *found == '+' || *found == '-',
                other => found == other,
            })
        });
        if is_date {
            out.push_str("<date>");
            index += shape.len();
        } else {
            out.push(characters[index]);
            index += 1;
        }
    }
    out
}

pub fn difference(name: &str, vanilla: &str, ours: &str) -> String {
    let line = vanilla
        .lines()
        .zip(ours.lines())
        .position(|(left, right)| left != right)
        .unwrap_or_else(|| vanilla.lines().count().min(ours.lines().count()));
    let window = |text: &str| {
        text.lines()
            .skip(line.saturating_sub(3))
            .take(14)
            .collect::<Vec<_>>()
            .join("\n    ")
    };
    format!(
        "{name} differs at line {line}\n  vanilla:\n    {}\n  ours:\n    {}",
        window(vanilla),
        window(ours)
    )
}
