use std::collections::BTreeSet;

use super::players::{PlayerTickets, TicketChange};
use super::{ChunkMap, ChunkPos, Readiness};

const MAX_IN_EXECUTION: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Throttled {
    Moved(ChunkPos, u8),
    Released(ChunkPos),
    Submitted(ChunkPos, u8),
}

#[derive(Default)]
pub struct Throttle {
    queue: BTreeSet<(u8, u64, ChunkPos)>,
    queued: crate::world::pos_hash::PosMap<ChunkPos, (u8, u64)>,
    in_execution: crate::world::pos_hash::PosSet<ChunkPos>,
    awaiting: Vec<ChunkPos>,
    next: u64,
    awake: bool,
}

impl Throttle {
    pub fn dispatch(&mut self, events: Vec<Throttled>, sees: impl Fn(ChunkPos) -> bool) -> Vec<TicketChange> {
        let mut changes = Vec::new();
        for event in events {
            match event {
                Throttled::Moved(pos, level) => self.resort(pos, level),
                Throttled::Released(pos) => {
                    self.unqueue(pos);
                    self.release(pos);
                    changes.push(TicketChange::Remove(pos, PlayerTickets::loading_ticket()));
                    self.wake(&sees, &mut changes);
                }
                Throttled::Submitted(pos, level) => {
                    self.submit(pos, level);
                    self.wake(&sees, &mut changes);
                }
            }
        }
        changes
    }

    fn wake(&mut self, sees: &impl Fn(ChunkPos) -> bool, changes: &mut Vec<TicketChange>) {
        if self.awake {
            return;
        }
        while self.in_execution.len() < MAX_IN_EXECUTION
            && let Some(pos) = self.pop()
        {
            if sees(pos) {
                self.execute(pos);
                changes.push(TicketChange::Add(pos, PlayerTickets::loading_ticket()));
                self.awake = true;
                return;
            }
        }
    }

    pub fn take(&mut self, sees: impl Fn(ChunkPos) -> bool) -> Vec<ChunkPos> {
        let mut taken = Vec::new();
        while self.in_execution.len() < MAX_IN_EXECUTION
            && let Some(pos) = self.pop()
        {
            if sees(pos) {
                self.execute(pos);
                taken.push(pos);
            }
        }
        self.awake = false;
        taken
    }

    fn pop(&mut self) -> Option<ChunkPos> {
        let (_, _, pos) = self.queue.pop_first()?;
        self.queued.remove(&pos);
        Some(pos)
    }

    fn execute(&mut self, pos: ChunkPos) {
        self.in_execution.insert(pos);
        self.awaiting.push(pos);
    }

    pub fn awaiting(&self) -> &[ChunkPos] {
        &self.awaiting
    }

    pub fn has_queued(&self) -> bool {
        !self.queue.is_empty()
    }

    pub fn release(&mut self, pos: ChunkPos) {
        self.in_execution.remove(&pos);
        self.awaiting.retain(|&other| other != pos);
    }

    fn resort(&mut self, pos: ChunkPos, level: u8) {
        if self.unqueue(pos) {
            self.submit(pos, level);
        }
    }

    fn submit(&mut self, pos: ChunkPos, level: u8) {
        if self.queued.contains_key(&pos) {
            return;
        }
        self.next += 1;
        self.queue.insert((level, self.next, pos));
        self.queued.insert(pos, (level, self.next));
    }

    fn unqueue(&mut self, pos: ChunkPos) -> bool {
        let Some((level, order)) = self.queued.remove(&pos) else {
            return false;
        };
        self.queue.remove(&(level, order, pos));
        true
    }
}

impl ChunkMap {
    pub fn release_player_tickets(&mut self) {
        let staged = std::mem::take(&mut self.staged_throttle);
        let players = &self.players;
        let changes = self.throttle.dispatch(staged, |pos| players.sees(pos));
        self.apply_now(changes);
        self.take_throttled();
    }

    pub(super) fn take_throttled(&mut self) {
        let players = &self.players;
        let taken = self.throttle.take(|pos| players.sees(pos));
        let added = taken.into_iter().map(|pos| TicketChange::Add(pos, PlayerTickets::loading_ticket())).collect();
        self.apply_now(added);
    }

    pub(super) fn release_settled(&mut self) -> bool {
        let settled: Vec<ChunkPos> = self
            .throttle
            .awaiting()
            .iter()
            .copied()
            .filter(|&pos| self.reached_entity_ticking(pos) || self.range_readiness(pos, 2) == Readiness::Unavailable)
            .collect();
        for &pos in &settled {
            self.throttle.release(pos);
        }
        !settled.is_empty() && self.throttle.has_queued()
    }
}
