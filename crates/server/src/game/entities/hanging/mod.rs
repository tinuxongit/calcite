pub mod frame;
pub mod painting;

use calcite_data::entity_data_ids::HANGING_ENTITY_DATA_DIRECTION;
use calcite_data::{BlockState, Direction, data_serializers};
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;

use super::{ENTITY_DIE, Entities, game_event, killed_event};
use super::data::SynchedData;
use super::load_codecs::block_pos;
use crate::game::value_input::Input;
use super::entity::{Behavior, Entity};
use super::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};
use crate::game::play::DamageSource;
use crate::log;
use crate::physics::Aabb;
use crate::physics::{Fluids, no_collision};
use crate::world::World;
use crate::world::interaction::hits_border;
use crate::world::redstone::is_diode;

const CHECK_INTERVAL: i32 = 100;
const BELOW_WORLD: i32 = 64;
const DROP_OFFSET: f32 = 0.15;
const QUARTER_TURN: f32 = 90.0;
const ATTACH_RANGE: f64 = 16.0;
pub use painting::PAINTING;

pub struct Hanging {
    pub pos: [i32; 3],
    pub direction: Direction,
    ticks_since_check: i32,
}

impl Hanging {
    pub fn new() -> Hanging {
        Hanging { pos: [0; 3], direction: Direction::South, ticks_since_check: 0 }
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

pub fn hanging(entity: &Entity) -> Option<&Hanging> {
    match &entity.behavior {
        Behavior::Frame(frame) => Some(&frame.hanging),
        Behavior::Painting(painting) => Some(&painting.hanging),
        _ => None,
    }
}

pub fn keep_placed_yaw(entity: &mut Entity, tag: &Compound) {
    if hanging(entity).is_none() {
        return;
    }
    if let Some(yaw) = tag.list("Rotation").and_then(|values| values.first()).and_then(Tag::float_value) {
        entity.body.rotation[0] = yaw;
    }
}

pub fn horizontal_index(direction: Direction) -> i32 {
    match direction {
        Direction::South => 0,
        Direction::West => 1,
        Direction::North => 2,
        Direction::East => 3,
        Direction::Down | Direction::Up => -1,
    }
}

pub fn from_3d(value: i32) -> Direction {
    Direction::ALL[(value % 6).unsigned_abs() as usize]
}

pub fn set_direction_data(data: &mut SynchedData, direction: Direction) {
    data.set(HANGING_ENTITY_DATA_DIRECTION, EntityValue::Id(i32::from(data_serializers::DIRECTION), direction as i32));
}

pub fn face_sideways(entity: &mut Entity, direction: Direction) {
    entity.body.rotation[0] = horizontal_index(direction) as f32 * QUARTER_TURN;
}

pub fn turn_to(entity: &mut Entity, direction: Direction) {
    if direction.is_horizontal() {
        entity.body.rotation = [horizontal_index(direction) as f32 * QUARTER_TURN, 0.0];
    } else {
        let step = direction.offset()[1] as f32;
        entity.body.rotation = [0.0, -QUARTER_TURN * step];
    }
}

pub fn wall_center(pos: [i32; 3], direction: Direction, shift: f64) -> [f64; 3] {
    let step = direction.offset();
    [0, 1, 2].map(|axis| f64::from(pos[axis]) + 0.5 + f64::from(step[axis]) * -shift)
}

pub fn of_size(center: [f64; 3], size: [f64; 3]) -> Aabb {
    Aabb {
        min: [0, 1, 2].map(|axis| center[axis] - size[axis] / 2.0),
        max: [0, 1, 2].map(|axis| center[axis] + size[axis] / 2.0),
    }
}

pub fn is_supporting(state: BlockState) -> bool {
    state.is_solid() || is_diode(state.block().redstone_rule())
}

pub fn collides_with_blocks(world: &World, level: usize, area: Aabb) -> bool {
    !no_collision(world, level, area, Fluids::Pass)
}

pub fn coexists(store: &Entities, id: i32, area: &Aabb, (kind, direction): (Option<usize>, Direction)) -> bool {
    !store.search(area).into_iter().any(|other| {
        other != id
            && store.get(other).is_some_and(|entity| {
                hanging(entity).is_some_and(|hanging| Some(entity.kind) == kind || hanging.direction == direction)
            })
    })
}

pub fn drop_position(entity: &Entity, direction: Direction) -> [f64; 3] {
    let step = direction.offset();
    let [x, y, z] = entity.body.position;
    let offset = |axis: usize| f64::from(step[axis] as f32 * DROP_OFFSET);
    [x + offset(0), y, z + offset(2)]
}

pub fn below_world(entity: &Entity, world: &World, level: usize) -> bool {
    below(entity, world.levels[level].dimension_type.min_y)
}

fn below(entity: &Entity, min_y: i32) -> bool {
    entity.body.position[1] < f64::from(min_y - BELOW_WORLD)
}

pub fn rests(entity: &mut Entity, min_y: i32) -> bool {
    !below(entity, min_y) && hanging_mut(entity).is_some_and(|hanging| !hanging.due() && !hanging.check_due())
}

pub fn sound(entity: &Entity, name: &str) -> Option<Effect> {
    if entity.silent() {
        return None;
    }
    let step = Footstep { sound: sound_id(name).into(), volume: 1.0, pitch: 1.0, position: entity.body.position };
    Some(Effect::Sound(step, NEUTRAL))
}

fn check_due(entity: &mut Entity) -> bool {
    hanging_mut(entity).is_some_and(Hanging::check_due)
}

pub fn candidate(kind: usize, (pos, direction): ([i32; 3], Direction), held: &calcite_items::ItemStack, (world, level): (&World, usize), store: &Entities) -> Option<Entity> {
    let mut entity = super::create_entity(kind, 0)?;
    match entity.behavior {
        Behavior::Frame(_) => frame::place(&mut entity, pos, direction),
        Behavior::Painting(_) => {
            if !painting::create(&mut entity, pos, direction, (world, level), store) {
                return None;
            }
        }
        _ => return None,
    }
    entity.apply_stack_config(held);
    can_be_placed(&entity, world, level, store).then_some(entity)
}

pub fn walls_only(kind: usize) -> bool {
    calcite_data::entity_types()[kind].name == PAINTING
}

pub fn is_hanging(kind: usize) -> bool {
    matches!(calcite_data::entity_types()[kind].name, frame::ITEM_FRAME | frame::GLOW_ITEM_FRAME | PAINTING)
}

pub fn placement_sound(entity: &Entity) -> Option<Effect> {
    match entity.behavior {
        Behavior::Frame(_) => frame::placement_sound(entity),
        Behavior::Painting(_) => painting::placement_sound(entity),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub enum Cause {
    Nothing,
    Entity,
    Player { infinite: bool },
}

pub fn cause_of(source: &DamageSource) -> Cause {
    match &source.causing {
        Some(culprit) if culprit.player => Cause::Player { infinite: culprit.creative },
        Some(_) => Cause::Entity,
        None => Cause::Nothing,
    }
}

pub fn attached_hurt(entity: &mut Entity, source: &DamageSource, invulnerable: bool, (entity_drops, mob_griefing): (bool, bool)) -> Option<Vec<Effect>> {
    if invulnerable || !mob_griefing && source.causing.as_ref().is_some_and(|culprit| culprit.mob) {
        return None;
    }
    if entity.removed {
        return Some(Vec::new());
    }
    let mut effects = on_killed(entity);
    entity.removed = true;
    effects.push(Effect::Discard);
    effects.push(killed_event(entity, source));
    let causer = source.causing.as_ref().map(|causing| causing.uuid);
    effects.extend(drop_item(entity, cause_of(source), entity_drops, causer));
    Some(effects)
}

pub fn load_block_pos(entity: &mut Entity, input: &mut Input) {
    let stored = input.read("block_pos", block_pos);
    let block = entity.body.position.map(|value| value.floor() as i32);
    match stored {
        Some(pos) if distance_squared(pos, block) < ATTACH_RANGE * ATTACH_RANGE => if let Some(hanging) = hanging_mut(entity) {
            hanging.pos = pos;
        },
        Some([x, y, z]) => log::error(&format!("Block-attached entity at invalid position: BlockPos{{x={x}, y={y}, z={z}}}")),
        None => log::error("Block-attached entity at invalid position: null"),
    }
}

fn distance_squared(a: [i32; 3], b: [i32; 3]) -> f64 {
    (0..3).map(|axis| f64::from(a[axis] - b[axis]).powi(2)).sum()
}

pub fn push(entity: &mut Entity, impulse: [f64; 3], entity_drops: bool) -> Vec<Effect> {
    let moved = impulse.iter().map(|axis| axis * axis).sum::<f64>() > 0.0;
    if !movable(entity) || entity.removed || !moved {
        return Vec::new();
    }
    let mut effects = on_killed(entity);
    entity.removed = true;
    effects.push(Effect::Discard);
    effects.push(game_event(entity, ENTITY_DIE));
    effects.extend(drop_item(entity, Cause::Nothing, entity_drops, None));
    effects
}

pub fn on_killed(entity: &Entity) -> Vec<Effect> {
    match entity.behavior {
        Behavior::Frame(_) => frame::on_killed(entity),
        _ => Vec::new(),
    }
}

fn movable(entity: &Entity) -> bool {
    match entity.behavior {
        Behavior::Frame(_) => frame::movable(entity),
        _ => true,
    }
}

pub fn drop_item(entity: &mut Entity, cause: Cause, entity_drops: bool, causer: Option<u128>) -> Vec<Effect> {
    match entity.behavior {
        Behavior::Frame(_) => frame::drop_item(entity, cause, entity_drops, causer),
        Behavior::Painting(_) => painting::drop_item(entity, matches!(cause, Cause::Player { infinite: true }), entity_drops),
        _ => Vec::new(),
    }
}

pub fn hurt(entity: &mut Entity, source: &DamageSource, rules: (bool, bool)) -> Option<Vec<Effect>> {
    match entity.behavior {
        Behavior::Frame(_) => frame::hurt(entity, source, rules),
        Behavior::Painting(_) => {
            let invulnerable = entity.invulnerable_to_base(source);
            attached_hurt(entity, source, invulnerable, rules)
        }
        _ => None,
    }
}

pub fn tick(entity: &mut Entity, world: &World, level: usize, store: &Entities, entity_drops: bool) -> Vec<Effect> {
    if below_world(entity, world, level) {
        return vec![Effect::Discard];
    }
    if !check_due(entity) || entity.removed || survives(entity, world, level, store) {
        return Vec::new();
    }
    let mut effects = vec![Effect::Discard];
    effects.extend(drop_item(entity, Cause::Nothing, entity_drops, None));
    effects
}

fn can_be_placed(entity: &Entity, world: &World, level: usize, store: &Entities) -> bool {
    let pop = match &entity.behavior {
        Behavior::Frame(frame) => frame::pop_box(frame),
        Behavior::Painting(painting) => painting::bounding_box(painting),
        _ => return false,
    };
    !hits_border(&world.levels[level].border, entity.body.position, &pop) && survives(entity, world, level, store)
}

fn survives(entity: &Entity, world: &World, level: usize, store: &Entities) -> bool {
    match entity.behavior {
        Behavior::Frame(_) => frame::survives(entity, world, level, store),
        Behavior::Painting(_) => painting::survives(entity, world, level, store),
        _ => true,
    }
}

pub fn hanging_mut(entity: &mut Entity) -> Option<&mut Hanging> {
    match &mut entity.behavior {
        Behavior::Frame(frame) => Some(&mut frame.hanging),
        Behavior::Painting(painting) => Some(&mut painting.hanging),
        _ => None,
    }
}

pub fn snap(entity: &mut Entity) {
    match entity.behavior {
        Behavior::Frame(_) => frame::snap(entity),
        Behavior::Painting(_) => painting::snap(entity),
        _ => {}
    }
}
