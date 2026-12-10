use calcite_data::BlockState;

use crate::blocks::collision_shape;
use crate::fluid::FluidState;
use crate::getter::BlockGetter;
use crate::shape::VoxelShape;
use crate::tables::{SHAPES, STRIDER_LIQUID};
use crate::tuning::tuning;

const ABOVE_TOLERANCE: f32 = 1.0e-5;

#[derive(Clone)]
pub struct CollidingEntity {
    pub fall_distance: f64,
    pub falling_block: bool,
    pub walks_on_powder_snow: bool,
    pub living: bool,
    pub stands_on_lava: bool,
    pub liquid_shape: VoxelShape,
    pub player: bool,
}

impl CollidingEntity {
    pub fn new() -> CollidingEntity {
        CollidingEntity {
            fall_distance: 0.0,
            falling_block: false,
            walks_on_powder_snow: false,
            living: false,
            stands_on_lava: false,
            liquid_shape: VoxelShape::empty(),
            player: false,
        }
    }
}

impl Default for CollidingEntity {
    fn default() -> CollidingEntity {
        CollidingEntity::new()
    }
}

#[derive(Clone)]
pub struct EntityContext {
    pub descending: bool,
    pub placement: bool,
    pub bottom: f64,
    pub held_item: Option<u32>,
    pub always_collide_with_fluid: bool,
    pub entity: Option<CollidingEntity>,
    pub ignored: [Option<[i32; 3]>; 2],
}

#[derive(Clone)]
pub enum CollisionContext {
    Empty { fluids: bool },
    Entity(EntityContext),
    Position { y: f64 },
}

impl CollisionContext {
    pub fn empty() -> CollisionContext {
        CollisionContext::Empty { fluids: false }
    }

    pub fn empty_with_fluid_collisions() -> CollisionContext {
        CollisionContext::Empty { fluids: true }
    }

    pub fn position(y: f64) -> CollisionContext {
        CollisionContext::Position { y }
    }

    pub fn of(entity: CollidingEntity, descending: bool, bottom: f64, held_item: Option<u32>) -> CollisionContext {
        CollisionContext::Entity(EntityContext {
            descending,
            placement: false,
            bottom,
            held_item,
            always_collide_with_fluid: false,
            entity: Some(entity),
            ignored: [None; 2],
        })
    }

    pub fn placement_without_entity() -> CollisionContext {
        CollisionContext::Entity(EntityContext {
            descending: false,
            placement: true,
            bottom: -f64::MAX,
            held_item: None,
            always_collide_with_fluid: false,
            entity: None,
            ignored: [None; 2],
        })
    }

    pub fn for_placement(mut self) -> CollisionContext {
        if let CollisionContext::Entity(context) = &mut self {
            context.placement = true;
        }
        self
    }

    pub fn ignoring(mut self, ignored: [Option<[i32; 3]>; 2]) -> CollisionContext {
        if let CollisionContext::Entity(context) = &mut self {
            context.ignored = ignored;
        }
        self
    }

    pub fn with_fluid_collisions(mut self) -> CollisionContext {
        match &mut self {
            CollisionContext::Empty { fluids } => *fluids = true,
            CollisionContext::Entity(context) => context.always_collide_with_fluid = true,
            CollisionContext::Position { .. } => {}
        }
        self
    }

    pub fn is_descending(&self) -> bool {
        matches!(self, CollisionContext::Entity(context) if context.descending)
    }

    pub fn is_placement(&self) -> bool {
        matches!(self, CollisionContext::Entity(context) if context.placement)
    }

    pub fn is_holding_item(&self, item: u32) -> bool {
        matches!(self, CollisionContext::Entity(context) if context.held_item == Some(item))
    }

    pub fn always_collide_with_fluid(&self) -> bool {
        match self {
            CollisionContext::Empty { fluids } => *fluids,
            CollisionContext::Entity(context) => context.always_collide_with_fluid,
            CollisionContext::Position { .. } => false,
        }
    }

    pub fn entity(&self) -> Option<&CollidingEntity> {
        match self {
            CollisionContext::Entity(context) => context.entity.as_ref(),
            _ => None,
        }
    }

    pub fn is_above(&self, shape: &VoxelShape, [_, y, _]: [i32; 3], default: bool) -> bool {
        let bottom = match self {
            CollisionContext::Empty { .. } => return default,
            CollisionContext::Entity(context) => context.bottom,
            CollisionContext::Position { y } => *y,
        };
        bottom > f64::from(y) + shape.max(1) - f64::from(ABOVE_TOLERANCE)
    }

    pub fn can_stand_on_fluid(&self, above: FluidState, fluid: FluidState) -> bool {
        match self.entity() {
            Some(entity) if entity.living => entity.stands_on_lava && fluid.is_in(&tuning().lava) && !above.is_same(fluid),
            _ => false,
        }
    }

    pub fn collision_shape(&self, state: BlockState, getter: &impl BlockGetter, pos: [i32; 3]) -> VoxelShape {
        if let CollisionContext::Entity(context) = self
            && context.ignored.contains(&Some(pos))
        {
            return VoxelShape::empty();
        }
        collision_shape(state, getter, pos, self)
    }
}

pub fn strider_liquid_shape() -> VoxelShape {
    VoxelShape::of_static(&SHAPES[STRIDER_LIQUID])
}
