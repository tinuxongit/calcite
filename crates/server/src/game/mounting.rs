use crate::outbox::Outbox;
use calcite_data::GameEvent;
use calcite_protocol::play;



use super::entities::boat;
use super::entities::mob::happy_ghast_goggles_on_leaving;
use super::entities::cushion::{GET_UP_SOUND, is_cushion, sound as cushion_sound};
use super::entities::{Alighting, Behavior, Dismounted, Effect, Entities, can_add_passenger, can_ride, could_accept_passenger, dismount_location};
use super::play::{Boarding, Leaving, PlayListener, Pose, Scores};
use super::{Game, Listener, Shared, effect_rules};
use crate::messages::ConnectionId;

const ENTITY_MOUNT: &str = "minecraft:entity_mount";
const ENTITY_DISMOUNT: &str = "minecraft:entity_dismount";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mount {
    Use,
    Command,
    Restore,
}

impl Game {
    pub(super) fn face_horse(&mut self, level: usize, vehicle: i32, origin: ConnectionId) {
        let Some(rotation) = self.entities[level].get(vehicle).filter(|horse| super::entities::mob::equine::equine(horse).is_some()).map(|horse| horse.body.rotation) else {
            return;
        };
        if let Some(player) = self.player_mut(origin) {
            player.face_mount(rotation);
        }
    }

    pub(super) fn start_player_riding(&mut self, origin: ConnectionId, vehicle: i32, mount: Mount) -> bool {
        let Some(player) = self.player(origin) else {
            return false;
        };
        let (level, id) = (player.level_index(), player.entity_id());
        let store = &self.entities[level];
        let Some(carrier) = store.member_or_limb(vehicle) else {
            return false;
        };
        let serializable = carrier.definition().serialize && could_accept_passenger(carrier);
        let accepts = can_add_passenger(carrier) && !player.shift_key_down();
        if player.vehicle() == Some(vehicle) || !serializable || !(mount != Mount::Use || accepts) {
            return false;
        }
        if player.vehicle().is_some() {
            self.stop_player_riding(origin);
        }
        if let Some(player) = self.player_mut(origin) {
            player.stand_up_for_riding();
        }
        self.entities[level].board(id, vehicle);
        self.ghast_riders_changed(level, vehicle, Some(id));
        let store = &self.entities[level];
        let vehicle_position = store.member_or_limb(vehicle).map(|carrier| carrier.body.position);
        if mount != Mount::Restore
            && let (Some(position), Some(player)) = (vehicle_position, self.player_mut(origin))
        {
            player.vibrate_on(GameEvent::named(ENTITY_MOUNT), position, None);
            self.flush_signals(origin);
            self.riders_started(level, vehicle);
        }
        let Some(player) = self.player(origin) else {
            return false;
        };
        let store = &self.entities[level];
        let game_time = self.shared.world.levels[level].game_time();
        let seat = store.rider_position(vehicle, id, player.vehicle_hold(), game_time).unwrap_or(player.position());
        let turn = store.boat_turn(vehicle, id, [player.rotation()[0], player.rotation()[0]]);
        let snap = store.get(vehicle).and_then(super::entities::mob::equine::mount_snap);
        let effects: Vec<Vec<u8>> = match store.get(vehicle).map(|carrier| &carrier.behavior) {
            Some(Behavior::Mob(mob)) => mob.living.effects.iter().map(|instance| effect_rules::update_packet(vehicle, instance, false)).collect(),
            _ => Vec::new(),
        };
        let passengers = store.member_or_limb(vehicle).map(|carrier| carrier.passengers.clone()).unwrap_or_default();
        let boarding = Boarding { vehicle, seat, effects: &effects, passengers: play::set_passengers(vehicle, &passengers) };
        if mount != Mount::Restore
            && let Some(player) = self.player_mut(origin)
        {
            player.take_seat(seat);
            self.flush_signals(origin);
        }
        if let Some(peer) = self.peers.get_mut(&origin)
            && let Listener::Play(player) = &mut peer.listener
        {
            player.board(&boarding, &peer.commands);
            if let Some(y_rot) = turn {
                player.turn_in_vehicle(y_rot);
            }
            if let Some(rotation) = snap {
                player.snap_rotation_in_vehicle(rotation);
            }
        }
        true
    }

