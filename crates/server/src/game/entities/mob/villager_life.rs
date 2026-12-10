use calcite_ai::brain::keys::NEAREST_VISIBLE_LIVING_ENTITIES;
use calcite_ai::brain::{MemoryKind, MemoryValue};
use calcite_protocol::{play, plain_text};

use super::death::describe;
use super::gossips::{MAJOR_NEGATIVE, MINOR_NEGATIVE};
use super::hurt::Place;
use super::living::health;
use super::villager::VillagerData;
use super::villager_view::remembers_poi;
use super::{mob_mut, villager_of_mut};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::{DeathNotice, Effect};
use crate::game::play::{Culprit, DamageSource};

const HURT_GOSSIP: i32 = 25;
const KILLED_GOSSIP: i32 = 25;
const ANGRY_EVENT: u8 = 13;
const WITCH: &str = "minecraft:witch";
const POI_MEMORIES: [MemoryKind; 4] = [MemoryKind::Home, MemoryKind::JobSite, MemoryKind::PotentialJobSite, MemoryKind::MeetingPoint];

pub struct Witnessed {
    pub murderer: u128,
    pub kind: usize,
    pub position: [f64; 3],
    pub eye: [f64; 3],
    pub candidates: Vec<Candidate>,
}

pub struct Candidate {
    pub id: i32,
    pub tested: Option<bool>,
    pub sighted: Option<bool>,
}

pub fn hurt_by(entity: &mut Entity, attacker: &Culprit, effects: &mut Vec<Effect>) {
    let alive = health(&entity.data) > 0.0;
    let id = entity.id;
    let Some(villager) = villager_of_mut(entity) else {
        return;
    };
    villager.gossips.add(attacker.uuid, MINOR_NEGATIVE, HURT_GOSSIP);
    effects.extend(villager.reprice(Some(attacker.uuid), false));
    if alive && attacker.player {
        effects.push(Effect::ToTrackers(play::entity_event(id, ANGRY_EVENT)));
    }
}

pub fn died(entity: &mut Entity, source: &DamageSource, place: &Place, effects: &mut Vec<Effect>) {
    if super::villager_of(entity).is_none() {
        return;
    }
    if let Some(villager) = villager_of_mut(entity) {
        villager.trading_player = None;
    }
    let sensing = mob_mut(&mut entity.behavior).sensing.clone();
    effects.push(Effect::DeathNotice(DeathNotice::Villager(describe(entity, place), Box::new(source.clone()))));
    let (kind, position) = (entity.kind, entity.body.position);
    let eye_height = f64::from(entity.size().eye_height);
    let Some(mind) = super::villager_mind_mut(entity) else {
        return;
    };
    if let Some(murderer) = source.causing.as_ref()
        && let Some(visible) = mind.memories.get(NEAREST_VISIBLE_LIVING_ENTITIES)
    {
        let candidates = visible.nearby.iter().map(|&id| Candidate { id, tested: visible.tested(id), sighted: sensing.cached(id) }).collect();
        let [x, y, z] = position;
        let eye = [x, y + eye_height, z];
        effects.push(Effect::Witnessed(Box::new(Witnessed { murderer: murderer.uuid, kind, position, eye, candidates })));
    }
    release_all_pois(entity, place.world);
}

pub fn release_all_pois(entity: &mut Entity, world: &crate::world::World) {
    let profession = VillagerData::of(&entity.data, calcite_data::entity_data_ids::VILLAGER_DATA_VILLAGER_DATA).profession as u32;
    let Some(mind) = super::villager_mind_mut(entity) else {
        return;
    };
    for memory in POI_MEMORIES {
        let Some(MemoryValue::Global(at)) = mind.memories.values().find(|(held, _, _)| *held == memory).map(|(_, value, _)| value.clone()) else {
            continue;
        };
        let Some(level) = world.level_index(&at.dimension) else {
            continue;
        };
        let mut poi = world.levels[level].poi.borrow_mut();
        if poi.type_at(at.pos).is_some_and(|kind| remembers_poi(memory, kind, profession)) {
            poi.release(at.pos);
        }
    }
}

pub fn struck_into_witch(entity: &mut Entity, bolt: &Entity, place: &Place) -> Option<Effect> {
    super::villager_of(entity)?;
    let [x, y, z] = bolt.body.position.map(|axis| calcite_java::format_fixed(axis, 2));
    let level_name = &place.world.data.level_name;
    let bolt_name = plain_text(&bolt.display_name(None));
    let line = format!("Villager {} was struck by lightning LightningBolt['{bolt_name}'/{}, l='ServerLevel[{level_name}]', x={x}, y={y}, z={z}].", describe(entity, place), bolt.id);
    release_all_pois(entity, place.world);
    let conversion = super::Conversion { kind: WITCH, keep: false, after: vec![Effect::Log(line)], grown_from: None, finalized: true };
    Some(Effect::Convert(Box::new(conversion)))
}

pub fn learn_murder(entity: &mut Entity, murderer: u128) {
    if let Some(villager) = villager_of_mut(entity) {
        villager.gossips.add(murderer, MAJOR_NEGATIVE, KILLED_GOSSIP);
    }
}
