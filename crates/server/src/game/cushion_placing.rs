use calcite_ai::brain::vec::normalize;
use calcite_data::{Direction, GameEvent, ItemUseOnRule, entity_type_id, item_interaction};
use calcite_protocol::play::{BlockHit, UseItemOnRequest};
use calcite_random::RandomSource;

use super::Game;
use super::entities::cushion::{self, CUSHION};
use super::entities::{Effect, Entity, create_entity};
use super::play::EntityPlan;
use super::sounds::SoundEvent;
use crate::messages::ConnectionId;
use crate::physics::Aabb;
use crate::world::game_events::Context;
use crate::world::interaction::{PlaceContext, SOUND_SOURCE_BLOCKS};

const PLACE_SOUND: &str = "minecraft:entity.cushion.place";
const PLACE_VOLUME: f32 = 0.75;
const PLACE_PITCH: f32 = 0.8;
const ENTITY_PLACE: &str = "minecraft:entity_place";
const COLLISION_SHAPED: &str = "minecraft:cushion_uses_collision_shape";
const RAY_EPSILON: f64 = 0.001;
const QUARTER_TURN: f32 = 90.0;

impl Game {
    pub(super) fn plan_cushion(&self, level: usize, origin: ConnectionId, request: &UseItemOnRequest) -> EntityPlan {
        let Some(player) = self.player(origin) else {
            return EntityPlan::default();
        };
        let held = player.held_in(request.hand);
        if held.is_empty() || item_interaction(held.item).use_on != ItemUseOnRule::Cushion {
            return EntityPlan::default();
        }
        let world_level = &self.shared.world.levels[level];
        let hit = self.collision_hit(level, player.eye_position(&self.shared, true), request.hit);
        if hit.direction != Direction::Up {
            return EntityPlan::default();
        }
        let Ok(context) = PlaceContext::new(world_level, hit, &held, player.looking(), player.shift_key_down()) else {
            return EntityPlan::default();
        };
        let pos = context.pos();
        let click_y = f64::from(hit.pos[1]) + f64::from(hit.cursor[1]);
        let center = [f64::from(pos[0]) + 0.5, click_y, f64::from(pos[2]) + 0.5];
        let Some(kind) = entity_type_id(CUSHION) else {
            return EntityPlan::default();
        };
        let definition = &calcite_data::entity_types()[kind];
        let area = Aabb::of_body(center, definition.width, definition.height);
        if !cushion::placeable_at(&self.shared.world, level, &area) || self.cushion_within(level, &area) {
            return EntityPlan::default();
        }
        let Some(mut entity) = create_entity(kind, 0) else {
            return EntityPlan::default();
        };
        entity.apply_stack_config(&held);
        entity.body.position = center;
        entity.body.rotation = [facing_yaw(player.rotation()[0]), 0.0];
        cushion::snap(&mut entity);
        EntityPlan { on_walls_only: false, candidate: Some(entity), placed: None, hatched_at: None, blocked: false }
    }

    fn collision_hit(&self, level: usize, eye: [f64; 3], hit: BlockHit) -> BlockHit {
        let world_level = &self.shared.world.levels[level];
        let state = world_level.block(hit.pos);
        if !state.is_in_tag(COLLISION_SHAPED) {
            return hit;
        }
        let click = [0, 1, 2].map(|axis| f64::from(hit.pos[axis]) + f64::from(hit.cursor[axis]));
        let ray = [0, 1, 2].map(|axis| click[axis] - eye[axis]);
        let direction = normalize(ray);
        let to = [0, 1, 2].map(|axis| click[axis] + direction[axis] * RAY_EPSILON);
        let shape = calcite_physics::collision_shape(state, world_level, hit.pos, &calcite_physics::CollisionContext::empty());
        let Some(clipped) = shape.clip(eye, to, hit.pos) else {
            return hit;
        };
        let cursor = [0, 1, 2].map(|axis| (clipped.location[axis] - f64::from(clipped.pos[axis])) as f32);
        BlockHit { pos: clipped.pos, direction: clipped.direction, cursor, inside: clipped.inside, world_border: false }
    }

    fn cushion_within(&self, level: usize, area: &Aabb) -> bool {
        let store = &self.entities[level];
        store.search(area).into_iter().any(|id| store.get(id).is_some_and(|entity| cushion::is_cushion(entity) && entity.bounding_box().intersects(area)))
    }

    pub(super) fn place_cushion(&mut self, level: usize, placer: ConnectionId, entity: Entity) {
        self.shared.world.levels[level].random.next_float();
        let (id, position, silent) = (entity.id, entity.body.position, entity.silent());
        self.spawn_entity(level, entity);
        let entity_drops = self.shared.world.rules.boolean(calcite_data::game_rule_ids::ENTITY_DROPS);
        let burnt = self.entities[level].get_mut(id).filter(|entity| cushion::in_fire(entity, &self.shared.world, level));
        if let Some(entity) = burnt {
            let effects: Vec<Effect> = cushion::hurt(entity, &crate::game::play::DamageSource::of(calcite_data::damage_type_ids::IN_FIRE.get()), (entity_drops, true)).unwrap_or_default();
            self.apply_entity_effects(level, id, position, effects);
        }
        if !silent {
            self.play_sound(level, &SoundEvent { name: PLACE_SOUND, source: SOUND_SOURCE_BLOCKS }, position, PLACE_VOLUME, PLACE_PITCH);
        }
        let source = self.player(placer).map(|player| player.vibration_source());
        self.shared.world.levels[level].game_event(GameEvent::named(ENTITY_PLACE), position, Context::of(source, None));
    }
}

fn facing_yaw(yaw: f32) -> f32 {
    let quarter = ((f64::from(yaw) / f64::from(QUARTER_TURN) + 0.5).floor() as i32).rem_euclid(4);
    quarter as f32 * QUARTER_TURN
}
