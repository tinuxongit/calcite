use super::Game;
use super::entities::Entity;
use super::entities::minecart::{self, boards_on_contact, cart_of, cart_shove, change_delta};
use super::entities::pushing::{Pushee, shove};

const SEARCH_GROWTH: f32 = 0.2;
const PICKUP_SPEED: f64 = 0.01;

impl Game {
    pub(in crate::game) fn cart_rider(&self, level: usize, entity: &Entity) -> Option<[f64; 3]> {
        minecart::state(entity)?;
        let connection = self.entities[level].player_connection(*entity.passengers.first()?)?;
        Some(self.player(connection)?.move_intent())
    }

    pub(super) fn cart_contact_players(&self, level: usize, entity: &Entity) -> Option<Vec<Pushee>> {
        (self.experimental_carts() && minecart::state(entity).is_some()).then(|| self.player_pushees(level))
    }

    pub(super) fn push_from_cart(&mut self, level: usize, id: i32, players: &[Pushee]) {
        if self.experimental_carts() {
            return;
        }
        let Some((rideable, delta, area)) = self.entities[level].get(id).filter(|entity| !entity.removed).and_then(|entity| {
            let cart = minecart::state(entity)?;
            let grown = f64::from(SEARCH_GROWTH);
            Some((cart.rideable(), entity.body.delta, entity.bounding_box().inflate([grown, 0.0, grown])))
        }) else {
            return;
        };
        if rideable && delta[0] * delta[0] + delta[2] * delta[2] >= PICKUP_SPEED {
            self.collect_around_cart(level, id, &area, players);
            return;
        }
        let carts: Vec<i32> = {
            let store = &self.entities[level];
            store
                .search(&area)
                .into_iter()
                .filter(|other| *other != id && !store.get(id).is_some_and(|cart| cart.passengers.contains(other)))
                .filter(|other| store.get(*other).is_some_and(|entity| minecart::state(entity).is_some() && entity.bounding_box().intersects(&area)))
                .collect()
        };
        for other in carts {
            self.cart_pushes_cart(level, id, other);
        }
    }

    fn collect_around_cart(&mut self, level: usize, id: i32, area: &crate::physics::Aabb, players: &[Pushee]) {
        let found = {
            let crowd = self.crowd(level, players);
            let Some(cart) = crowd.store.get(id) else {
                return;
            };
            crowd.pushable_by(&crowd.pusher(cart), area)
        };
        for other in found {
            let carried = self.entities[level].get(id).is_some_and(|cart| !cart.passengers.is_empty());
            if !carried && !other.passenger && boards_on_contact(other.kind) {
                self.start_riding_entity(level, other.id, id);
            } else {
                self.cart_pushes(level, id, &other, players);
            }
        }
    }

    fn cart_pushes(&mut self, level: usize, id: i32, other: &Pushee, players: &[Pushee]) {
        if minecart::is_minecart(other.kind) {
            self.cart_pushes_cart(level, id, other.id);
            return;
        }
        let [on_other, on_cart] = {
            let crowd = self.crowd(level, players);
            let Some(cart) = crowd.store.get(id) else {
                return;
            };
            shove(other, &crowd.entity(cart))
        };
        if let Some(impulse) = on_other {
            self.push_member(level, other.id, impulse);
        }
        if let Some(impulse) = on_cart {
            self.push_member(level, id, impulse);
        }
    }

    fn cart_pushes_cart(&mut self, level: usize, pusher: i32, target: i32) {
        let store = &self.entities[level];
        let (Some(by), Some(pushed)) = (store.get(pusher), store.get(target)) else {
            return;
        };
        if by.no_physics || pushed.no_physics || pushed.passengers.contains(&pusher) {
            return;
        }
        let (by_cart, pushed_cart) = (cart_of(by), cart_of(pushed));
        let Some([on_target, on_pusher]) = cart_shove(&pushed_cart, by.body.position, Some(&by_cart), false) else {
            return;
        };
        if let Some(entity) = self.entities[level].get_mut(target) {
            change_delta(entity, on_target);
        }
        if let Some(entity) = self.entities[level].get_mut(pusher) {
            change_delta(entity, on_pusher);
        }
    }

    pub(super) fn finish_cart_tick(&mut self, level: usize, id: i32) {
        let Some(mut entity) = self.entities[level].take(id) else {
            return;
        };
        if minecart::state(&entity).is_none() || entity.removed {
            self.entities[level].restore(entity);
            return;
        }
        let mut effects = Vec::new();
        minecart::finish_tick(&mut entity, &self.shared.world, level, &mut effects);
        let (removed, position) = (entity.removed, entity.body.position);
        self.entities[level].restore(entity);
        let discarded = self.apply_entity_effects(level, id, position, effects);
        if removed && !discarded {
            self.discard_entity(level, id);
            return;
        }
        self.hopper_cart_consume(level, id);
        self.tick_cart_spawner(level, id);
    }
}
