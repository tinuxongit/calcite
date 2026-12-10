use calcite_loot::loot_table;
use calcite_items::{ItemStack, Patch};
use calcite_loot::EntityParams;
use calcite_random::RandomSource;

use super::drop::spawnable;
use super::mob::{self, Shearing, Shorn};
use crate::game::Game;
use crate::world::blocks::UPDATE_ALL;
use crate::world::game_events::{BLOCK_PLACE, Context};
use crate::world::interaction::with;
use calcite_data::Block;

const BLOCKS: i32 = 4;
const TURTLE_EGG: &str = "minecraft:turtle_egg";
const FROGSPAWN: &str = "minecraft:frogspawn";
const EGGS: &str = "eggs";
use crate::game::block_drops::{PICKUP_DELAY, item_entity};

const NO_PICKUP_DELAY: i32 = 0;
const LIFT: f64 = 1.0;
const SPREAD: f32 = 0.1;
const HOP: f32 = 0.05;

impl Game {
    fn roll_produce(&mut self, level: usize, id: i32, table: &str, tool: &ItemStack) -> Option<([f64; 3], Vec<ItemStack>)> {
        let entity = self.entities[level].get(id)?;
        let table = loot_table(table)?;
        let origin = entity.body.position;
        let mut this = mob::loot_facts(entity, &self.shared.world.levels[level]);
        self.complete_own_facts(level, id, &mut this);
        let params = EntityParams { this, ..EntityParams::default() };
        Some((origin, crate::uncaught::uncaught(self.roll_entity_table(level, &table, 0, origin, Some(tool), &params))))
    }

    pub(super) fn shear(&mut self, level: usize, id: i32, shearing: &Shearing) {
        let Some(([x, y, z], drops)) = self.roll_produce(level, id, shearing.table, &shearing.tool) else {
            return;
        };
        for drop in drops {
            match shearing.shorn {
                Shorn::Dropped(offset) => self.spawn_at_location(level, drop, [x, y + offset, z]),
                Shorn::Atop(height) => {
                    for _ in 0..drop.count {
                        self.drop_shorn(level, drop.copy_with_count(1), [x, y + height, z]);
                    }
                }
                Shorn::Lifted => {
                    for _ in 0..drop.count {
                        self.lift_shorn(level, id, drop.copy_with_count(1), [x, y + LIFT, z]);
                    }
                }
            }
        }
        if let Some(entity) = self.entities[level].get_mut(id) {
            mob::mark_sheared(entity);
        }
    }

    fn drop_shorn(&mut self, level: usize, stack: ItemStack, at: [f64; 3]) {
        if let Some(item) = item_entity(&self.shared, at, None, stack, NO_PICKUP_DELAY) {
            self.spawn_entity(level, item);
        }
    }

    fn lift_shorn(&mut self, level: usize, id: i32, single: ItemStack, at: [f64; 3]) {
        if !spawnable(&single) {
            return;
        }
        let Some(item) = item_entity(&self.shared, at, None, single, PICKUP_DELAY) else {
            return;
        };
        let item_id = item.id;
        self.spawn_entity(level, item);
        let Some(sheep) = self.entities[level].get_mut(id) else {
            return;
        };
        let random = &mut sheep.random;
        let dx = (random.next_float() - random.next_float()) * SPREAD;
        let dy = random.next_float() * HOP;
        let dz = (random.next_float() - random.next_float()) * SPREAD;
        if let Some(item) = self.entities[level].get_mut(item_id) {
            let [x, y, z] = item.body.delta;
            item.body.delta = [x + f64::from(dx), y + f64::from(dy), z + f64::from(dz)];
        }
    }

    pub(super) fn lay(&mut self, level: usize, id: i32) {
        let empty = ItemStack::new(0, 0, Patch::default());
        let Some((origin, drops)) = self.roll_produce(level, id, mob::LAY_TABLE, &empty) else {
            return;
        };
        let laid = !drops.is_empty();
        for stack in drops {
            self.spawn_at_location(level, stack, origin);
        }
        let Some(mut entity) = self.entities[level].take(id) else {
            return;
        };
        let effects = mob::laid(&mut entity, laid);
        let position = entity.body.position;
        self.entities[level].restore(entity);
        self.apply_entity_effects(level, id, position, effects);
    }

    pub(super) fn lay_turtle_egg(&mut self, level: usize, id: i32, laid: &mob::LaidEgg) {
        if let Some(sound) = &laid.sound {
            self.play_footstep(level, sound, BLOCKS, None);
        }
        let egg = Block::from_name(TURTLE_EGG).expect("turtle eggs are vanilla blocks").default_state();
        let state = with(egg, EGGS, &laid.eggs.to_string());
        let source = self.entities[level].get(id).map(super::vibration_source);
        let world = &mut self.shared.world.levels[level];
        world.set_block(laid.egg, state, UPDATE_ALL);
        world.block_game_event(BLOCK_PLACE, laid.egg, Context::of(source, Some(state)));
        self.send_level_events(level);
    }

