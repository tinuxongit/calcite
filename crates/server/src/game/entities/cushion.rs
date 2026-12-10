use calcite_data::entity_data_ids::CUSHION_DATA_COLOR;
use calcite_data::{Block, data_serializers};
use calcite_nbt::Tag;
use calcite_data::damage_type_ids::{IN_FIRE, LAVA};
use calcite_physics::{BooleanOp, CollisionContext, FluidState, collided_along_vector, create, join, outline_shape};
use calcite_random::RandomSource;
use calcite_protocol::play::{self, BlockParticles, EntityValue};
use calcite_worldgen::feature::LevelReader;

use super::data::TICKS_FROZEN;
use super::load_codecs::{block_pos, named};
use crate::game::value_input::Input;
use super::entity::{Behavior, Entity};
use super::tick::Effect;
use super::{ENTITY_DIE, game_event, killed_event};
use crate::game::play::DamageSource;
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};
use crate::log;
use crate::physics::{Aabb, Fluids, LevelView, block_collisions};
use crate::world::World;

pub const CUSHION: &str = "minecraft:cushion";
pub const COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];
const COLOR: u8 = CUSHION_DATA_COLOR;
const COLOR_COMPONENT: &str = "minecraft:cushion/color";
const CHECK_INTERVAL: i32 = 100;
const BELOW_WORLD: i32 = 64;
const ATTACH_RANGE: f64 = 16.0;
const ANCHOR_DEPTH: f64 = 0.015_625;
const ANCHOR_REACH: f64 = 0.125;
const DEFLATE: f64 = 1.0e-7;
const FIRE_TAG: &str = "minecraft:fire";
const BREAK_SOUND: &str = "minecraft:entity.cushion.break";
pub const SIT_SOUND: &str = "minecraft:entity.cushion.sit";
pub const GET_UP_SOUND: &str = "minecraft:entity.cushion.get_up";
const BLOCK_PARTICLE: &str = "minecraft:block";
const PARTICLE_HEIGHT: f64 = 2.0 / 3.0;
const PARTICLE_COUNT: i32 = 10;
const PARTICLE_SPEED: f32 = 0.05;
const LAVA_IGNITE_TICKS: i32 = 300;
const BURN_SOUND: &str = "minecraft:entity.generic.burn";
const BURN_VOLUME: f32 = 0.4;
const BURN_PITCH: f32 = 2.0;
const BURN_SPREAD: f32 = 0.4;

pub struct CushionState {
    pub pos: [i32; 3],
    ticks_since_check: i32,
}

impl CushionState {
    pub fn new() -> CushionState {
        CushionState { pos: [0; 3], ticks_since_check: 0 }
    }

    fn due(&self) -> bool {
        self.ticks_since_check >= CHECK_INTERVAL
    }

    fn check_due(&mut self) -> bool {
        let due = self.due();
        self.ticks_since_check += 1;
        if due {
            self.ticks_since_check = 0;
        }
        due
    }
}

pub fn rests(entity: &mut Entity, min_y: i32) -> bool {
    if below_world(entity, min_y) {
        return false;
    }
    state_mut(entity).is_some_and(|cushion| !cushion.due() && !cushion.check_due())
}

fn below_world(entity: &Entity, min_y: i32) -> bool {
    entity.body.position[1] < f64::from(min_y - BELOW_WORLD)
}

fn state_mut(entity: &mut Entity) -> Option<&mut CushionState> {
    match &mut entity.behavior {
        Behavior::Cushion(cushion) => Some(cushion),
        _ => None,
    }
}

pub fn is_cushion(entity: &Entity) -> bool {
    matches!(entity.behavior, Behavior::Cushion(_))
}

pub fn color(entity: &Entity) -> usize {
    match entity.data.get(COLOR) {
        EntityValue::Id(_, color) => usize::try_from(*color).unwrap_or(0).min(COLORS.len() - 1),
        _ => 0,
    }
}

pub fn set_color(entity: &mut Entity, color: usize) {
    entity.data.set(COLOR, EntityValue::Id(i32::from(data_serializers::DYE_COLOR), color as i32));
}

pub fn implicit_components(entity: &Entity) -> Vec<(u16, calcite_items::Value)> {
    let color = Tag::String(COLORS[color(entity)].to_owned());
    super::loot_facts::component_value(COLOR_COMPONENT, &color).into_iter().collect()
}

pub fn item_name(color: usize) -> String {
    format!("minecraft:{}_cushion", COLORS[color])
}

pub fn snap(entity: &mut Entity) {
    let pos = entity.body.position.map(|axis| axis.floor() as i32);
    if let Some(cushion) = state_mut(entity) {
        cushion.pos = pos;
    }
}

