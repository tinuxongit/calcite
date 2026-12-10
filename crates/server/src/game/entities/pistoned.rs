
use super::entity::{Behavior, Entity};
use super::tick::{Effect, motion_effects};
use super::{arrow, boat, falling, fishing, item, minecart, mob, orb, tnt};
use crate::game::framing::attached_push;
use crate::game::play::body::{Physique, Place};
use crate::physics::Movement;
use crate::world::World;

const MOVEMENT_OFFSET: f32 = 0.500_001;
const IGNORED_TYPES: [&str; 7] = [
    "minecraft:area_effect_cloud",
    "minecraft:marker",
    "minecraft:block_display",
    "minecraft:item_display",
    "minecraft:text_display",
    "minecraft:interaction",
    "minecraft:ominous_item_spawner",
];

pub fn ignores_pistons(entity: &Entity) -> bool {
    IGNORED_TYPES.contains(&entity.definition().name) || mob::armor_stand(entity).is_some_and(|stand| stand.marker())
}

pub fn simulated_on_both_sides(entity: &Entity) -> bool {
    match entity.behavior {
        Behavior::Item(_) | Behavior::Orb(_) | Behavior::Falling(_) | Behavior::Tnt(_) | Behavior::Projectile(_) | Behavior::Arrow(_) | Behavior::Hook(_) => true,
        _ => mob::dragon::is_dragon(entity) && mob::dead_or_dying(entity),
    }
}

fn piston_physique(entity: &Entity, rails: [Option<[i32; 3]>; 2]) -> Physique {
    match &entity.behavior {
        Behavior::Mob(_) => mob::physique(entity),
        Behavior::Boat(_) => boat::physique(entity),
        Behavior::Minecart(_) => minecart::physique(entity, rails),
        Behavior::Item(_) => item::physique(entity),
        Behavior::Orb(_) => orb::physique(entity),
        Behavior::Falling(_) => falling::physique(entity),
        Behavior::Tnt(_) => tnt::physique(entity),
        Behavior::Projectile(projectile) => super::landing::inert_physique(entity, projectile.throwable.gravity(), MOVEMENT_OFFSET).emitting_all(),
        Behavior::Arrow(_) => super::landing::inert_physique(entity, arrow::GRAVITY, MOVEMENT_OFFSET),
        Behavior::Hook(_) => fishing::physique(entity),
        _ => entity.physique(0.0, MOVEMENT_OFFSET),
    }
}

pub fn move_by_piston(entity: &mut Entity, (world, level): (&World, usize), vector: [f64; 3], entity_drops: bool, carts: Option<&mut minecart::Contacts>) -> Vec<Effect> {
    if let Some(effects) = attached_push(entity, vector, entity_drops) {
        return effects;
    }
    let mut effects = Vec::new();
    let from = entity.body.position;
    let old_position = entity.old_position.unwrap_or(from);
    let cart = matches!(entity.behavior, Behavior::Minecart(_));
    let experimental = carts.is_some();
    let step = |entity: &mut Entity, vector: [f64; 3]| {
        let place = Place { world, level, size: entity.size() };
        let physique = piston_physique(entity, minecart::ignored_by_rails(entity, &world.levels[level], experimental));
        entity.body.move_by_piston(&place, &physique, vector, world.levels[level].game_time());
    };
    step(entity, vector);
    super::mob::settle_shulker(entity);
    match carts.filter(|_| cart) {
        Some(contacts) => {
            if minecart::push_and_pickup(entity, contacts, (world, level), &mut effects) {
                step(entity, rest_of(from, vector, entity.body.position));
            }
            if let Some(state) = minecart::state_mut(entity) {
                state.on_rails = false;
            }
        }
        None if cart => entity.apply_point_block_effects(world, level, &mut effects),
        None => {}
    }
    if matches!(entity.behavior, Behavior::Arrow(_)) {
        arrow::fall_if_loose(entity, &world.levels[level]);
    }
    let to = entity.body.position;
    entity.apply_block_effects_along((world, level), old_position, Movement { from, to, original: None }, &mut effects);
    entity.body.remove_latest_movement();
    effects.extend(motion_effects(entity));
    effects
}

pub fn move_by_shulker(entity: &mut Entity, (world, level): (&World, usize), vector: [f64; 3], carts: Option<&mut minecart::Contacts>) -> Vec<Effect> {
    let mut effects = Vec::new();
    let from = entity.body.position;
    let experimental = carts.is_some();
    let step = |entity: &mut Entity, vector: [f64; 3]| {
        let place = Place { world, level, size: entity.size() };
        let physique = piston_physique(entity, minecart::ignored_by_rails(entity, &world.levels[level], experimental));
        entity.body.move_by_shulker(&place, &physique, vector);
    };
    step(entity, vector);
    if let Some(contacts) = carts.filter(|_| matches!(entity.behavior, Behavior::Minecart(_)))
        && minecart::push_and_pickup(entity, contacts, (world, level), &mut effects)
    {
        step(entity, rest_of(from, vector, entity.body.position));
    }
    effects.extend(motion_effects(entity));
    effects
}

fn rest_of(from: [f64; 3], vector: [f64; 3], position: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|axis| from[axis] + vector[axis] - position[axis])
}