    pub(super) fn remove_player_vehicle(&mut self, origin: ConnectionId) -> Option<i32> {
        self.get_up_from(origin);
        self.leave_vehicle(origin);
        let peer = self.peers.get_mut(&origin)?;
        let Listener::Play(player) = &mut peer.listener else {
            return None;
        };
        alight(&mut self.entities[player.level_index()], player, &peer.commands)
    }

    fn leave_vehicle(&mut self, origin: ConnectionId) {
        let Some(player) = self.player(origin) else {
            return;
        };
        let (level, id) = (player.level_index(), player.entity_id());
        let Some(vehicle) = player.vehicle() else {
            return;
        };
        self.entities[level].alight(id, vehicle);
        self.ghast_riders_changed(level, vehicle, None);
    }

    pub(super) fn stop_removed_player_riding(&mut self, origin: ConnectionId) {
        self.leave_vehicle(origin);
        let Some(peer) = self.peers.get_mut(&origin) else {
            return;
        };
        if let Listener::Play(player) = &mut peer.listener {
            player.stop_riding_removed(&mut self.entities[player.level_index()], &self.shared, &peer.commands);
        }
    }

    pub(super) fn stop_player_riding(&mut self, origin: ConnectionId) {
        self.get_up_from(origin);
        self.leave_vehicle(origin);
        let Some(peer) = self.peers.get_mut(&origin) else {
            return;
        };
        let Listener::Play(player) = &mut peer.listener else {
            return;
        };
        let Some(spot) = dismount_spot(&mut self.entities[player.level_index()], &self.shared, player, &peer.commands) else {
            return;
        };
        player.take_seat(spot.position);
        self.flush_signals(origin);
        if let Some(peer) = self.peers.get_mut(&origin)
            && let Listener::Play(player) = &mut peer.listener
        {
            player.dismount_to(&spot, &peer.commands);
        }
    }

    pub(super) fn eject_passengers(&mut self, level: usize, vehicle: i32) {
        let passengers = self.entities[level].member_or_limb(vehicle).map(|carrier| carrier.passengers.clone()).unwrap_or_default();
        for passenger in passengers.into_iter().rev() {
            match self.entities[level].player_connection(passenger) {
                Some(connection) => self.stop_player_riding(connection),
                None => self.dismount_entity(level, passenger, vehicle),
            }
        }
    }

    pub(in crate::game) fn start_riding_entity(&mut self, level: usize, rider: i32, vehicle: i32) {
        let Some(at) = self.entities[level].get(vehicle).filter(|carrier| can_add_passenger(carrier)).map(|carrier| carrier.body.position) else {
            return;
        };
        if !self.entities[level].get(rider).is_some_and(can_ride) {
            return;
        }
        self.entities[level].start_riding(rider, vehicle);
        self.started_riding(level, rider, vehicle, at);
    }

    pub(in crate::game) fn started_riding(&mut self, level: usize, rider: i32, vehicle: i32, at: [f64; 3]) {
        let Some((uuid, mob)) = self.entities[level].member_or_limb(rider).map(|entity| (entity.uuid, matches!(entity.behavior, Behavior::Mob(_)))) else {
            return;
        };
        self.post_riding_event_at(level, uuid, true, vehicle, at);
        if mob {
            self.drop_leash(level, rider, true, true);
        }
    }

    pub(in crate::game) fn outgrow_boat(&mut self, level: usize, rider: i32) {
        let store = &self.entities[level];
        let Some(entity) = store.get(rider) else {
            return;
        };
        let Some(vehicle) = entity.vehicle else {
            return;
        };
        let cramped = store.get(vehicle).is_some_and(|boat| boat::state(boat).is_some() && !boat::has_enough_space_for(boat, entity.size().width));
        if cramped {
            self.dismount_entity(level, rider, vehicle);
        }
    }

    pub(in crate::game) fn stop_entity_riding(&mut self, level: usize, rider: i32) {
        if let Some(vehicle) = self.entities[level].member_or_limb(rider).and_then(|entity| entity.vehicle) {
            self.dismount_entity(level, rider, vehicle);
        }
    }

