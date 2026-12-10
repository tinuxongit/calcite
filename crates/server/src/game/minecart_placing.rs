use calcite_data::{BlockState, Direction, GameEvent, ItemUseOnRule, item_interaction};
use calcite_items::ItemStack;
use calcite_protocol::play::UseItemOnRequest;

use super::Game;
use super::entities::{Behavior, Entity, create_entity, minecart};
use super::spawn_eggs::egg_type;
use super::play::EntityPlan;
use crate::messages::ConnectionId;
use crate::world::dispensing::{Outcome, Source};
use crate::world::game_events::Context;
use crate::world::rails::{RailShape, in_rails_tag, is_rail};

const RAIL_HEIGHT: f64 = 0.0625;
const SLOPE_RISE: f64 = 0.5;
const ENTITY_PLACE: &str = "minecraft:entity_place";
const DISPENSER_REACH: f64 = 1.125;
const ON_SLOPE: f64 = 0.6;
const ON_RAIL: f64 = 0.1;
const ABOVE_SLOPE: f64 = -0.4;
const ABOVE_RAIL: f64 = -0.9;

impl Game {
    pub(super) fn plan_minecart(&self, level: usize, origin: ConnectionId, request: &UseItemOnRequest) -> EntityPlan {
        let Some(player) = self.player(origin) else {
            return EntityPlan::default();
        };
        let held = player.held_in(request.hand);
        if held.is_empty() || item_interaction(held.item).use_on != ItemUseOnRule::Minecart {
            return EntityPlan::default();
        }
        let pos = request.hit.pos;
        let state = self.shared.world.levels[level].block(pos);
        if !in_rails_tag(state) {
            return EntityPlan::default();
        }
        let rise = if shape_of(state).is_slope() { SLOPE_RISE } else { 0.0 };
        let position = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + RAIL_HEIGHT + rise, f64::from(pos[2]) + 0.5];
        let by_operator = self.shared.players.is_op(player.profile.id);
        let candidate = self.minecart_at(level, &held, position, by_operator);
        let blocked = self.experimental_carts() && candidate.as_ref().is_some_and(|cart| self.holds_minecart(level, &cart.bounding_box()));
        EntityPlan { on_walls_only: false, candidate, placed: None, hatched_at: None, blocked }
    }

    fn holds_minecart(&self, level: usize, area: &crate::physics::Aabb) -> bool {
        let store = &self.entities[level];
        store.search(area).into_iter().any(|id| store.get(id).is_some_and(|entity| matches!(entity.behavior, Behavior::Minecart(_)) && entity.bounding_box().intersects(area)))
    }

    fn minecart_at(&self, level: usize, stack: &ItemStack, position: [f64; 3], by_operator: bool) -> Option<Entity> {
        let kind = egg_type(stack)?;
        let mut cart = create_entity(kind, 0).filter(|cart| matches!(cart.behavior, Behavior::Minecart(_)))?;
        cart.body.position = position;
        if by_operator {
            cart.apply_operator_stack_config(stack);
        } else {
            cart.apply_stack_config(stack);
        }
        if self.experimental_carts() {
            minecart::snap_to_rails(&mut cart, &self.shared.world.levels[level]);
        }
        Some(cart)
    }

    pub(super) fn place_minecart(&mut self, level: usize, placer: ConnectionId, rail: [i32; 3], cart: Entity) {
        self.add_with_uuid(level, cart);
        let source = self.player(placer).map(|player| player.vibration_source());
        let below = self.shared.world.levels[level].block([rail[0], rail[1] - 1, rail[2]]);
        let center = rail.map(|axis| f64::from(axis) + 0.5);
        self.shared.world.levels[level].game_event(GameEvent::named(ENTITY_PLACE), center, Context::of(source, Some(below)));
    }

    pub(in crate::game) fn dispense_minecart(&mut self, level: usize, source: Source, stack: &mut ItemStack) -> Outcome {
        let world = &self.shared.world.levels[level];
        let front = source.target();
        let in_front = world.block(front);
        let below = world.block([front[0], front[1] - 1, front[2]]);
        let lift = if in_rails_tag(in_front) {
            if shape_of(in_front).is_slope() { ON_SLOPE } else { ON_RAIL }
        } else if in_front.is_air() && in_rails_tag(below) {
            if source.facing != Direction::Down && shape_of(below).is_slope() { ABOVE_SLOPE } else { ABOVE_RAIL }
        } else {
            return Outcome::Failure;
        };
        let step = source.facing.offset().map(f64::from);
        let center = source.pos.map(|axis| f64::from(axis) + 0.5);
        let position = [center[0] + step[0] * DISPENSER_REACH, center[1].floor() + step[1] + lift, center[2] + step[2] * DISPENSER_REACH];
        let Some(mut cart) = self.minecart_at(level, stack, position, false) else {
            return Outcome::Failure;
        };
        cart.id = self.shared.next_entity_id();
        self.add_with_uuid(level, cart);
        stack.count -= 1;
        Outcome::Success
    }
}

fn shape_of(state: BlockState) -> RailShape {
    if is_rail(state) { RailShape::of(state) } else { RailShape::NorthSouth }
}
