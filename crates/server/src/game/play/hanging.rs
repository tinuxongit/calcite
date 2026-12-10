use crate::outbox::Outbox;
use calcite_items::ItemStack;
use calcite_protocol::play::{BlockHit, UseItemOnRequest};


use super::PlayListener;
use super::block_item::Used;
use crate::game::Shared;
use crate::game::entities::Entity;

#[derive(Default)]
pub struct EntityPlan {
    pub on_walls_only: bool,
    pub candidate: Option<Entity>,
    pub placed: Option<Entity>,
    pub hatched_at: Option<([i32; 3], ItemStack)>,
    pub blocked: bool,
}

impl PlayListener {
    pub(super) fn place_hanging(&mut self, stack: &mut ItemStack, hit: BlockHit, plan: &mut EntityPlan, shared: &mut Shared) -> Used {
        let pos = hit.direction.relative(hit.pos);
        let level = &shared.world.levels[self.level];
        let allowed = if plan.on_walls_only { hit.direction.is_horizontal() } else { pos[1] >= level.min_y() && pos[1] <= level.max_y() };
        if !allowed {
            return Used::Fail;
        }
        let id = shared.next_entity_id();
        let Some(mut entity) = plan.candidate.take() else {
            return Used::Consume;
        };
        entity.id = id;
        plan.placed = Some(entity);
        stack.count -= 1;
        Used::Success { to_self: false }
    }

    pub(super) fn place_planned(&mut self, stack: &mut ItemStack, plan: &mut EntityPlan, shared: &mut Shared) -> Used {
        let Some(mut entity) = plan.candidate.take() else {
            return Used::Fail;
        };
        entity.id = shared.next_entity_id();
        if plan.blocked {
            return Used::Fail;
        }
        plan.placed = Some(entity);
        stack.count -= 1;
        Used::Success { to_self: false }
    }

    pub fn resend_used_blocks(&mut self, request: &UseItemOnRequest, commands: &Outbox, shared: &Shared) {
        let level = &shared.world.levels[self.level];
        let pos = request.hit.pos;
        self.resend_block(commands, level, pos);
        self.resend_block(commands, level, request.hit.direction.relative(pos));
    }
}