    pub(in crate::game) fn dismount_entity(&mut self, level: usize, rider: i32, vehicle: i32) {
        self.got_up(level, vehicle);
        self.entities[level].stop_riding(rider);
        self.ghast_riders_changed(level, vehicle, None);
        if let Some(uuid) = self.entities[level].member_or_limb(rider).map(|entity| entity.uuid) {
            self.post_riding_event(level, uuid, false, vehicle);
        }
        let Some(entity) = self.entities[level].get(rider).filter(|entity| matches!(entity.behavior, Behavior::Mob(_)) && !entity.removed) else {
            return;
        };
        let size = entity.size();
        let right_handed = !crate::game::entities::mob::left_handed(&entity.data);
        let context = entity.collision_context();
        let alighting = Alighting { position: entity.body.position, yaw: entity.body.rotation[0], size, poses: &[((), size)], right_handed, context };
        let dismounted = dismount_location(&self.shared.world, level, self.entities[level].member_or_limb(vehicle), &alighting);
        let Some(entity) = self.entities[level].get_mut(rider) else {
            return;
        };
        entity.body.set_position(dismounted.position);
        if let Behavior::Mob(mob) = &mut entity.behavior {
            mob.living.old_position = dismounted.position;
        }
        let carries = !entity.passengers.is_empty();
        self.entities[level].relocate(rider);
        if carries {
            self.teleport_riders(level, rider);
        }
    }

    pub(in crate::game) fn tick_riding_player(&mut self, level: usize, vehicle: i32, connection: ConnectionId) {
        let Some(player) = self.player(connection) else {
            return;
        };
        if player.vehicle() != Some(vehicle) || player.is_removed() {
            return;
        }
        if player.wants_to_stop_riding() {
            self.stop_player_riding(connection);
            return;
        }
        let start = player.position();
        if let Some(player) = self.player_mut(connection) {
            player.start_ride_tick();
        }
        self.profiler.push(crate::game::commands::selector::PLAYER_TYPE);
        self.profiler.count("tickPassenger");
        let packets = self.tick_player_entity(connection);
        self.announce(connection, &packets);
        self.profiler.pop();
        let Some(player) = self.player(connection) else {
            return;
        };
        let store = &self.entities[level];
        let game_time = self.shared.world.levels[level].game_time();
        let seat = store.rider_position(vehicle, player.entity_id(), player.vehicle_hold(), game_time);
        let turn = store.boat_turn(vehicle, player.entity_id(), [player.rotation()[0], player.rotation()[0]]);
        let vehicle_type = store.get(vehicle).map(|carrier| carrier.kind);
        let mut others = Vec::new();
        if let Some(peer) = self.peers.get_mut(&connection)
            && let Listener::Play(player) = &mut peer.listener
        {
            let mut scores = Scores { board: &mut self.scoreboard, to_others: &mut others };
            player.finish_ride_tick(seat, start, vehicle_type, &peer.commands, &mut scores);
            if let Some(y_rot) = turn {
                player.turn_in_vehicle(y_rot);
            }
        }
        self.broadcast_from(connection, &others);
    }
}

pub(super) fn alight(store: &mut Entities, player: &mut PlayListener, commands: &Outbox) -> Option<i32> {
    let (id, vehicle) = (player.entity_id(), player.vehicle()?);
    store.alight(id, vehicle);
    if let Some(carrier) = store.member_or_limb(vehicle) {
        player.vibrate_on(GameEvent::named(ENTITY_DISMOUNT), carrier.body.position, None);
    }
    let effects = vehicle_effects(store, vehicle);
    let passengers = play::set_passengers(vehicle, &store.member_or_limb(vehicle).map(|carrier| carrier.passengers.clone()).unwrap_or_default());
    player.alight(&effects, passengers, commands)
}

fn vehicle_effects(store: &Entities, vehicle: i32) -> Vec<i32> {
    match store.get(vehicle).map(|carrier| &carrier.behavior) {
        Some(Behavior::Mob(mob)) => mob.living.effects.ids().into_iter().map(|effect| effect as i32).collect(),
        _ => Vec::new(),
    }
}

