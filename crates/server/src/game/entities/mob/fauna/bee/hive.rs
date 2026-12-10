use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::super::ageable::Ageable;
use super::super::super::{MobKind, mob_mut};
use super::super::Fauna;
use super::life::bee_mut;
use super::{FLAG_HAS_NECTAR, flag, set_flag};
use crate::game::entities::data::NO_GRAVITY;
use crate::game::entities::entity::Entity;
use crate::game::entities::leash::drop_leash;
use crate::game::entities::tick::Effect;

const SEDATED_STAY_OUT_TICKS: i32 = 400;
const IGNORED_BEE_TAGS: [&str; 25] = [
    "Air",
    "drop_chances",
    "equipment",
    "Brain",
    "CanPickUpLoot",
    "DeathTime",
    "fall_distance",
    "FallFlying",
    "Fire",
    "HurtTime",
    "LeftHanded",
    "Motion",
    "NoGravity",
    "OnGround",
    "PortalCooldown",
    "Pos",
    "Rotation",
    "sleeping_pos",
    "CannotEnterHiveTicks",
    "TicksSincePollination",
    "CropsGrownSincePollination",
    "hive_pos",
    "Passengers",
    "leash",
    "UUID",
];
const MIN_OCCUPATION_TICKS_NECTAR: i32 = 2400;
const MIN_OCCUPATION_TICKS_NECTARLESS: i32 = 600;
const ENTITY_DATA: &str = "entity_data";
const FLOWER_CHANCE: f32 = 0.9;
const ID: &str = "id";
const TICKS_IN_HIVE: &str = "ticks_in_hive";
const MIN_TICKS_IN_HIVE: &str = "min_ticks_in_hive";

pub struct BeeEntering {
    pub hive: [i32; 3],
    pub occupant: Tag,
    pub flower: Option<[i32; 3]>,
}

pub fn without_ignored_tags(mut tag: Compound) -> Compound {
    for key in IGNORED_BEE_TAGS {
        tag.remove(key);
    }
    tag
}

fn typed_entity_data(saved: &Compound) -> Option<Compound> {
    let mut stored = saved.copy();
    let id = stored.remove(ID)?;
    let mut encoded = stored.copy();
    encoded.insert(ID.to_owned(), id);
    Some(encoded)
}

pub fn occupant(entity_data: Compound, ticks_in_hive: i32, min_ticks_in_hive: i32) -> Tag {
    let mut occupant = Compound::new();
    occupant.insert(ENTITY_DATA.to_owned(), Tag::Compound(entity_data));
    occupant.insert(TICKS_IN_HIVE.to_owned(), Tag::Int(ticks_in_hive));
    occupant.insert(MIN_TICKS_IN_HIVE.to_owned(), Tag::Int(min_ticks_in_hive));
    Tag::Compound(occupant)
}

pub fn enter_hive(entity: &mut Entity) -> Option<Effect> {
    let bee = bee_mut(entity)?;
    let (hive, flower) = bee.mind.entering_hive.take()?;
    let current = std::mem::replace(&mut bee.mind.saved_flower_pos, flower);
    let saved = save_unleashed(entity);
    if let Some(bee) = bee_mut(entity) {
        bee.mind.saved_flower_pos = current;
    }
    let nectar = flag(&entity.data, FLAG_HAS_NECTAR);
    let entity_data = typed_entity_data(&without_ignored_tags(saved?))?;
    let min_ticks = if nectar { MIN_OCCUPATION_TICKS_NECTAR } else { MIN_OCCUPATION_TICKS_NECTARLESS };
    let occupant = occupant(entity_data, 0, min_ticks);
    Some(Effect::EnterHive(Box::new(BeeEntering { hive, occupant, flower })))
}

fn save_unleashed(entity: &mut Entity) -> Option<Compound> {
    let (leash, home) = (entity.leash, mob_mut(&mut entity.behavior).home);
    drop_leash(entity, false, false);
    let saved = entity.save_alone();
    entity.leash = leash;
    mob_mut(&mut entity.behavior).home = home;
    saved
}

pub struct Leaving {
    pub hive: [i32; 3],
    pub ticks_in_hive: i32,
    pub flower: Option<[i32; 3]>,
    pub honey_delivered: bool,
}

pub fn leave_hive(entity: &mut Entity, leaving: &Leaving, random: &mut impl RandomSource) {
    entity.data.set(NO_GRAVITY, EntityValue::Bool(true));
    let Entity { data, behavior, .. } = entity;
    let mob = mob_mut(behavior);
    let MobKind::Fauna(Fauna::Bee(bee)) = &mut mob.kind else {
        return;
    };
    bee.mind.hive_pos = Some(leaving.hive);
    let ageable = &mut bee.animal.ageable;
    if !Ageable::age_locked(data) {
        let age = ageable.age;
        if age < 0 {
            ageable.set_age(data, (age + leaving.ticks_in_hive).min(0));
        } else if age > 0 {
            ageable.set_age(data, (age - leaving.ticks_in_hive).max(0));
        }
    }
    bee.animal.in_love = (bee.animal.in_love - leaving.ticks_in_hive).max(0);
    if leaving.flower.is_some() && bee.mind.saved_flower_pos.is_none() && random.next_float() < FLOWER_CHANCE {
        bee.mind.saved_flower_pos = leaving.flower;
    }
    if leaving.honey_delivered {
        set_flag(data, FLAG_HAS_NECTAR, false);
        bee.mind.crops_grown_since_pollination = 0;
    }
}

pub fn provoke_released(entity: &mut Entity, target: Option<i32>) {
    let mob = mob_mut(&mut entity.behavior);
    match target {
        Some(target) => mob.target = Some(target),
        None => {
            if let MobKind::Fauna(Fauna::Bee(bee)) = &mut mob.kind {
                bee.mind.stay_out_of_hive_countdown = SEDATED_STAY_OUT_TICKS;
            }
        }
    }
}
