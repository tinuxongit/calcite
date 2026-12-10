use calcite_data::{Direction, GameEvent, ItemUseOnRule, entity_type_id, item_interaction};
use calcite_java::mth::{floor, wrap_degrees};
use calcite_physics::collide_all;
use calcite_protocol::play::UseItemOnRequest;
use calcite_items::ItemStack;
use calcite_random::RandomSource;

use super::Game;
use super::crystal_placing::END_CRYSTAL;
use super::entities::{cushion, hanging, minecart};
use super::entities::mob::armor_stand::ARMOR_STAND;
use super::entities::{Entity, create_entity};
use super::play::EntityPlan;
use super::sounds::SoundEvent;
use crate::messages::ConnectionId;
use crate::physics::{Aabb, Fluids, block_collisions, no_collision};
use crate::world::World;
use crate::world::dispensing::{Outcome, Source};
use crate::world::interaction::{PlaceContext, SOUND_SOURCE_BLOCKS};

const PLACE_SOUND: &str = "minecraft:entity.armor_stand.place";
const PLACE_VOLUME: f32 = 0.75;
const PLACE_PITCH: f32 = 0.8;
const ENTITY_PLACE: &str = "minecraft:entity_place";
const SNAP_DEGREES: f32 = 45.0;
const HALF_SNAP: f32 = 22.5;
const MAX_DROP: f64 = -2.0;
const MIN_DROP: f64 = -1.0;
const QUARTER_TURN: f32 = 90.0;

impl Game {
    pub(in crate::game) fn plan_placing(&self, level: usize, origin: ConnectionId, request: &UseItemOnRequest) -> EntityPlan {
        let hanging = self.plan_hanging(level, origin, request);
        if hanging.candidate.is_some() {
            return hanging;
        }
        let standing = self.plan_armor_stand(level, origin, request);
        if standing.candidate.is_some() {
            return standing;
        }
        let crystal = self.plan_crystal(level, origin, request);
        if crystal.candidate.is_some() {
            return crystal;
        }
        let cart = self.plan_minecart(level, origin, request);
        if cart.candidate.is_some() {
            return cart;
        }
        let cushion = self.plan_cushion(level, origin, request);
        if cushion.candidate.is_some() { cushion } else { hanging }
    }

    pub(in crate::game) fn place_entity(&mut self, level: usize, placer: ConnectionId, (entity, hatched_at): (Entity, Option<([i32; 3], ItemStack)>)) {
        if let Some((spawn_pos, egg)) = hatched_at {
            let Some(source) = self.player(placer).map(|player| player.vibration_source()) else {
                return;
            };
            self.place_hatched(level, super::spawn_eggs::Hatching { entity, spawn_pos, source, egg: Some(egg) });
            self.flush_signals(placer);
        } else if hanging::hanging(&entity).is_some() {
            self.hang(level, placer, entity);
        } else if minecart::state(&entity).is_some() {
            let rail = entity.body.position.map(floor);
            self.place_minecart(level, placer, rail, entity);
        } else if cushion::is_cushion(&entity) {
            self.place_cushion(level, placer, entity);
        } else if entity_type_id(END_CRYSTAL) == Some(entity.kind) {
            self.set_crystal(level, placer, entity);
        } else {
            self.stand_up(level, placer, entity);
        }
    }

