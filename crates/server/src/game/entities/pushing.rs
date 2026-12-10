use calcite_data::game_rule_ids::MAX_ENTITY_CRAMMING;
use calcite_random::RandomSource;

use super::entity::{Behavior, Entity};
use super::leash::alive;
use super::{Entities, mob};
use crate::game::play::body::{Grip, Place};
use crate::game::play::chunk_of;
use crate::game::scoreboard::{CollisionRule, Scoreboard, Team};
use crate::physics::{Aabb, Dimensions};
use crate::world::World;

const MIN_PUSH_DISTANCE: f32 = 0.01;
const PUSH_SCALE: f32 = 0.05;
const CRAMMING_CHANCE: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Receiver {
    Living { sleeping: bool },
    Boat,
    Minecart,
    Shulker,
    Inert,
}

#[derive(Clone, Debug)]
pub struct Pushee {
    pub id: i32,
    pub kind: usize,
    pub position: [f64; 3],
    pub area: Aabb,
    pub width: f32,
    pub root: i32,
    pub no_physics: bool,
    pub vehicle: bool,
    pub passenger: bool,
    pub pushable: bool,
    pub spectator: bool,
    pub living: bool,
    pub receiver: Receiver,
    pub team: Option<String>,
}

#[derive(Clone, Copy)]
pub struct Bulk {
    kind: usize,
    position: [f64; 3],
    area: Aabb,
    size: Dimensions,
    no_physics: bool,
    vehicle: bool,
    passenger: bool,
    pushability: Pushability,
    living: bool,
    receiver: Receiver,
}

#[derive(Clone, Copy)]
enum Pushability {
    Fixed(bool),
    Living(Grip),
}

impl Bulk {
    pub fn of(entity: &Entity) -> Bulk {
        let size = entity.size();
        Bulk {
            kind: entity.kind,
            position: entity.body.position,
            area: entity.bounding_box_sized(size),
            size,
            no_physics: entity.no_physics,
            vehicle: !entity.passengers.is_empty(),
            passenger: entity.vehicle.is_some(),
            pushability: pushability(entity),
            living: living(entity),
            receiver: receiver(entity),
        }
    }

    fn pushable(&self, entity: &Entity, world: &World, level: usize) -> bool {
        match self.pushability {
            Pushability::Fixed(pushable) => pushable,
            Pushability::Living(grip) => living_pushable(entity, world, level, self.size, grip),
        }
    }
}

pub struct Pusher {
    pub id: i32,
    pub root: i32,
    pub team: Option<String>,
}

impl Pushee {
    pub fn pusher(&self) -> Pusher {
        Pusher { id: self.id, root: self.root, team: self.team.clone() }
    }
}

pub struct Crowd<'a> {
    pub store: &'a Entities,
    pub players: &'a [Pushee],
    pub board: &'a Scoreboard,
    pub world: &'a World,
    pub level: usize,
}

