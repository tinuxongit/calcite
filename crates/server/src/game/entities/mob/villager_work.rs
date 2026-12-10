use std::sync::LazyLock;

use calcite_ai::brain::mobs::villager::{FarmBlock, WorkerView};
use calcite_data::game_rule_ids::MOB_GRIEFING;
use calcite_data::{Block, BlockState, BonemealRule, item_interaction, professions, registry, tags, timelines};
use calcite_items::{EquipmentSlot, ItemStack, Patch};
use calcite_random::RandomSource;

use super::view::MobCtx;
use super::voice::{Voicing, base_pitch, sound_effect};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::world::World;
use crate::world::blocks::named;

const ITEMS: &str = "minecraft:item";
const PLANTABLE_SEEDS: &str = "minecraft:villager_plantable_seeds";
const BONE_MEAL: &str = "minecraft:bone_meal";
const FARMLAND: &str = "minecraft:farmland";
const CROP_PLANTED: &str = "minecraft:item.crop.plant";
const OVERWORLD_DAY: &str = "minecraft:overworld_day";
const AGE: &str = "age";
const BLOCKS: i32 = 4;
const NEUTRAL: i32 = 6;
const VOLUME: f32 = 1.0;
const AGE_INCREASE: (i32, i32) = (2, 5);
const THIRD: usize = 3;
const HALF_DAY: i64 = 12000;
const RESTOCK_INTERVAL: i64 = 2400;
const DAILY_RESTOCKS: i32 = 2;

static FARMLAND_BLOCK: LazyLock<Block> = LazyLock::new(|| named(FARMLAND));

fn item_named(name: &str) -> u32 {
    registry(ITEMS).and_then(|items| items.id_of(name)).expect("vanilla has the item") as u32
}

static BONE_MEAL_ITEM: LazyLock<u32> = LazyLock::new(|| item_named(BONE_MEAL));

fn crop_rule(state: BlockState) -> Option<BonemealRule> {
    let rule = state.block().bonemeal_rule();
    matches!(rule, BonemealRule::Crop | BonemealRule::CropThird | BonemealRule::CropOne).then_some(rule)
}

fn age(state: BlockState) -> usize {
    crate::world::interaction::value(state, AGE).and_then(|age| age.parse().ok()).unwrap_or(0)
}

fn plantable(stack: &ItemStack) -> bool {
    tags().get(ITEMS, PLANTABLE_SEEDS).is_some_and(|seeds| seeds.contains(&stack.item))
}

pub fn overworld_day(world: &World) -> i64 {
    let Some(timeline) = timelines().iter().find(|timeline| timeline.name == OVERWORLD_DAY) else {
        return 0;
    };
    let (Some(period), Some(clock)) = (timeline.period_ticks, world.clocks.id_of(timeline.clock)) else {
        return 0;
    };
    world.clocks.state(clock).total_ticks / i64::from(period)
}

impl MobCtx<'_> {
    fn villager_inventory(&mut self) -> Option<&mut super::simple_container::SimpleContainer> {
        self.villager.as_deref_mut().map(|villager| &mut villager.inventory)
    }
}

