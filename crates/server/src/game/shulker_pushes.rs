use super::{Game, Listener};
use crate::messages::ConnectionId;
use super::entities::minecart::Contacts;
use super::entities::{Member, ignores_pistons, move_entity_by_shulker};
use crate::world::containers::ShulkerPush;

const PUSH_MARGIN: f64 = 0.01;

impl Game {
    pub(super) fn push_by_shulker(&mut self, level: usize, push: &ShulkerPush) -> bool {
        let step = push.direction.offset();
        let vector = [0, 1, 2].map(|axis| (push.area.size_along(axis) + PUSH_MARGIN) * f64::from(step[axis]));
        let targets: Vec<Member> = self.entities[level].members_near(&push.area).into_iter().filter(|member| self.lid_reaches(level, *member, push)).collect();
        for &target in &targets {
            match target {
                Member::Entity(id) => self.move_one_by_shulker(level, id, vector),
                Member::Player(connection) => self.move_player_by_shulker(level, connection, vector),
            }
        }
        !targets.is_empty()
    }

    fn lid_reaches(&self, level: usize, member: Member, push: &ShulkerPush) -> bool {
        match member {
            Member::Entity(id) => self.entities[level].get(id).is_some_and(|entity| !entity.removed && !ignores_pistons(entity) && entity.bounding_box().intersects(&push.area)),
            Member::Player(connection) => self.player(connection).is_some_and(|player| !player.is_spectator() && player.bounding_box(&self.shared).intersects(&push.area)),
        }
    }

    pub(in crate::game) fn move_player_by_shulker(&mut self, level: usize, connection: ConnectionId, vector: [f64; 3]) {
        let target = self.player(connection).map(|player| [0, 1, 2].map(|axis| player.position()[axis] + vector[axis]));
        let colliders = self.player_colliders(connection, target);
        let Game { peers, shared, .. } = self;
        let Some(peer) = peers.get_mut(&connection) else {
            return;
        };
        let Listener::Play(player) = &mut peer.listener else {
            return;
        };
        player.set_colliders(colliders);
        player.move_by_shulker(&peer.commands, shared, vector);
        player.set_colliders(Vec::new());
        let (id, position) = (player.entity_id(), player.position());
        self.entities[level].move_player(id, position);
    }

    pub(in crate::game) fn move_one_by_shulker(&mut self, level: usize, id: i32, vector: [f64; 3]) {
        if self.entities[level].get(id).is_some_and(super::entities::mob::is_shulker) {
            self.teleport_shulker(level, id);
            return;
        }
        let target = self.entities[level].get(id).map(|entity| [0, 1, 2].map(|axis| entity.body.position[axis] + vector[axis]));
        let colliders = target.map(|target| self.steered_colliders(level, id, target)).unwrap_or_default();
        let Some(mut entity) = self.entities[level].take(id) else {
            return;
        };
        entity.body.colliders = colliders;
        let players = self.cart_contact_players(level, &entity);
        let Game { entities, shared, scoreboard, .. } = self;
        let mut contacts = players.as_deref().map(|players| Contacts { store: &mut entities[level], players, board: scoreboard });
        let effects = move_entity_by_shulker(&mut entity, (&shared.world, level), vector, contacts.as_mut());
        let position = entity.body.position;
        self.entities[level].restore(entity);
        self.apply_tracking_changes(level);
        self.apply_entity_effects(level, id, position, effects);
    }
}