impl Crowd<'_> {
    pub fn entity(&self, entity: &Entity) -> Pushee {
        self.assemble(entity, Bulk::of(entity))
    }

    fn assemble(&self, entity: &Entity, bulk: Bulk) -> Pushee {
        Pushee {
            id: entity.id,
            kind: bulk.kind,
            position: bulk.position,
            area: bulk.area,
            width: bulk.size.width,
            root: self.root(entity),
            no_physics: bulk.no_physics,
            vehicle: bulk.vehicle,
            passenger: bulk.passenger,
            pushable: bulk.pushable(entity, self.world, self.level),
            spectator: false,
            living: bulk.living,
            receiver: bulk.receiver,
            team: self.team_name(entity),
        }
    }

    pub fn pusher(&self, entity: &Entity) -> Pusher {
        Pusher { id: entity.id, root: self.root(entity), team: self.team_name(entity) }
    }

    fn root(&self, entity: &Entity) -> i32 {
        entity.vehicle.map_or(entity.id, |vehicle| self.store.root_vehicle(vehicle))
    }

    fn team_name(&self, entity: &Entity) -> Option<String> {
        if self.board.team_count() == 0 {
            return None;
        }
        super::team_bond::mirrored_team(entity, self.store, &self.world.loot.scores)
    }

    pub fn pushee(&self, id: i32) -> Option<Pushee> {
        if self.store.has_player(id) {
            return self.players.iter().find(|player| player.id == id).cloned();
        }
        self.store.member_bulk(id).map(|(entity, bulk)| self.assemble(entity, bulk))
    }

    fn touching(&self, id: i32, area: &Aabb) -> Option<Pushee> {
        if self.store.has_player(id) {
            return self.players.iter().find(|player| player.id == id).filter(|player| player.area.intersects(area)).cloned();
        }
        self.store.member_bulk(id).filter(|(_, bulk)| bulk.area.intersects(area)).map(|(entity, bulk)| self.assemble(entity, bulk))
    }

    pub fn pushable_by(&self, pusher: &Pusher, area: &Aabb) -> Vec<Pushee> {
        let own = self.team(pusher.team.as_deref());
        if rule(own) == CollisionRule::Never {
            return Vec::new();
        }
        self.store
            .search_with_players(area)
            .into_iter()
            .filter(|id| *id != pusher.id)
            .filter_map(|id| self.touching(id, area))
            .filter(|other| !other.spectator && other.pushable && team_allows(own, self.team(other.team.as_deref())))
            .map(|mut other| {
                if other.root == pusher.id {
                    other.root = pusher.root;
                }
                other
            })
            .collect()
    }

    fn team(&self, name: Option<&str>) -> Option<&Team> {
        name.and_then(|name| self.board.team(name))
    }
}

pub fn team_name(board: &Scoreboard, name: impl FnOnce() -> String) -> Option<String> {
    if board.team_count() == 0 {
        return None;
    }
    board.team_of(&name()).map(|team| team.name.clone())
}

fn rule(team: Option<&Team>) -> CollisionRule {
    team.map_or(CollisionRule::Always, |team| team.collision_rule)
}

fn team_allows(own: Option<&Team>, theirs: Option<&Team>) -> bool {
    let (mine, their) = (rule(own), rule(theirs));
    if their == CollisionRule::Never {
        return false;
    }
    let same_team = own.is_some_and(|own| theirs.is_some_and(|theirs| theirs.name == own.name));
    if (mine == CollisionRule::PushOwnTeam || their == CollisionRule::PushOwnTeam) && same_team {
        return false;
    }
    mine != CollisionRule::PushOtherTeams && their != CollisionRule::PushOtherTeams || same_team
}

pub fn pushable(entity: &Entity, world: &World, level: usize) -> bool {
    Bulk::of(entity).pushable(entity, world, level)
}

fn pushability(entity: &Entity) -> Pushability {
    match &entity.behavior {
        Behavior::Mob(_) => match mob::overridden_pushable(entity) {
            Some(pushable) => Pushability::Fixed(pushable),
            None if mob::armor_stand(entity).is_some() || mob::is_bat(entity) || mob::warden_hidden(entity) || mob::creaking_frozen(entity) => Pushability::Fixed(false),
            None => Pushability::Living(mob::grip(entity)),
        },
        Behavior::Boat(_) | Behavior::Minecart(_) => Pushability::Fixed(true),
        _ => Pushability::Fixed(false),
    }
}

fn living_pushable(entity: &Entity, world: &World, level: usize, size: Dimensions, grip: Grip) -> bool {
    if !world.levels[level].chunk_map.in_entity_ticking_range(chunk_of(entity.body.position)) {
        return false;
    }
    let place = Place { world, level, size };
    alive(entity) && !entity.body.gripping(&place, grip)
}

fn living(entity: &Entity) -> bool {
    matches!(entity.behavior, Behavior::Mob(_))
}