    fn plan_armor_stand(&self, level: usize, origin: ConnectionId, request: &UseItemOnRequest) -> EntityPlan {
        let Some(player) = self.player(origin) else {
            return EntityPlan::default();
        };
        let held = player.held_in(request.hand);
        if held.is_empty() || item_interaction(held.item).use_on != ItemUseOnRule::ArmorStand || request.hit.direction == Direction::Down {
            return EntityPlan::default();
        }
        let world_level = &self.shared.world.levels[level];
        let Ok(context) = PlaceContext::new(world_level, request.hit, &held, player.looking(), player.shift_key_down()) else {
            return EntityPlan::default();
        };
        let pos = context.pos();
        let Some(kind) = entity_type_id(ARMOR_STAND) else {
            return EntityPlan::default();
        };
        let definition = &calcite_data::entity_types()[kind];
        let [x, y, z] = [f64::from(pos[0]) + 0.5, f64::from(pos[1]), f64::from(pos[2]) + 0.5];
        let area = Aabb::of_body([x, y, z], definition.width, definition.height);
        if !no_collision(&self.shared.world, level, area, Fluids::Pass) || self.occupied(level, &area) {
            return EntityPlan::default();
        }
        let Some(mut entity) = create_entity(kind, 0) else {
            return EntityPlan::default();
        };
        let raised = area.moved([0.0, 1.0, 0.0]);
        let y_offset = spawn_offset(&self.shared.world, level, pos, &raised, true);
        let yaw = (floor_float((wrap_degrees(player.rotation()[0] - 180.0) + HALF_SNAP) / SNAP_DEGREES) as f32) * SNAP_DEGREES;
        entity.body.position = [x, y + y_offset, z];
        entity.apply_stack_config(&held);
        entity.body.rotation = [yaw, 0.0];
        EntityPlan { on_walls_only: false, candidate: Some(entity), placed: None, hatched_at: None, blocked: false }
    }

    pub(in crate::game) fn dispense_armor_stand(&mut self, level: usize, source: Source, stack: &mut ItemStack) -> Outcome {
        let Some(mut entity) = entity_type_id(ARMOR_STAND).and_then(|kind| create_entity(kind, self.shared.next_entity_id())) else {
            return Outcome::Success;
        };
        self.shared.world.levels[level].random.next_float();
        let [x, y, z] = source.target();
        entity.body.position = [f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5];
        entity.body.rotation = [(hanging::horizontal_index(source.facing) & 3) as f32 * QUARTER_TURN, 0.0];
        entity.apply_stack_config(stack);
        let position = entity.body.position;
        self.add_with_uuid(level, entity);
        self.play_sound(level, &SoundEvent { name: PLACE_SOUND, source: SOUND_SOURCE_BLOCKS }, position, PLACE_VOLUME, PLACE_PITCH);
        stack.count -= 1;
        Outcome::Success
    }

    pub(super) fn occupied(&self, level: usize, area: &Aabb) -> bool {
        !self.entities[level].search(area).is_empty()
            || self.entities[level].limbs().any(|limb| limb.bounding_box().intersects(area))
            || self
                .in_game()
                .any(|(_, player)| player.level_index() == level && !player.is_spectator() && player.bounding_box(&self.shared).intersects(area))
    }

    fn stand_up(&mut self, level: usize, placer: ConnectionId, entity: Entity) {
        let random = &mut self.shared.world.levels[level].random;
        wrap_degrees(random.next_float() * 360.0);
        let position = entity.body.position;
        self.add_with_uuid(level, entity);
        self.play_sound(level, &SoundEvent { name: PLACE_SOUND, source: SOUND_SOURCE_BLOCKS }, position, PLACE_VOLUME, PLACE_PITCH);
        let source = self.player(placer).map(|player| player.vibration_source());
        let context = crate::world::game_events::Context::of(source, None);
        self.shared.world.levels[level].game_event(GameEvent::named(ENTITY_PLACE), position, context);
    }
}

fn floor_float(value: f32) -> i32 {
    floor(f64::from(value))
}

pub fn spawn_offset(world: &World, level: usize, pos: [i32; 3], entity_area: &Aabb, moved_up: bool) -> f64 {
    let block = if moved_up { Aabb::of_block(pos).expand_towards([0.0, -1.0, 0.0]) } else { Aabb::of_block(pos) };
    let shapes: Vec<_> = block_collisions(world, level, block, Fluids::Pass).map(|(_, shape)| shape).collect();
    1.0 + collide_all(1, entity_area, shapes.iter(), if moved_up { MAX_DROP } else { MIN_DROP })
}
