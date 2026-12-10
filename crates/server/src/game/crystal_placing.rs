use calcite_data::{GameEvent, ItemUseOnRule, entity_type_id, entry_id, item_interaction};
use calcite_protocol::play::UseItemOnRequest;

use super::Game;
use super::entities::{Entity, create_entity, hide_crystal_bottom};
use super::play::EntityPlan;
use crate::messages::ConnectionId;
use crate::physics::Aabb;
use crate::world::game_events::Context;
use crate::world::interaction::block_center;

pub const END_CRYSTAL: &str = "minecraft:end_crystal";
const BLOCKS: &str = "minecraft:block";
const BASES: [&str; 2] = ["minecraft:obsidian", "minecraft:bedrock"];
const ENTITY_PLACE: &str = "minecraft:entity_place";
const ROOM_HEIGHT: f64 = 2.0;

impl Game {
    pub(super) fn plan_crystal(&self, level: usize, origin: ConnectionId, request: &UseItemOnRequest) -> EntityPlan {
        let Some(player) = self.player(origin) else {
            return EntityPlan::default();
        };
        let held = player.held_in(request.hand);
        if held.is_empty() || item_interaction(held.item).use_on != ItemUseOnRule::EndCrystal {
            return EntityPlan::default();
        }
        let world_level = &self.shared.world.levels[level];
        let pos = request.hit.pos;
        let base = u32::from(world_level.block(pos).block().id());
        if !BASES.iter().any(|name| entry_id(BLOCKS, name) == Some(base)) {
            return EntityPlan::default();
        }
        let above = [pos[0], pos[1] + 1, pos[2]];
        if !world_level.block(above).is_air() {
            return EntityPlan::default();
        }
        let [x, y, z] = above.map(f64::from);
        if self.occupied(level, &Aabb::new([x, y, z], [x + 1.0, y + ROOM_HEIGHT, z + 1.0])) {
            return EntityPlan::default();
        }
        let Some(mut crystal) = entity_type_id(END_CRYSTAL).and_then(|kind| create_entity(kind, 0)) else {
            return EntityPlan::default();
        };
        crystal.body.position = [x + 0.5, y, z + 0.5];
        hide_crystal_bottom(&mut crystal);
        EntityPlan { on_walls_only: false, candidate: Some(crystal), placed: None, hatched_at: None, blocked: false }
    }

    pub(super) fn set_crystal(&mut self, level: usize, placer: ConnectionId, crystal: Entity) {
        let above = crystal.body.position.map(|axis| axis.floor() as i32);
        self.spawn_entity(level, crystal);
        let source = self.player(placer).map(|player| player.vibration_source());
        self.shared.world.levels[level].game_event(GameEvent::named(ENTITY_PLACE), block_center(above), Context::of(source, None));
        self.try_respawn_dragon(level);
    }
}
