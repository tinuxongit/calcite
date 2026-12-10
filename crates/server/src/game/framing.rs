use calcite_data::{BlockState, GameEvent, entity_type_id};
use calcite_protocol::play::UseItemOnRequest;
use calcite_data::damage_type_ids::PLAYER_ATTACK;
use calcite_data::game_rule_ids::{ENTITY_DROPS, MOB_GRIEFING};

use super::Game;
use super::entities::cushion;
use super::entities::hanging::{self, frame};
use super::entities::{Behavior, Effect, Entity};
use super::play::{DamageSource, EntityPlan};
use super::play::item_name;
use crate::messages::ConnectionId;
use super::sounds::NEUTRAL;
use crate::game::play::body::Footstep;
use crate::world::game_events::Context;

const ENTITY_PLACE: &str = "minecraft:entity_place";

impl Game {
    pub(in crate::game) fn sync_frame(&mut self, level: usize, id: i32) {
        let signal = self.entities[level].get(id).and_then(frame::signal);
        let frames = &mut self.shared.world.levels[level].frames;
        match signal {
            Some((pos, signal)) => frames.show(pos, signal),
            None => frames.hide(id),
        }
    }

    pub(in crate::game) fn frame_changed(&mut self, level: usize, id: i32, pos: [i32; 3]) {
        self.sync_frame(level, id);
        self.shared.world.levels[level].update_neighbour_for_output_signal(pos, BlockState::AIR.block());
    }

    pub(in crate::game) fn play_frame_load_sound(&mut self, level: usize, id: i32) {
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        let Behavior::Frame(state) = &mut entity.behavior else {
            return;
        };
        let Some(position) = state.load_sound.take() else {
            return;
        };
        let sound = frame::add_item_sound(entity);
        self.play_footstep(level, &Footstep { sound: sound.into(), volume: 1.0, pitch: 1.0, position }, NEUTRAL, None);
    }

    pub(in crate::game) fn hurt_frame(&mut self, level: usize, id: i32, source: &DamageSource) -> Option<bool> {
        let rules = &self.shared.world.rules;
        let rules = (rules.boolean(ENTITY_DROPS), rules.boolean(MOB_GRIEFING));
        if self.cushion_denied(level, id, source) {
            return Some(false);
        }
        let entity = self.entities[level].get_mut(id)?;
        let hurt = if cushion::is_cushion(entity) {
            cushion::hurt(entity, source, rules)
        } else {
            hanging::hanging(entity)?;
            hanging::hurt(entity, source, rules)
        };
        let Some(effects) = hurt else {
            return Some(false);
        };
        let position = entity.body.position;
        self.apply_entity_effects(level, id, position, effects);
        Some(true)
    }
}

impl Game {
    fn cushion_denied(&self, level: usize, id: i32, source: &DamageSource) -> bool {
        let Some(pos) = self.entities[level].get(id).and_then(cushion::pos) else {
            return false;
        };
        let Some(culprit) = source.causing.as_ref().filter(|culprit| culprit.player) else {
            return false;
        };
        self.in_game().find(|(_, player)| player.uuid() == culprit.uuid).is_some_and(|(_, player)| !player.may_interact(&self.shared, pos))
    }

    pub(in crate::game) fn plan_hanging(&self, level: usize, origin: ConnectionId, request: &UseItemOnRequest) -> EntityPlan {
        let Some(player) = self.player(origin) else {
            return EntityPlan::default();
        };
        let held = player.held_in(request.hand);
        let Some(kind) = entity_type_id(item_name(held.item)).filter(|&kind| hanging::is_hanging(kind)) else {
            return EntityPlan::default();
        };
        let at = (request.hit.direction.relative(request.hit.pos), request.hit.direction);
        let candidate = hanging::candidate(kind, at, &held, (&self.shared.world, level), &self.entities[level]);
        EntityPlan { on_walls_only: hanging::walls_only(kind), candidate, placed: None, hatched_at: None, blocked: false }
    }

    pub(in crate::game) fn hang(&mut self, level: usize, placer: ConnectionId, entity: Entity) {
        if let Some(Effect::Sound(sound, source)) = hanging::placement_sound(&entity) {
            self.play_footstep(level, &sound, source, None);
        }
        let source = self.player(placer).map(|player| player.vibration_source());
        self.shared.world.levels[level].game_event(GameEvent::named(ENTITY_PLACE), entity.body.position, Context::of(source, None));
        self.spawn_entity(level, entity);
    }
}

impl Game {
    pub(in crate::game) fn attack_hanging(&mut self, origin: ConnectionId, level: usize, target: i32) -> bool {
        let Some(entity) = self.entities[level].get(target) else {
            return false;
        };
        let cushioned = cushion::is_cushion(entity);
        let Some(pos) = hanging::hanging(entity).map(|hanging| hanging.pos).or_else(|| cushion::pos(entity)) else {
            return false;
        };
        let Some(player) = self.player(origin) else {
            return true;
        };
        if !player.may_interact(&self.shared, pos) || cushioned && !player.may_build() {
            return true;
        }
        let culprit = player.culprit(&self.scoreboard);
        let source = DamageSource { kind: PLAYER_ATTACK.get(), causing: Some(culprit.clone()), direct: Some(culprit), position: None, projectile_motion: None, burning_arrow: None };
        self.hurt_frame(level, target, &source) == Some(true)
    }
}

impl Game {
    pub(in crate::game) fn push_entity(&mut self, level: usize, id: i32, impulse: [f64; 3]) {
        let entity_drops = self.shared.world.rules.boolean(ENTITY_DROPS);
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        let Some(effects) = attached_push(entity, impulse, entity_drops) else {
            entity.push(impulse);
            return;
        };
        let position = entity.body.position;
        self.apply_entity_effects(level, id, position, effects);
    }
}

pub fn attached_push(entity: &mut Entity, impulse: [f64; 3], entity_drops: bool) -> Option<Vec<Effect>> {
    if cushion::is_cushion(entity) {
        Some(cushion::push(entity, impulse, entity_drops))
    } else if hanging::hanging(entity).is_some() {
        Some(hanging::push(entity, impulse, entity_drops))
    } else if matches!(entity.behavior, Behavior::Knot(_)) {
        Some(super::entities::push_knot(entity, impulse))
    } else {
        None
    }
}