pub fn load(entity: &mut Entity, input: &mut Input) {
    snap(entity);
    let stored = input.read("block_pos", block_pos);
    let block = entity.body.position.map(|axis| axis.floor() as i32);
    match stored {
        Some(pos) if distance_squared(pos, block) < ATTACH_RANGE * ATTACH_RANGE => {
            if let Some(cushion) = state_mut(entity) {
                cushion.pos = pos;
            }
        }
        Some([x, y, z]) => log::error(&format!("Block-attached entity at invalid position: BlockPos{{x={x}, y={y}, z={z}}}")),
        None => log::error("Block-attached entity at invalid position: null"),
    }
    if let Some(color) = input.read("color", |tag| named(tag, &COLORS)) {
        set_color(entity, color);
    }
}

fn distance_squared(a: [i32; 3], b: [i32; 3]) -> f64 {
    (0..3).map(|axis| f64::from(a[axis] - b[axis]).powi(2)).sum()
}

pub fn save(entity: &Entity, put: &mut dyn FnMut(&str, Tag)) {
    if let Behavior::Cushion(cushion) = &entity.behavior {
        put("block_pos", Tag::IntArray(cushion.pos.to_vec()));
    }
    put("color", Tag::String(COLORS[color(entity)].to_owned()));
}

pub fn tick(entity: &mut Entity, world: &World, level: usize, entity_drops: bool) -> Vec<Effect> {
    if below_world(entity, world.levels[level].dimension_type.min_y) {
        return vec![Effect::Discard];
    }
    if !state_mut(entity).is_some_and(CushionState::check_due) {
        return Vec::new();
    }
    let mut effects = match soaked_in(entity, world, level) {
        Some(fluid) => soak(entity, fluid, entity_drops),
        None => Vec::new(),
    };
    if !entity.removed && in_fire(entity, world, level) {
        let source = DamageSource::of(IN_FIRE.get());
        effects.extend(hurt(entity, &source, (entity_drops, true)).unwrap_or_default());
    }
    if !effects.is_empty() {
        return effects;
    }
    if entity.removed || survives_at(world, level, &entity.bounding_box()) {
        return Vec::new();
    }
    let mut effects = vec![Effect::Discard];
    effects.extend(drop_item(entity, false, entity_drops, false));
    effects
}

fn soaked_in(entity: &Entity, world: &World, level: usize) -> Option<FluidState> {
    let pos = entity.body.block_position();
    let fluid = FluidState::of(world.block_state(level, pos));
    let area = fluid.area(&LevelView { world, level }, pos)?;
    collided_along_vector(&entity.bounding_box(), [0.0; 3], [area]).then_some(fluid)
}

fn soak(entity: &mut Entity, fluid: FluidState, entity_drops: bool) -> Vec<Effect> {
    if fluid.is_water() {
        entity.fire_ticks = entity.fire_ticks.min(0);
        return Vec::new();
    }
    if !fluid.is_lava() {
        return Vec::new();
    }
    entity.data.set(TICKS_FROZEN, EntityValue::Int(0));
    if entity.fire_immune() {
        return Vec::new();
    }
    entity.fire_ticks = entity.fire_ticks.max(LAVA_IGNITE_TICKS);
    let Some(mut effects) = hurt(entity, &DamageSource::of(LAVA.get()), (entity_drops, true)) else {
        return Vec::new();
    };
    if !entity.silent() {
        let pitch = BURN_PITCH + entity.random.next_float() * BURN_SPREAD;
        effects.push(Effect::Sound(Footstep { sound: sound_id(BURN_SOUND).into(), volume: BURN_VOLUME, pitch, position: entity.body.position }, NEUTRAL));
    }
    effects
}

pub fn in_fire(entity: &Entity, world: &World, level: usize) -> bool {
    let area = entity.bounding_box().deflate(DEFLATE);
    blocks_in(&area).any(|pos| world.block_state(level, pos).is_in_tag(FIRE_TAG))
}

fn blocks_in(area: &Aabb) -> impl Iterator<Item = [i32; 3]> {
    let from = area.min.map(|axis| axis.floor() as i32);
    let to = area.max.map(|axis| axis.floor() as i32);
    (from[0]..=to[0]).flat_map(move |x| (from[1]..=to[1]).flat_map(move |y| (from[2]..=to[2]).map(move |z| [x, y, z])))
}

pub fn survives_at(world: &World, level: usize, area: &Aabb) -> bool {
    anchored_below(world, level, area) && !covered(world, level, area)
}

pub fn placeable_at(world: &World, level: usize, area: &Aabb) -> bool {
    survives_at(world, level, area) && !buried(world, level, area)
}

fn anchored_below(world: &World, level: usize, area: &Aabb) -> bool {
    let anchor = Aabb::new([area.min[0], area.min[1] - ANCHOR_DEPTH, area.min[2]], [next_down(area.max[0]), area.min[1], next_down(area.max[2])]);
    let search = Aabb::new([anchor.min[0], anchor.min[1] - ANCHOR_REACH, anchor.min[2]], anchor.max);
    let context = CollisionContext::empty();
    blocks_in(&search).any(|pos| {
        let shape = outline_shape(world.block_state(level, pos), &world.levels[level], pos, &context);
        !shape.is_empty() && shape.bounds().moved(pos.map(f64::from)).intersects(&anchor)
    })
}

