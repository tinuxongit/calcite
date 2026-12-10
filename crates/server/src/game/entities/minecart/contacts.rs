use calcite_data::entity_type_id;

use super::push::{Cart, Change, cart_shove};
use super::{is_minecart, state};
use crate::game::entities::entity::Entity;
use crate::game::entities::pushing::{Crowd, Pushee, shove};
use crate::game::entities::riding::{can_add_passenger, can_ride, mount};
use crate::game::entities::tick::Effect;
use crate::game::entities::Entities;
use crate::game::scoreboard::Scoreboard;
use crate::world::World;

const PICKUP_GROWTH: f64 = 0.2;
const PUSH_GROWTH: f64 = 1.0e-7;
const PLAYER: &str = "minecraft:player";
const IRON_GOLEM: &str = "minecraft:iron_golem";

pub struct Contacts<'a> {
    pub store: &'a mut Entities,
    pub players: &'a [Pushee],
    pub board: &'a Scoreboard,
}

impl Contacts<'_> {
    fn crowd<'c>(&'c self, world: &'c World, level: usize) -> Crowd<'c> {
        Crowd { store: &*self.store, players: self.players, board: self.board, world, level }
    }
}

pub fn push_and_pickup(cart: &mut Entity, contacts: &mut Contacts, (world, level): (&World, usize), effects: &mut Vec<Effect>) -> bool {
    let picked_up = pick_up(cart, contacts, (world, level), effects);
    if !cart.body.horizontal_collision() && !cart.body.vertical_collision() {
        return false;
    }
    let pushed = push_entities(cart, contacts, (world, level), effects);
    picked_up && !pushed
}

pub fn boards_on_contact(kind: usize) -> bool {
    !is(kind, PLAYER) && !is(kind, IRON_GOLEM) && !is_minecart(kind)
}

pub fn cart_of(entity: &Entity) -> Cart {
    Cart { position: entity.body.position, delta: entity.body.delta, y_rot: entity.body.rotation[0], furnace: state(entity).is_some_and(|cart| cart.furnace()) }
}

fn is(kind: usize, name: &str) -> bool {
    entity_type_id(name) == Some(kind)
}

fn rideable(cart: &Entity) -> bool {
    state(cart).is_some_and(|state| state.rideable())
}

fn pick_up(cart: &mut Entity, contacts: &mut Contacts, (world, level): (&World, usize), effects: &mut Vec<Effect>) -> bool {
    if !rideable(cart) || !cart.passengers.is_empty() {
        return false;
    }
    let area = cart.bounding_box().inflate([PICKUP_GROWTH, 0.0, PICKUP_GROWTH]);
    let found = {
        let crowd = contacts.crowd(world, level);
        crowd.pushable_by(&crowd.pusher(cart), &area)
    };
    for other in found {
        if boards_on_contact(other.kind) && cart.passengers.is_empty() && !other.passenger && board(cart, contacts.store, other.id, effects) {
            return true;
        }
    }
    false
}

fn board(cart: &mut Entity, store: &mut Entities, rider: i32, effects: &mut Vec<Effect>) -> bool {
    let Some(entity) = store.get_mut(rider) else {
        return false;
    };
    if !can_ride(entity) || !can_add_passenger(cart) {
        return false;
    }
    mount(entity, cart);
    effects.push(Effect::Carried(rider, cart.body.position));
    true
}

fn push_entities(cart: &mut Entity, contacts: &mut Contacts, (world, level): (&World, usize), effects: &mut Vec<Effect>) -> bool {
    let area = cart.bounding_box().inflate([PUSH_GROWTH; 3]);
    if !rideable(cart) {
        let store = &*contacts.store;
        let carts: Vec<i32> = store
            .search(&area)
            .into_iter()
            .filter(|other| *other != cart.id && !cart.passengers.contains(other))
            .filter(|other| store.get(*other).is_some_and(|entity| state(entity).is_some() && entity.bounding_box().intersects(&area)))
            .collect();
        for &other in &carts {
            push_cart(cart, contacts.store, other);
        }
        return !carts.is_empty();
    }
    let found = {
        let crowd = contacts.crowd(world, level);
        crowd.pushable_by(&crowd.pusher(cart), &area)
    };
    let mut pushed = false;
    for other in found {
        if is(other.kind, PLAYER) || is(other.kind, IRON_GOLEM) || is_minecart(other.kind) || !cart.passengers.is_empty() || other.passenger {
            push_one(cart, contacts, (world, level), &other, effects);
            pushed = true;
        }
    }
    pushed
}

fn push_one(cart: &mut Entity, contacts: &mut Contacts, (world, level): (&World, usize), other: &Pushee, effects: &mut Vec<Effect>) {
    if is_minecart(other.kind) {
        push_cart(cart, contacts.store, other.id);
        return;
    }
    let [on_other, on_cart] = {
        let crowd = contacts.crowd(world, level);
        shove(other, &crowd.entity(cart))
    };
    if let Some(impulse) = on_other {
        if contacts.store.has_player(other.id) {
            effects.push(Effect::Pushed(other.id, impulse));
        } else {
            contacts.store.push(other.id, impulse);
        }
    }
    if let Some(impulse) = on_cart {
        cart.push(impulse);
    }
}

fn push_cart(cart: &mut Entity, store: &mut Entities, other: i32) {
    let Some(target) = store.get_mut(other) else {
        return;
    };
    if cart.no_physics || target.no_physics || target.passengers.contains(&cart.id) {
        return;
    }
    let Some([on_target, on_cart]) = cart_shove(&cart_of(target), cart.body.position, Some(&cart_of(cart)), true) else {
        return;
    };
    change_delta(target, on_target);
    change_delta(cart, on_cart);
}

pub fn change_delta(entity: &mut Entity, change: Option<Change>) {
    if let Some(change) = change {
        entity.body.delta = change.apply(entity.body.delta);
        entity.body.needs_sync |= change.add.is_some();
    }
}
