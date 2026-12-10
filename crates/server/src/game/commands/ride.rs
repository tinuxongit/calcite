use super::super::Game;
use super::super::entities::could_accept_passenger;
use super::super::entities::mob::{self, nether::{is_piglin, piglin_seat}};
use super::super::mounting::Mount;
use super::super::text::Text;
use super::arguments::entity;
use super::message::{CommandError, failure};
use super::{Ctx, Executor, Target};
use crate::messages::ConnectionId;

const TARGET: &str = "target";
const VEHICLE: &str = "vehicle";

pub const EXECUTORS: &[(&str, Executor)] = &[("ride target mount vehicle", mount), ("ride target dismount", dismount)];

fn mount(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let target = game.get_entity(entity(context, TARGET), &context.source)?;
    let vehicle = game.get_entity(entity(context, VEHICLE), &context.source)?;
    if let Some(current) = vehicle_of(game, target) {
        let names = vec![game.display_name_of(target), game.display_name_of(current)];
        return Err(failure("commands.ride.already_riding", names));
    }
    let Target::Entity(vehicle_level, carrier) = vehicle else {
        return Err(failure("commands.ride.mount.failure.cant_ride_players", Vec::new()));
    };
    let rider = match target {
        Target::Player(connection) => return mount_player(game, context, connection, (vehicle_level, carrier)),
        Target::Entity(level, rider) => (level, rider),
    };
    mount_entity(game, context, rider, (vehicle_level, carrier))
}

fn mount_entity(game: &mut Game, context: &Ctx, (level, rider): (usize, i32), (vehicle_level, carrier): (usize, i32)) -> Result<i32, CommandError> {
    if carries(game, level, rider, carrier) {
        return Err(failure("commands.ride.mount.failure.loop", Vec::new()));
    }
    if level != vehicle_level {
        return Err(failure("commands.ride.mount.failure.wrong_dimension", Vec::new()));
    }
    let names = vec![game.display_name_of(Target::Entity(level, rider)), game.display_name_of(Target::Entity(level, carrier))];
    let baby_piglin = game.entities[level].get(rider).is_some_and(|entity| is_piglin(entity) && mob::state(entity).is_some_and(|mob| mob.baby()));
    let seat = piglin_seat(&game.entities[level], baby_piglin, carrier);
    if !accepts_riders(game, level, seat) {
        return Err(failure("commands.ride.mount.failure.generic", names));
    }
    game.entities[level].start_riding(rider, seat);
    game.ghast_riders_changed(level, seat, Some(rider));
    if let Some(at) = game.entities[level].member_or_limb(seat).map(|entity| entity.body.position) {
        game.started_riding(level, rider, seat, at);
    }
    game.send_success(&context.source, || Text::translatable("commands.ride.mount.success", names).into_tag(), true);
    Ok(1)
}

fn mount_player(game: &mut Game, context: &Ctx, connection: ConnectionId, (level, vehicle): (usize, i32)) -> Result<i32, CommandError> {
    let (target, carrier) = (Target::Player(connection), Target::Entity(level, vehicle));
    if game.player(connection).is_some_and(|player| player.level_index() != level) {
        return Err(failure("commands.ride.mount.failure.wrong_dimension", Vec::new()));
    }
    let names = vec![game.display_name_of(target), game.display_name_of(carrier)];
    if !game.start_player_riding(connection, vehicle, Mount::Command) {
        return Err(failure("commands.ride.mount.failure.generic", names));
    }
    game.send_success(&context.source, || Text::translatable("commands.ride.mount.success", names).into_tag(), true);
    Ok(1)
}

fn accepts_riders(game: &Game, level: usize, carrier: i32) -> bool {
    game.entities[level].member_or_limb(carrier).is_some_and(|entity| entity.definition().serialize && could_accept_passenger(entity))
}

fn dismount(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let target = game.get_entity(entity(context, TARGET), &context.source)?;
    let Some(vehicle) = vehicle_of(game, target) else {
        return Err(failure("commands.ride.not_riding", vec![game.display_name_of(target)]));
    };
    match (target, vehicle) {
        (Target::Player(connection), _) => game.stop_player_riding(connection),
        (Target::Entity(level, rider), Target::Entity(_, carrier)) => game.dismount_entity(level, rider, carrier),
        (Target::Entity(..), Target::Player(_)) => {}
    }
    let names = vec![game.display_name_of(target), game.display_name_of(vehicle)];
    game.send_success(&context.source, || Text::translatable("commands.ride.dismount.success", names).into_tag(), true);
    Ok(1)
}

fn vehicle_of(game: &Game, target: Target) -> Option<Target> {
    match target {
        Target::Player(connection) => {
            let player = game.player(connection)?;
            Some(Target::Entity(player.level_index(), player.vehicle()?))
        }
        Target::Entity(level, id) => Some(Target::Entity(level, game.entities[level].member_or_limb(id)?.vehicle?)),
    }
}

fn carries(game: &Game, level: usize, root: i32, wanted: i32) -> bool {
    if root == wanted {
        return true;
    }
    let passengers = game.entities[level].member_or_limb(root).map(|entity| entity.passengers.clone()).unwrap_or_default();
    passengers.into_iter().any(|passenger| carries(game, level, passenger, wanted))
}
