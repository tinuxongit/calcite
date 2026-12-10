use super::Game;
use super::entities::pushing::{Crowd, Pushee, shove};
use super::entities::boat;

const SEARCH_GROWTH: f32 = 0.2;
const SEARCH_SHRINK: f32 = -0.01;

impl Game {
    pub(super) fn push_from_boat(&mut self, level: usize, id: i32, players: &[Pushee]) {
        let is_boat = self.entities[level].get(id).is_some_and(|entity| !entity.removed && boat::state(entity).is_some());
        if !is_boat {
            return;
        }
        let found = {
            let crowd = self.crowd(level, players);
            let Some(vehicle) = crowd.store.get(id) else {
                return;
            };
            let area = vehicle.bounding_box().inflate([f64::from(SEARCH_GROWTH), f64::from(SEARCH_SHRINK), f64::from(SEARCH_GROWTH)]);
            crowd.pushable_by(&crowd.pusher(vehicle), &area)
        };
        for other in found {
            let carries_boat = self.entities[level].get(other.id).is_some_and(|entity| entity.passengers.contains(&id));
            if carries_boat {
                continue;
            }
            if self.boards(level, id, &other) {
                self.start_riding_entity(level, other.id, id);
            } else {
                self.push_against_boat(level, id, &other, players);
            }
        }
    }

    pub(super) fn crowd<'a>(&'a self, level: usize, players: &'a [Pushee]) -> Crowd<'a> {
        Crowd { store: &self.entities[level], players, board: &self.scoreboard, world: &self.shared.world, level }
    }

    fn boards(&self, level: usize, id: i32, other: &Pushee) -> bool {
        let store = &self.entities[level];
        let Some(vehicle) = store.get(id) else {
            return false;
        };
        let Some(boat) = boat::state(vehicle) else {
            return false;
        };
        let controlled = vehicle.passengers.first().is_some_and(|first| store.has_player(*first));
        !controlled
            && vehicle.passengers.len() < boat.max_passengers()
            && !other.passenger
            && boat::has_enough_space_for(vehicle, other.width)
            && other.living
            && !boat::cannot_be_pushed_onto(other.kind)
    }

    fn push_against_boat(&mut self, level: usize, id: i32, other: &Pushee, players: &[Pushee]) {
        let [on_boat, on_other] = {
            let crowd = self.crowd(level, players);
            let Some(vehicle) = crowd.store.get(id) else {
                return;
            };
            shove(&crowd.entity(vehicle), other)
        };
        if let Some(impulse) = on_boat {
            self.push_member(level, id, impulse);
        }
        if let Some(impulse) = on_other {
            self.push_member(level, other.id, impulse);
        }
    }
}
