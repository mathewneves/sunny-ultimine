//! World outline of the blocks the current Ultimine selection will mine.

use mod_api::{SubmitCustomGeometryEvent, WorldDepth, WorldLine};
use sunny_ultimine_core::outline::extract_merged_edges;

use crate::state::ModState;

/// Outward inflation of each block box, as Ultimine's `ShapeMerger` uses.
const INFLATE: f64 = 0.005;

/// Draws the merged outline: solid depth-tested lines plus faint see-through lines.
pub fn on_submit_custom_geometry(state: &ModState, event: &mut SubmitCustomGeometryEvent<'_>) {
    let batch = {
        let mut cli = state.client();
        if !(cli.ultimine_key_pressed && cli.can_ultimine) || cli.shape_blocks.is_empty() {
            return;
        }
        if cli.edges_dirty {
            cli.cached_edges = extract_merged_edges(&cli.shape_blocks, INFLATE);
            cli.edges_dirty = false;
        }
        let edges = &cli.cached_edges;
        let mut batch: Vec<WorldLine> = edges
            .iter()
            .map(|e| WorldLine::new(e.from, e.to, 0xFFFF_FFFF, 2.0, WorldDepth::Tested))
            .collect();
        let alpha = cli.config.preview_line_alpha;
        if alpha > 0 {
            let color = (u32::from(alpha) << 24) | 0x00FF_FFFF;
            batch.extend(
                edges
                    .iter()
                    .map(|e| WorldLine::new(e.from, e.to, color, 1.0, WorldDepth::ThroughWalls)),
            );
        }
        batch
    };
    if !batch.is_empty() {
        // A refused batch (a non-finite edge) just skips this frame's outline.
        let _ = event.draw.lines(&batch);
    }
}