fn receiver(entity: &Entity) -> Receiver {
    match entity.behavior {
        Behavior::Mob(_) if mob::is_shulker(entity) => Receiver::Shulker,
        Behavior::Mob(_) => Receiver::Living { sleeping: super::mob_sleep::is_sleeping(entity) },
        Behavior::Boat(_) => Receiver::Boat,
        Behavior::Minecart(_) => Receiver::Minecart,
        _ => Receiver::Inert,
    }
}

pub fn shove(target: &Pushee, pusher: &Pushee) -> [Option<[f64; 3]>; 2] {
    if target.receiver == Receiver::Shulker {
        return [None, None];
    }
    let [on_target, on_pusher] = shove_body(target, pusher);
    [on_target, on_pusher.filter(|_| pusher.receiver != Receiver::Shulker)]
}

fn shove_body(target: &Pushee, pusher: &Pushee) -> [Option<[f64; 3]>; 2] {
    if target.receiver == Receiver::Minecart {
        return shove_cart(target, pusher);
    }
    let accepts = match target.receiver {
        Receiver::Living { sleeping } => !sleeping,
        Receiver::Boat if pusher.receiver == Receiver::Boat => pusher.area.min[1] < target.area.max[1],
        Receiver::Boat => pusher.area.min[1] <= target.area.min[1],
        Receiver::Minecart | Receiver::Shulker | Receiver::Inert => true,
    };
    if !accepts || target.root == pusher.root || target.no_physics || pusher.no_physics {
        return [None, None];
    }
    let Some([x, _, z]) = impulse(target.position, pusher.position) else {
        return [None, None];
    };
    [
        (!target.vehicle && target.pushable).then_some([-x, 0.0, -z]),
        (!pusher.vehicle && pusher.pushable).then_some([x, 0.0, z]),
    ]
}

fn shove_cart(target: &Pushee, pusher: &Pushee) -> [Option<[f64; 3]>; 2] {
    if pusher.receiver == Receiver::Minecart || target.no_physics || pusher.no_physics || pusher.root == target.id {
        return [None, None];
    }
    let Some([on_target, on_pusher]) = super::minecart::cart_shove(&super::minecart::Cart::at(target.position), pusher.position, None, false) else {
        return [None, None];
    };
    [on_target.and_then(|change| change.add), on_pusher.and_then(|change| change.add)]
}

fn impulse(from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]> {
    let (mut x, mut z) = (to[0] - from[0], to[2] - from[2]);
    let mut distance = x.abs().max(z.abs());
    if distance < f64::from(MIN_PUSH_DISTANCE) {
        return None;
    }
    distance = distance.sqrt();
    x /= distance;
    z /= distance;
    let strength = (1.0 / distance).min(1.0);
    x *= strength;
    z *= strength;
    Some([x * f64::from(PUSH_SCALE), 0.0, z * f64::from(PUSH_SCALE)])
}

pub fn crammed(random: &mut impl RandomSource, pushed: &[Pushee], world: &World) -> bool {
    let limit = i64::from(world.rules.int(MAX_ENTITY_CRAMMING));
    if limit <= 0 || (pushed.len() as i64) < limit || random.next_int_bounded(CRAMMING_CHANCE) != 0 {
        return false;
    }
    pushed.iter().filter(|other| !other.passenger).count() as i64 > limit - 1
}

pub struct Shoves {
    pub on_targets: Vec<(i32, [f64; 3])>,
    pub on_pusher: Vec<[f64; 3]>,
}

pub fn shoves(pusher: &Pushee, pushed: &[Pushee]) -> Shoves {
    let mut shoves = Shoves { on_targets: Vec::new(), on_pusher: Vec::new() };
    for target in pushed {
        let [to_target, to_pusher] = shove(target, pusher);
        shoves.on_targets.extend(to_target.map(|impulse| (target.id, impulse)));
        shoves.on_pusher.extend(to_pusher);
    }
    shoves
}