    pub(in crate::game) fn destroy_block_by_mob(&mut self, level: usize, id: i32, block: [i32; 3]) {
        let Some(source) = self.entities[level].get(id).map(super::vibration_source) else {
            return;
        };
        let facts = self.loot_facts(crate::game::commands::Target::Entity(level, id)).map(|this| EntityParams { this, ..EntityParams::default() });
        self.shared.world.levels[level].destroy_block_by(block, source, facts.as_ref());
        self.send_level_events(level);
    }

    pub(super) fn wield(&mut self, level: usize, id: i32, slot: calcite_items::EquipmentSlot, stack: Option<calcite_items::ItemStack>) {
        let mut effects = Vec::new();
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        super::mob::set_item_slot(entity, slot, stack, &mut effects);
        let position = entity.body.position;
        self.apply_entity_effects(level, id, position, effects);
    }

    pub(super) fn compost_at_job_site(&mut self, level: usize, id: i32) {
        let mut effects = Vec::new();
        let Some(mut user) = self.entities[level].get(id).map(|entity| mob::loot_facts(entity, &self.shared.world.levels[level])) else {
            return;
        };
        self.complete_own_facts(level, id, &mut user);
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        let source = super::vibration_source(entity);
        let position = entity.body.position;
        let job_site = super::mob::state(entity)
            .and_then(|mob| mob.thinker.as_deref())
            .and_then(|thinker| thinker.mind.memories.get(calcite_ai::brain::keys::JOB_SITE).map(|site| site.pos));
        let Some(job_site) = job_site else {
            return;
        };
        if self.shared.world.levels[level].block(job_site).block() != crate::world::blocks::named("minecraft:composter") {
            return;
        }
        let Some(villager) = super::mob::villager_of_mut(entity) else {
            return;
        };
        super::mob::make_bread(villager, position, &mut effects);
        self.apply_entity_effects(level, id, position, effects);
        let Some(villager) = self.entities[level].get_mut(id).and_then(super::mob::villager_of_mut) else {
            return;
        };
        self.shared.world.levels[level].villager_compost(job_site, villager.inventory.slots_mut(), Some(source), &user);
        self.send_level_events(level);
    }

    pub(super) fn place_block_by_mob(&mut self, level: usize, id: i32, block: [i32; 3], state: calcite_data::BlockState) {
        let source = self.entities[level].get(id).map(super::vibration_source);
        let world = &mut self.shared.world.levels[level];
        world.set_block(block, state, UPDATE_ALL);
        world.block_game_event(BLOCK_PLACE, block, Context::of(source, Some(state)));
        self.send_level_events(level);
    }

    pub(super) fn lay_frogspawn(&mut self, level: usize, id: i32, block: [i32; 3]) {
        let spawn = Block::from_name(FROGSPAWN).expect("frogspawn is a vanilla block").default_state();
        let source = self.entities[level].get(id).map(super::vibration_source);
        let world = &mut self.shared.world.levels[level];
        world.set_block(block, spawn, UPDATE_ALL);
        world.block_game_event(BLOCK_PLACE, block, Context::of(source, Some(spawn)));
        self.send_level_events(level);
    }

    pub(super) fn throw_gift(&mut self, level: usize, id: i32, table: &str, target: [f64; 3]) {
        let empty = ItemStack::new(0, 0, Patch::default());
        let Some((_, gifts)) = self.roll_produce(level, id, table, &empty) else {
            return;
        };
        self.throw_gifts(level, id, gifts, target);
    }

    pub(super) fn barter(&mut self, level: usize, id: i32, target: [f64; 3]) {
        let empty = ItemStack::new(0, 0, Patch::default());
        let Some((_, gifts)) = self.roll_produce(level, id, mob::nether::BARTERING_TABLE, &empty) else {
            return;
        };
        if gifts.is_empty() {
            return;
        }
        self.think_now(level, id, mob::nether::piglin_swing_off_hand);
        self.throw_gifts(level, id, gifts, target);
    }

    fn throw_gifts(&mut self, level: usize, id: i32, gifts: Vec<ItemStack>, target: [f64; 3]) {
        let Some(entity) = self.entities[level].get(id) else {
            return;
        };
        let (position, eye_height, uuid) = (entity.body.position, f64::from(entity.size().eye_height), entity.uuid);
        for stack in gifts {
            self.throw_item(level, mob::thrown_from(position, eye_height, stack, target, uuid));
        }
    }