fn dismount_spot(store: &mut Entities, shared: &Shared, player: &mut PlayListener, commands: &Outbox) -> Option<Dismounted<Pose>> {
    let vehicle = alight(store, player, commands)?;
    let mut poses = Vec::new();
    let alighting = player.alighting(shared, &mut poses);
    Some(dismount_location(&shared.world, player.level_index(), store.member_or_limb(vehicle), &alighting))
}

pub(in crate::game) fn dismount(store: &mut Entities, shared: &Shared, player: &mut PlayListener, commands: &Outbox) -> Option<i32> {
    let vehicle = player.vehicle()?;
    let dismounted = dismount_spot(store, shared, player, commands)?;
    player.dismount_to(&dismounted, commands);
    Some(vehicle)
}

impl Game {
    pub(super) fn teleport_leaving(&self, connection: ConnectionId) -> Option<Box<Leaving>> {
        let player = self.player(connection)?;
        let vehicle = player.vehicle()?;
        player.random_teleport_reach()?;
        let level = player.level_index();
        let store = &self.entities[level];
        let carrier = store.member_or_limb(vehicle)?;
        let rider = player.entity_id();
        let staying: Vec<i32> = carrier.passengers.iter().copied().filter(|passenger| *passenger != rider).collect();
        let mut poses = Vec::new();
        let alighting = player.alighting(&self.shared, &mut poses);
        Some(Box::new(Leaving {
            vehicle,
            vehicle_at: carrier.body.position,
            effects: vehicle_effects(store, vehicle),
            passengers: play::set_passengers(vehicle, &staying),
            dismounted: dismount_location(&self.shared.world, level, Some(carrier), &alighting),
            goggles: happy_ghast_goggles_on_leaving(carrier, rider),
        }))
    }

    pub(super) fn left_vehicle(&mut self, level: usize, connection: ConnectionId, vehicle: i32) {
        if let Some(rider) = self.player(connection).map(PlayListener::entity_id) {
            self.entities[level].alight(rider, vehicle);
        }
        self.ghast_rider_left_sounded(level, vehicle);
    }

    pub(in crate::game) fn post_riding_event(&mut self, level: usize, rider: u128, mounting: bool, vehicle: i32) {
        if let Some(at) = self.entities[level].member_or_limb(vehicle).map(|carrier| carrier.body.position) {
            self.post_riding_event_at(level, rider, mounting, vehicle, at);
        }
    }

    fn post_riding_event_at(&mut self, level: usize, rider: u128, mounting: bool, vehicle: i32, at: [f64; 3]) {
        let event = if mounting { ENTITY_MOUNT } else { ENTITY_DISMOUNT };
        let source = self.source_of(level, rider);
        let context = self.with_online_player(crate::world::game_events::Context::of(source, None));
        self.shared.world.levels[level].game_event(calcite_data::GameEvent::named(event), at, context);
        if mounting {
            self.riders_started(level, vehicle);
        }
    }

    fn riders_started(&mut self, level: usize, vehicle: i32) {
        let mut riders = Vec::new();
        self.collect_riders(level, vehicle, &mut riders);
        for connection in riders {
            self.player_suffers(connection, |player, arena| player.trigger_started_riding(arena));
        }
    }

    fn collect_riders(&self, level: usize, carrier: i32, riders: &mut Vec<ConnectionId>) {
        let store = &self.entities[level];
        for passenger in store.get(carrier).map(|carrier| carrier.passengers.clone()).unwrap_or_default() {
            riders.extend(store.player_connection(passenger));
            self.collect_riders(level, passenger, riders);
        }
    }
}

impl Game {
    fn get_up_from(&mut self, origin: ConnectionId) {
        if let Some((level, Some(vehicle))) = self.player(origin).map(|player| (player.level_index(), player.vehicle())) {
            self.got_up(level, vehicle);
        }
    }

    fn got_up(&mut self, level: usize, vehicle: i32) {
        let Some(Effect::Sound(sound, source)) = self.entities[level].get(vehicle).filter(|carrier| is_cushion(carrier) && !carrier.removed).and_then(|carrier| cushion_sound(carrier, GET_UP_SOUND)) else {
            return;
        };
        self.play_footstep(level, &sound, source, None);
    }
}