impl WorkerView for MobCtx<'_> {
    fn mob_griefing(&self) -> bool {
        self.me.world.rules.boolean(MOB_GRIEFING)
    }

    fn tick_count(&self) -> i32 {
        self.tick_count
    }

    fn farm_block(&self, [x, y, z]: [i32; 3]) -> FarmBlock {
        let state = self.me.world.block_state(self.me.level, [x, y, z]);
        if crop_rule(state).is_some() {
            return if age(state) >= state.block().crop_max_age() { FarmBlock::RipeCrop } else { FarmBlock::GrowingCrop };
        }
        if state.is_air() {
            let below = self.me.world.block_state(self.me.level, [x, y - 1, z]);
            return FarmBlock::Air { farmland_below: below.block() == *FARMLAND_BLOCK };
        }
        FarmBlock::Other
    }

    fn destroy_block(&mut self, pos: [i32; 3]) {
        self.effects.push(Effect::DestroyBlock(pos));
    }

    fn has_farm_seeds(&self) -> bool {
        self.villager.as_ref().is_some_and(|villager| villager.inventory.stacks().flatten().any(plantable))
    }

    fn plant_seed(&mut self, [x, y, z]: [i32; 3]) {
        let Some(inventory) = self.villager_inventory() else {
            return;
        };
        for slot in 0..inventory.size() {
            let Some(stack) = inventory.get(slot) else {
                continue;
            };
            let block = item_interaction(stack.item).block;
            if !plantable(stack) || block < 0 {
                continue;
            }
            let Some(place) = Block::from_id(block as u16).map(Block::default_state) else {
                continue;
            };
            inventory.remove(slot, 1);
            self.effects.push(Effect::PlaceBlock([x, y, z], place));
            let sound = Footstep { sound: super::voice::sound_id(CROP_PLANTED).into(), volume: VOLUME, pitch: VOLUME, position: [f64::from(x), f64::from(y), f64::from(z)] };
            self.effects.push(Effect::Sound(sound, BLOCKS));
            return;
        }
    }

    fn bone_meal_count(&self) -> i32 {
        self.villager.as_ref().map_or(0, |villager| villager.inventory.count_of(*BONE_MEAL_ITEM))
    }

    fn hold_bone_meal(&mut self, holding: bool) {
        let stack = holding.then(|| ItemStack::new(*BONE_MEAL_ITEM, 1, Patch::default()));
        self.effects.push(Effect::Wield(EquipmentSlot::MainHand, stack));
    }

    fn bone_meal_crop(&mut self, pos: [i32; 3]) -> bool {
        let state = self.me.world.block_state(self.me.level, pos);
        let Some(rule) = crop_rule(state) else {
            return false;
        };
        let Some(inventory) = self.villager_inventory() else {
            return false;
        };
        let Some(slot) = (0..inventory.size()).find(|&slot| inventory.get(slot).is_some_and(|stack| stack.item == *BONE_MEAL_ITEM)) else {
            return false;
        };
        let max = state.block().crop_max_age();
        if age(state) >= max {
            return false;
        }
        let increase = match rule {
            BonemealRule::CropOne => 1,
            BonemealRule::CropThird => self.level_random.next_int_between_inclusive(AGE_INCREASE.0, AGE_INCREASE.1) as usize / THIRD,
            _ => self.level_random.next_int_between_inclusive(AGE_INCREASE.0, AGE_INCREASE.1) as usize,
        };
        if let Some(grown) = state.block().crop_age_state((age(state) + increase).min(max)) {
            self.effects.push(Effect::SetBlock(pos, grown, crate::world::blocks::UPDATE_CLIENTS));
        }
        if let Some(inventory) = self.villager_inventory() {
            inventory.remove(slot, 1);
        }
        true
    }

    fn level_event(&mut self, event: i32, pos: [i32; 3], data: i32) {
        self.effects.push(Effect::LevelEvent(event, pos, data));
    }

    fn play_work_sound(&mut self) {
        let profession = self.villager_data().profession;
        let Some(sound) = professions()[profession as usize].work_sound else {
            return;
        };
        let voicing = Voicing { volume: VOLUME, baby: self.baby, pitch: base_pitch(self.baby), source: NEUTRAL, pitch_scale: 1.0 };
        if let Some(effect) = sound_effect(self.data, self.random, self.me.body.position, sound, &voicing) {
            self.effects.push(effect);
        }
    }

    fn should_restock(&mut self) -> bool {
        let game_time = self.me.world.levels[self.me.level].game_time();
        let day = overworld_day(self.me.world);
        let Some(villager) = self.villager.as_deref_mut() else {
            return false;
        };
        let mut new_day = game_time > villager.last_restock + HALF_DAY;
        new_day |= villager.last_restock_check_day > 0 && day > villager.last_restock_check_day;
        villager.last_restock_check_day = day;
        if new_day {
            villager.last_restock = game_time;
            let missed = DAILY_RESTOCKS - villager.restocks_today;
            self.ensure_offers();
            let Some(villager) = self.villager.as_deref_mut() else {
                return false;
            };
            match villager.offers {
                Some(_) => villager.catch_up_demand(missed),
                None => self.effects.push(Effect::CatchUpDemand(missed)),
            }
            self.effects.extend(villager.reprice(None, true));
            villager.restocks_today = 0;
        }
        let Some(villager) = self.villager.as_deref() else {
            return false;
        };
        let allowed = villager.restocks_today == 0 || villager.restocks_today < DAILY_RESTOCKS && game_time > villager.last_restock + RESTOCK_INTERVAL;
        if !allowed {
            return false;
        }
        self.ensure_offers();
        self.villager.as_deref().is_some_and(super::villager::Villager::needs_restock)
    }

    fn restock(&mut self) {
        let game_time = self.me.world.levels[self.me.level].game_time();
        if let Some(villager) = self.villager.as_deref_mut() {
            villager.restock(game_time);
            self.effects.extend(villager.reprice(None, false));
        }
    }

    fn compost_at_job_site(&mut self) {
        self.strike(Effect::CompostAtJobSite);
    }
}

const WHEAT: &str = "minecraft:wheat";
const BREAD: &str = "minecraft:bread";
const MAX_BREAD: i32 = 36;
const BREAD_PER_SESSION: i32 = 3;
const WHEAT_PER_BREAD: i32 = 3;
const BREAD_DROP_HEIGHT: f64 = 0.5;

pub fn make_bread(villager: &mut super::villager::Villager, position: [f64; 3], effects: &mut Vec<Effect>) {
    let inventory = &mut villager.inventory;
    if inventory.count_of(item_named(BREAD)) > MAX_BREAD {
        return;
    }
    let bread = BREAD_PER_SESSION.min(inventory.count_of(item_named(WHEAT)) / WHEAT_PER_BREAD);
    if bread == 0 {
        return;
    }
    inventory.remove_item_type(item_named(WHEAT), bread * WHEAT_PER_BREAD);
    if let Some(left) = inventory.add(&ItemStack::new(item_named(BREAD), bread, Patch::default())) {
        let [x, y, z] = position;
        effects.push(Effect::DropAt(left, [x, y + BREAD_DROP_HEIGHT, z]));
    }
}
