use calcite_ai::brain::behaviors::ShoreView;
use calcite_ai::brain::mobs::frog::{FrogSound, FrogView, update_activity};
use calcite_data::entity_is;
use calcite_data::entity_data_ids::{ABSTRACT_CUBE_MOB_ID_SIZE, FROG_DATA_TONGUE_TARGET_ID};
use calcite_pathfinding::{NodeEvaluator, PathType};
use calcite_physics::{CollisionContext, FluidState, SupportType, collision_shape};
use calcite_worldgen::feature::LevelReader;
use calcite_protocol::play::EntityValue;

use super::frog::tongue_value;
use super::hurt::in_entity_tag;
use super::view::MobCtx;
use crate::game::entities::data::POSE;
use crate::game::entities::tick::Effect;
use crate::physics::LevelView;
use crate::world::interaction::SOUND_SOURCE_BLOCKS;
use calcite_data::Direction;

const FROG_FOOD: &str = "minecraft:frog_food";
const CUBE_MOB: &str = "AbstractCubeMob";
const EDIBLE_CUBE_SIZE: i32 = 1;
const TOP_FACE: f64 = 0.999_999_9;
const LOUD: f32 = 2.0;
const PITCH: f32 = 1.0;
const LIQUID_WATER: &str = "minecraft:water";
const LIQUID_LAVA: &str = "minecraft:lava";

impl MobCtx<'_> {
    pub fn current_pose(&self) -> i32 {
        let synched = self.synched.iter().rev().find(|(slot, _)| *slot == POSE);
        match synched {
            Some((_, EntityValue::Pose(pose))) => *pose,
            _ => self.data.pose(),
        }
    }

    fn block_at(&self, block: [i32; 3]) -> calcite_data::BlockState {
        self.me.world.block_state(self.me.level, block)
    }

    fn shape_of(&self, state_of: [i32; 3], at: [i32; 3], context: &CollisionContext) -> calcite_physics::VoxelShape {
        let view = LevelView { world: self.me.world, level: self.me.level };
        collision_shape(self.block_at(state_of), &view, at, context)
    }
}

impl ShoreView for MobCtx<'_> {
    fn fluid_in_tag(&self, block: [i32; 3], tag: &str) -> bool {
        FluidState::of(self.block_at(block)).is_in(tag)
    }

    fn fluid_source_in_tag(&self, block: [i32; 3], tag: &str) -> bool {
        FluidState::of(self.block_at(block)).is_source_of(tag)
    }

    fn block_in_tag(&self, block: [i32; 3], tag: &str) -> bool {
        self.block_at(block).is_in_tag(tag)
    }

    fn fluid_empty(&self, block: [i32; 3]) -> bool {
        FluidState::of(self.block_at(block)).is_empty()
    }

    fn collision_empty(&self, state_of: [i32; 3], at: [i32; 3]) -> bool {
        let context = self.collision_context();
        self.shape_of(state_of, at, &context).is_empty()
    }

    fn top_face_empty(&self, block: [i32; 3]) -> bool {
        let shape = self.shape_of(block, block, &CollisionContext::empty());
        shape.is_empty() || shape.max(1) <= TOP_FACE
    }

    fn face_sturdy_up(&self, block: [i32; 3]) -> bool {
        self.me.world.levels[self.me.level].face_sturdy(self.block_at(block), block, Direction::Up, SupportType::Full)
    }

    fn is_air(&self, block: [i32; 3]) -> bool {
        self.block_at(block).is_air()
    }

    fn liquid_block(&self, block: [i32; 3]) -> bool {
        let name = self.block_at(block).block().name();
        name == LIQUID_WATER || name == LIQUID_LAVA
    }

    fn lay_frogspawn(&mut self, block: [i32; 3]) {
        self.effects.push(Effect::LaySpawn(block));
        self.entity_sound_in("minecraft:entity.frog.lay_spawn", SOUND_SOURCE_BLOCKS, 1.0, PITCH);
    }
}

impl FrogView for MobCtx<'_> {
    fn pose(&self) -> i32 {
        self.current_pose()
    }

    fn set_pose(&mut self, pose: i32) {
        self.synched.push((POSE, EntityValue::Pose(pose)));
    }

    fn set_tongue_target(&mut self, target: Option<i32>) {
        self.me.keeps_x_rot = target.is_some();
        self.synched.push((FROG_DATA_TONGUE_TARGET_ID, tongue_value(target)));
    }

    fn can_eat(&self, target: i32) -> bool {
        let Some(entity) = self.store.get(target) else {
            return false;
        };
        if entity_is(entity.kind, CUBE_MOB) && entity.data.int(ABSTRACT_CUBE_MOB_ID_SIZE) != EDIBLE_CUBE_SIZE {
            return false;
        }
        in_entity_tag(entity.kind, FROG_FOOD)
    }

    fn tongue_path_distance(&mut self, target: i32) -> Option<f32> {
        let living = calcite_ai::brain::Seer::living(self, target)?;
        let block = living.glimpse.position.map(|axis| axis.floor() as i32);
        let created = self.navigate(|path, view, cache, walker| path.create_path_to_entity(view, Some(cache), walker, block, 0));
        created.map(|path| path.dist_to_target())
    }

    fn uuid_of(&self, id: i32) -> Option<u128> {
        self.store.get(id).map(|entity| entity.uuid)
    }

    fn play_frog_sound(&mut self, sound: FrogSound) {
        let name = match sound {
            FrogSound::Tongue => "minecraft:entity.frog.tongue",
            FrogSound::Eat => "minecraft:entity.frog.eat",
        };
        self.entity_sound(name, LOUD, PITCH);
    }

    fn pull(&mut self, target: i32, delta: [f64; 3]) {
        self.effects.push(Effect::Pull(target, delta));
    }

    fn eat(&mut self) {
        let Some(target) = self.tongue() else {
            return;
        };
        let attack = self.melee_attack(target);
        self.strike(Effect::Devour(Box::new(attack)));
    }

    fn trapdoor_path(&mut self, block: [i32; 3]) -> bool {
        self.navigate_own(|_, view, cache, walker| NodeEvaluator::static_path_type(view, Some(cache), walker, block) == PathType::DropDown)
    }
}

impl MobCtx<'_> {
    fn tongue(&self) -> Option<i32> {
        let synched = self.synched.iter().rev().find(|(slot, _)| *slot == FROG_DATA_TONGUE_TARGET_ID);
        let value = synched.map_or_else(|| self.data.get(FROG_DATA_TONGUE_TARGET_ID).clone(), |(_, value)| value.clone());
        let EntityValue::Id(_, id) = value else {
            return None;
        };
        (id != 0).then_some(id - 1).filter(|&id| self.store.get(id).is_some())
    }
}

pub fn after_brain(ctx: &mut MobCtx<'_>) {
    update_activity(ctx);
}