    pub(super) fn villager_gossip(&mut self, level: usize, id: i32, other: i32, time: i64, learned: bool) {
        const GOSSIP_GOLEM_VILLAGERS: i32 = 5;
        if let Some(villager) = self.entities[level].get_mut(other).and_then(mob::villager_of_mut) {
            villager.last_gossip_time = time;
        }
        self.spawn_golem_if_needed(level, id, GOSSIP_GOLEM_VILLAGERS);
        if learned {
            self.reprice_villager(level, id, None);
        }
    }

    pub(super) fn tell_witnesses(&mut self, level: usize, witnessed: &mob::Witnessed) {
        const SIGHT_RANGE: f64 = 128.0;
        const MIN_VISIBILITY_DISTANCE: f64 = 2.0;
        let range = self.shared.world.sensor_range.get();
        for candidate in &witnessed.candidates {
            let id = candidate.id;
            let Some(entity) = self.entities[level].get(id).filter(|entity| mob::villager_of(entity).is_some()) else {
                continue;
            };
            let sees = candidate.tested.unwrap_or_else(|| {
                let glimpse = mob::entity_glimpse(entity);
                let visibility = mob::state(entity).map_or(1.0, |state| mob::visibility_percent(entity, state, Some(witnessed.kind)));
                let limit = (range * visibility).max(MIN_VISIBILITY_DISTANCE);
                let apart = |from: [f64; 3], to: [f64; 3]| (0..3).map(|axis| (to[axis] - from[axis]).powi(2)).sum::<f64>();
                if !glimpse.alive || (range > 0.0 && apart(witnessed.position, glimpse.position) > limit * limit) {
                    return false;
                }
                candidate.sighted.unwrap_or_else(|| {
                    let eye = [glimpse.position[0], glimpse.eye_y, glimpse.position[2]];
                    let clip = self.shared.world.levels[level].clip_with(witnessed.eye, eye, calcite_physics::ClipBlock::Collider, crate::world::clip::ClipFluid::None);
                    apart(witnessed.eye, eye).sqrt() <= SIGHT_RANGE && clip.miss
                })
            });
            if sees && let Some(entity) = self.entities[level].get_mut(id) {
                mob::learn_murder(entity, witnessed.murderer);
                self.reprice_villager(level, id, Some(witnessed.murderer));
            }
        }
    }

    pub(super) fn drop_gift(&mut self, level: usize, id: i32, table: &str) {
        if !self.shared.world.rules.boolean(calcite_data::game_rule_ids::MOB_DROPS) {
            return;
        }
        let empty = ItemStack::new(0, 0, Patch::default());
        let Some((origin, drops)) = self.roll_produce(level, id, table, &empty) else {
            return;
        };
        for stack in drops {
            self.spawn_at_location(level, stack, origin);
        }
    }

    pub(super) fn drop_morning_gift(&mut self, level: usize, id: i32, at: [f64; 3]) {
        let empty = ItemStack::new(0, 0, Patch::default());
        let Some((_, drops)) = self.roll_produce(level, id, mob::MORNING_GIFT_TABLE, &empty) else {
            return;
        };
        for stack in drops {
            self.spawn_loose(level, stack, at);
        }
    }

    pub(super) fn brush_off(&mut self, level: usize, id: i32, tool: &ItemStack, brusher: Option<u128>) {
        let interacting_entity = brusher.and_then(|brusher| self.player_by_profile(brusher)).and_then(|connection| self.loot_facts(crate::game::commands::Target::Player(connection)));
        let (Some(entity), Some(table)) = (self.entities[level].get(id), loot_table(mob::BRUSH_TABLE)) else {
            return;
        };
        let origin = entity.body.position;
        let mut target = mob::loot_facts(entity, &self.shared.world.levels[level]);
        self.complete_own_facts(level, id, &mut target);
        let params = EntityParams { this_absent: true, target_entity: Some(target), interacting_entity, ..EntityParams::default() };
        for stack in crate::uncaught::uncaught(self.roll_entity_table(level, &table, 0, origin, Some(tool), &params)) {
            self.spawn_at_location(level, stack, origin);
        }
    }

    pub(super) fn remember_for(&mut self, level: usize, remembered: &mob::Remembered) {
        let Some(entity) = self.entities[level].get_mut(remembered.other) else {
            return;
        };
        let super::Behavior::Mob(mob) = &mut entity.behavior else {
            return;
        };
        let Some(thinker) = mob.thinker.as_deref_mut() else {
            return;
        };
        let memories = &mut thinker.mind.memories;
        match remembered.value.clone() {
            Some(value) => memories.restore(calcite_ai::brain::PackedMemory { kind: remembered.kind, value, time_to_live: remembered.time_to_live }),
            None => memories.erase(remembered.kind),
        }
    }
}