fn next_down(value: f64) -> f64 {
    f64::from_bits(value.to_bits() - 1)
}

fn covered(world: &World, level: usize, area: &Aabb) -> bool {
    blocks_in(&area.deflate(DEFLATE)).all(|pos| world.levels[level].suffocating(world.block_state(level, pos), pos))
}

fn buried(world: &World, level: usize, area: &Aabb) -> bool {
    let slice = Aabb::new(area.min, [area.max[0], area.min[1] + ANCHOR_DEPTH, area.max[2]]).deflate(DEFLATE);
    let mut exposed = create(slice.min, slice.max);
    for (_, collider) in block_collisions(world, level, slice, Fluids::Pass) {
        exposed = join(&exposed, &collider, BooleanOp::ONLY_FIRST);
        if exposed.is_empty() {
            return true;
        }
    }
    false
}

pub fn hurt(entity: &mut Entity, source: &DamageSource, (entity_drops, mob_griefing): (bool, bool)) -> Option<Vec<Effect>> {
    let denied = source.causing.as_ref().is_some_and(|culprit| culprit.player && !culprit.may_build);
    if denied || entity.invulnerable_to_base(source) || !mob_griefing && source.causing.as_ref().is_some_and(|culprit| culprit.mob) {
        return None;
    }
    if entity.removed {
        return Some(Vec::new());
    }
    entity.removed = true;
    let mut effects = vec![Effect::Discard];
    effects.push(killed_event(entity, source));
    let infinite = source.causing.as_ref().is_some_and(|culprit| culprit.player && culprit.creative);
    effects.extend(drop_item(entity, infinite, entity_drops, false));
    Some(effects)
}

pub fn drop_item(entity: &Entity, infinite: bool, entity_drops: bool, struck: bool) -> Vec<Effect> {
    let mut effects: Vec<Effect> = sound(entity, BREAK_SOUND).into_iter().collect();
    effects.push(breaking_particles(entity));
    if entity_drops && !infinite {
        let (stack, at) = (entity.named_item(&item_name(color(entity))), entity.body.position);
        effects.push(if struck { Effect::StruckDrop(stack, at) } else { Effect::DropAt(stack, at) });
    }
    effects
}

pub fn thunder_hit(entity: &mut Entity, entity_drops: bool) -> Vec<Effect> {
    entity.removed = true;
    let mut effects = vec![Effect::Discard, game_event(entity, ENTITY_DIE)];
    effects.extend(drop_item(entity, false, entity_drops, true));
    effects
}

pub fn sound(entity: &Entity, name: &str) -> Option<Effect> {
    if entity.silent() {
        return None;
    }
    Some(Effect::Sound(Footstep { sound: sound_id(name).into(), volume: 1.0, pitch: 1.0, position: entity.body.position }, NEUTRAL))
}

fn breaking_particles(entity: &Entity) -> Effect {
    let size = entity.size();
    let [x, y, z] = entity.body.position;
    let position = [x, y + f64::from(size.height) * PARTICLE_HEIGHT, z];
    let particle = calcite_data::particle_id(BLOCK_PARTICLE);
    let wool = Block::from_name(&format!("minecraft:{}_wool", COLORS[color(entity)])).expect("vanilla has wool of every color").default_state();
    let packet = play::block_particles(&BlockParticles {
        particle,
        state: i32::from(wool.id()),
        position,
        spread: [size.width / 4.0, size.height / 4.0, size.width / 4.0],
        speed: PARTICLE_SPEED,
        count: PARTICLE_COUNT,
    });
    Effect::Nearby(packet, position)
}

pub fn push(entity: &mut Entity, impulse: [f64; 3], entity_drops: bool) -> Vec<Effect> {
    if entity.removed || impulse.iter().map(|axis| axis * axis).sum::<f64>() <= 0.0 {
        return Vec::new();
    }
    entity.removed = true;
    let mut effects = vec![Effect::Discard, game_event(entity, ENTITY_DIE)];
    effects.extend(drop_item(entity, false, entity_drops, false));
    effects
}

pub fn pos(entity: &Entity) -> Option<[i32; 3]> {
    match &entity.behavior {
        Behavior::Cushion(cushion) => Some(cushion.pos),
        _ => None,
    }
}

pub fn apply_stack(entity: &mut Entity, stack: &calcite_items::ItemStack) {
    let color = match stack.component(COLOR_COMPONENT) {
        Some(calcite_items::Value::Enum(id)) => Some(usize::from(*id)),
        Some(calcite_items::Value::Reference(id)) => Some(*id as usize),
        Some(calcite_items::Value::Named(name)) => COLORS.iter().position(|candidate| name.strip_prefix("minecraft:").unwrap_or(name) == *candidate),
        _ => None,
    };
    if let Some(color) = color.filter(|color| *color < COLORS.len()) {
        set_color(entity, color);
    }
}
