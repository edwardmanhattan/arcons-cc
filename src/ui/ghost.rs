//! The drawing half of a **prediction ghost** (#335).
//!
//! A ghost is the hull's own mark — the NATO symbol far out, its photograph close in — drawn in
//! the ghost's gray at part opacity. It is a different *fact*, not a different hull: it carries no
//! press handler, no role of a button, no heading tick, no accuracy ring and no provenance dot. A
//! hand that presses where a ghost sits selects nothing; the measured mark beside it is the only
//! thing on the wall you can open a card for (`INV-10`, `INV-13`).
//!
//! The frame is the pane's own frame, the same one `markers::layer` uses, so a ghost projects
//! against its pane and nowhere else (`INV-04`). The marks are placed by `markers::place_ghosts`;
//! this module only draws what it is handed.

use rune::{El, el};

use crate::map::geometry::Rendered;
use crate::tokens;
use crate::units::mark::Mark;
use crate::verb::ViewId;

use super::markers::{GLYPH, Pictures, PlacedGhost};

/// The ghosts of one pane, under that pane's real markers.
///
/// An empty `placed` still yields an element, but no child: the element tree gains nothing to draw,
/// so every capture taken before #335 keeps its bytes.
pub fn layer(
    placed: &[PlacedGhost],
    frame: &Rendered,
    scale: f32,
    pictures: &Pictures,
    pane: ViewId,
) -> El {
    let scale = if scale > 0.0 { f64::from(scale) } else { 1.0 };
    let mut layer = el()
        .key(format!("ghosts-{pane}"))
        .w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .size(
            frame.width as f32 / scale as f32,
            frame.height as f32 / scale as f32,
        );
    for ghost in placed {
        layer = layer.child(mark(ghost, scale, pictures, pane));
    }
    layer
}

/// One ghost's mark, at its projected point.
///
/// For a picture the mark is borrowed from the hull itself: the same length, beam and rotation
/// `units::mark` chose, not a symbol invented for a prediction. A picture still decoding falls
/// back to the gray symbol, exactly as a live mark does (#51).
fn mark(ghost: &PlacedGhost, scale: f64, pictures: &Pictures, pane: ViewId) -> El {
    let x = (ghost.x / scale) as f32;
    let y = (ghost.y / scale) as f32;
    let key = format!("ghost-{pane}-{}", ghost.id_unit);
    match ghost.mark {
        Mark::Picture {
            length_pt,
            beam_pt,
            rotation,
            ..
        } => match pictures.ready(ghost.id_unit) {
            Some(image) => el()
                .key(key)
                .absolute(x - length_pt / 2.0, y - beam_pt / 2.0)
                .size(length_pt, beam_pt)
                .pixels_fit(image.pixels(), rune::SurfaceFit::Fill)
                .rotate(rotation.to_radians())
                // The pinned Rune has no desaturation filter: a tint recolours the image's alpha
                // mask, which is what makes this a flat gray silhouette rather than another ship.
                .pixels_tint(tokens::ghost_ink())
                .opacity(tokens::GHOST_OPACITY)
                .label(ghost.label.clone()),
            None => symbol(ghost, x, y, key),
        },
        Mark::Symbol => symbol(ghost, x, y, key),
    }
}

fn symbol(ghost: &PlacedGhost, x: f32, y: f32, key: String) -> El {
    super::symbol::ghost_mark(GLYPH)
        .key(key)
        .absolute(x - GLYPH / 2.0, y - GLYPH / 2.0)
        .opacity(tokens::GHOST_OPACITY)
        .label(ghost.label.clone())
}
