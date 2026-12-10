use calcite_data::BlockState;
use calcite_lighting::{ChunkSkyLightSources, LevelLightEngine, LightChunkGetter, LightLayer, has_different_light_properties};
use calcite_world::{Chunk, Section};

use super::tasks::Task;
use super::view::ChunkView;
use crate::world::{Level, Slot};
use crate::world::blocks::Pos;

#[derive(Default)]
pub struct LightEdits {
    sections: Vec<(Pos, bool)>,
    blocks: Vec<Pos>,
}

pub fn light_edits(before: &[Section], after: &Chunk) -> LightEdits {
    let mut edits = LightEdits::default();
    let min_section = after.min_y >> 4;
    for (index, (old, new)) in before.iter().zip(&after.sections).enumerate() {
        let (was_empty, empty) = (old.has_only_air(), new.has_only_air());
        if was_empty && empty {
            continue;
        }
        let section_y = min_section + index as i32;
        if was_empty != empty {
            edits.sections.push(([after.x, section_y, after.z], empty));
        }
        let (mut old_ids, mut new_ids) = ([0; 4096], [0; 4096]);
        old.blocks.unpack_into(&mut old_ids);
        new.blocks.unpack_into(&mut new_ids);
        for (slot, (&old_id, &new_id)) in old_ids.iter().zip(&new_ids).enumerate() {
            if old_id != new_id && has_different_light_properties(state(old_id), state(new_id)) {
                let (x, y, z) = ((slot & 15) as i32, (slot >> 8) as i32, (slot >> 4 & 15) as i32);
                edits.blocks.push([after.x * 16 + x, section_y * 16 + y, after.z * 16 + z]);
            }
        }
    }
    edits
}

fn state(id: u32) -> BlockState {
    u16::try_from(id).ok().and_then(BlockState::from_id).unwrap_or(BlockState::AIR)
}

impl Level {
    pub(in crate::world) fn light_generated(&mut self, pos: (i32, i32), held: bool) {
        if held {
            self.light.held.insert(pos);
        }
        self.light_loaded(pos.0, pos.1);
    }

    pub(in crate::world) fn light_blocks_settled(&mut self, pos: (i32, i32)) {
        if self.light.is_initialized(pos) {
            self.light.initialized.push(pos);
        }
    }

    pub(in crate::world) fn light_step(&mut self, pos: (i32, i32)) {
        self.light.held.remove(&pos);
        self.light.initialized.push(pos);
        self.update_light();
    }

    pub(in crate::world) fn lend_light(&mut self, pos: (i32, i32), chunk: &Chunk) {
        if self.light.status.contains_key(&pos) {
            self.light.lent.insert(pos, chunk.sections.clone());
        }
    }

    pub(in crate::world) fn unlend_light(&mut self, pos: (i32, i32)) {
        self.light.lent.remove(&pos);
    }

    pub(in crate::world) fn light_returned(&mut self, pos: (i32, i32), edits: LightEdits) {
        self.unlend_light(pos);
        if !self.light.status.contains_key(&pos) {
            return;
        }
        if let Some(proto) = self.protos.get(&pos) {
            let mut sources = ChunkSkyLightSources::new(self.dimension_type.min_y);
            sources.fill_from(&ChunkView::of(&proto.chunk));
            self.light.sources.insert(pos, sources);
        }
        for (section, empty) in edits.sections {
            self.submit_light(Task::SectionStatus(section, empty));
        }
        for block in edits.blocks {
            self.submit_light(Task::CheckBlock(block));
        }
        self.sync_light();
        self.light.initialized.push(pos);
    }

    pub(in crate::world) fn forget_light(&mut self, pos: (i32, i32)) {
        self.unlend_light(pos);
        self.light.held.remove(&pos);
        self.light.sources.remove(&pos);
        if self.light.status.remove(&pos).is_some() {
            self.submit_light(Task::Forget(pos));
        }
    }

    pub(in crate::world) fn sync_column_light(&mut self, pos: (i32, i32)) {
        if self.light.status.contains_key(&pos) {
            self.light.dirty.column(pos);
            self.sync_light();
        }
    }

    pub(super) fn has_light_blocks(&self, pos: (i32, i32)) -> bool {
        matches!(self.chunks.get(&pos), Some(Slot::Loaded { .. })) || self.protos.contains_key(&pos)
    }
}

pub(super) fn forget(engine: &mut LevelLightEngine, chunks: &impl LightChunkGetter, x: i32, z: i32) {
    engine.retain_data(x, z, false);
    engine.set_light_enabled(chunks, x, z, false);
    for section_y in engine.min_light_section()..engine.max_light_section() {
        for layer in [LightLayer::Block, LightLayer::Sky] {
            engine.queue_section_data(layer, x, section_y, z, None);
        }
    }
    let min_section = engine.min_section_y();
    for section_y in min_section..min_section + engine.section_count() {
        engine.update_section_status(x, section_y, z, true);
    }
}
