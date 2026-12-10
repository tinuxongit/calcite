use super::inside::EntityInsider;
use super::members::Member;
use super::mob;
use super::projectile::{Splash, splash_area, within_splash};
use crate::game::Game;
use crate::messages::ConnectionId;
use crate::game::inside::extinguish_fire;
use crate::game::play::PlayListener;

const WATER_DAMAGE: f32 = 1.0;
const REHYDRATION: i32 = 1800;
const AXOLOTL_MAX_AIR: i32 = 6000;

impl Game {
    pub(super) fn soak(&mut self, level: usize, potion: i32, splash: &Splash, owner: Option<u128>) {
        let brew = &splash.brew;
        let area = splash_area(&splash.area);
        if brew.hurts_water_sensitive || brew.extinguishes {
            for id in self.soaked_mobs(level, &area) {
                self.soak_mob(level, (potion, id), splash, owner);
            }
        }
        if brew.extinguishes {
            for connection in self.burning_players(level, splash, &area) {
                let mut others = Vec::new();
                self.with_arena(connection, &mut others, |player, arena| player.extinguish_fire(arena));
                for outcome in self.player_mut(connection).map(PlayListener::take_inside_outcomes).unwrap_or_default() {
                    self.apply_inside_outcome(level, None, outcome);
                }
                self.broadcast_from(connection, &others);
            }
        }
        if brew.rehydrates {
            for id in self.entities[level].members_near(&area).into_iter().filter_map(|member| match member {
                Member::Entity(id) => Some(id),
                Member::Player(_) => None,
            }) {
                self.rehydrate(level, id, &area);
            }
        }
    }

    fn burning_players(&self, level: usize, splash: &Splash, area: &crate::physics::Aabb) -> Vec<ConnectionId> {
        self.entities[level]
            .members_near(area)
            .into_iter()
            .filter_map(|member| match member {
                Member::Player(connection) => Some(connection),
                Member::Entity(_) => None,
            })
            .filter(|&connection| {
                self.player(connection).is_some_and(|player| {
                    let [x, y, z] = player.position();
                    let [cx, cy, cz] = splash.center;
                    let (dx, dy, dz) = (x - cx, y - cy, z - cz);
                    player.remaining_fire_ticks() > 0 && player.is_alive() && player.bounding_box(&self.shared).intersects(area) && within_splash(dx * dx + dy * dy + dz * dz)
                })
            })
            .collect()
    }

    fn soaked_mobs(&self, level: usize, area: &crate::physics::Aabb) -> Vec<i32> {
        self.entities[level]
            .members_near(area)
            .into_iter()
            .filter_map(|member| match member {
                Member::Entity(id) => Some(id),
                Member::Player(_) => None,
            })
            .filter(|&id| {
                self.entities[level].get(id).is_some_and(|entity| {
                    mob::state(entity).is_some() && entity.bounding_box().intersects(area) && (mob::sensitive_to_water(entity) || entity.on_fire())
                })
            })
            .collect()
    }

    fn soak_mob(&mut self, level: usize, (potion, id): (i32, i32), splash: &Splash, owner: Option<u128>) {
        let Some(entity) = self.entities[level].get(id) else {
            return;
        };
        let [x, y, z] = entity.body.position;
        let [cx, cy, cz] = splash.center;
        let (dx, dy, dz) = (x - cx, y - cy, z - cz);
        if !within_splash(dx * dx + dy * dy + dz * dz) {
            return;
        }
        let sensitive = mob::sensitive_to_water(entity);
        let source = self.effect_damage(level, potion, owner, Some([dx, dz]));
        let (hurts, extinguishes) = (splash.brew.hurts_water_sensitive, splash.brew.extinguishes);
        self.affect_mob(level, id, |entity, place, effects| {
            if hurts && sensitive {
                mob::hurt_with_clean_water(entity, &source, WATER_DAMAGE, place, effects);
            }
            let on_fire = entity.on_fire();
            if extinguishes && on_fire && mob::health(&entity.data) > 0.0 && !entity.removed {
                let old_position = entity.body.position;
                let mut insider = EntityInsider { entity, old_position, place: mob::Place { world: place.world, level: place.level, store: None }, effects };
                extinguish_fire(&mut insider);
            }
        });
    }

    fn rehydrate(&mut self, level: usize, id: i32, area: &crate::physics::Aabb) {
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        if !mob::is_axolotl(entity) || !entity.bounding_box().intersects(area) {
            return;
        }
        let air = entity.data.air() + REHYDRATION;
        entity.data.set_air(air.min(AXOLOTL_MAX_AIR));
    }
}
