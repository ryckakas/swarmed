//! The menu bar icon's frames (#699): the sac, alone while nothing runs, and with the brood
//! circling it while anything does, as the sidebar draws them (`StatusMark.tsx`).
//!
//! - **Drawn here, in code,** as RGBA, so the app carries no image file for the icon and links no
//!   image crate.
//! - **36 pixels wide and 44 high, with the drawing in the middle 36 rows,** to be shown 18 points
//!   wide at two pixels per point. Tauri's `Image` cannot say how many pixels it has per point, and
//!   the menu bar gives an icon one point per pixel, but scales one down to 22 points that is
//!   taller (`MAX_ICON_HEIGHT` in tray-icon). At 44 high that halves it exactly. Without the empty
//!   rows it would be shown 22 points wide, larger than it is meant and with softer edges.
//! - **Black with alpha only:** the menu bar takes each frame as a template and draws it in its
//!   own colour, light or dark, and inverted while the menu is open.
//! - **Smooth edges at any scale:** a pixel's alpha is how much of it a shape covers, judged by
//!   the distance from its centre to the shape's edge.
//! - **The brood** is three beads in a row on an orbit clear of the sac, the first the largest
//!   and the last the faintest, as the sidebar's grub is (`broodBeads` in `inBackground.ts`). A
//!   frame moves it a twelfth of a turn on.
//! - **Drawn once**, the first time they are asked for, and kept.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use tauri::image::Image;

/// How wide and how tall each frame is, in pixels: twice the points it is shown at.
const WIDTH: u16 = 36;
const HEIGHT: u16 = 44;

/// How many frames a whole turn of the brood takes.
pub(crate) const TURN: usize = 12;

/// The frames' centre, in pixels from the left and from the top.
const CENTRE: (f32, f32) = (18.0, 22.0);

/// The sac: the radius of its ring's middle, and half the ring's width, in pixels.
const SAC_RADIUS: f32 = 8.0;
const SAC_HALF_WIDTH: f32 = 1.75;

/// The radius of the brood's orbit, in pixels: its beads stay clear of the sac and inside the
/// frame.
const ORBIT: f32 = 14.5;

/// The brood's beads, first to last: how far each is behind the first, in turns, its radius in
/// pixels, and how strongly it is drawn.
const BEADS: [Bead; 3] = [
    Bead {
        behind: 0.0,
        radius: 2.5,
        strength: 1.0,
    },
    Bead {
        behind: 0.085,
        radius: 2.0,
        strength: 0.8,
    },
    Bead {
        behind: 0.165,
        radius: 1.5,
        strength: 0.55,
    },
];

/// One bead of the brood.
#[derive(Debug, Clone, Copy)]
struct Bead {
    behind: f32,
    radius: f32,
    strength: f32,
}

/// Every frame, drawn.
#[derive(Debug)]
struct Frames {
    still: Vec<u8>,
    turning: Vec<Vec<u8>>,
}

/// The frames, drawn the first time they are asked for.
fn frames() -> &'static Frames {
    static FRAMES: OnceLock<Frames> = OnceLock::new();
    FRAMES.get_or_init(|| Frames {
        still: drawn(None),
        turning: (0..TURN).map(|step| drawn(Some(turn_at(step)))).collect(),
    })
}

/// The frame for while nothing runs: the sac alone.
pub(crate) fn still() -> Image<'static> {
    image(&frames().still)
}

/// The frame `step` twelfths of a turn into the brood's circling, counted from any step.
pub(crate) fn turning(step: usize) -> Image<'static> {
    image(&frames().turning[step % TURN])
}

/// A frame's pixels as Tauri takes them.
fn image(rgba: &'static [u8]) -> Image<'static> {
    Image::new(rgba, WIDTH.into(), HEIGHT.into())
}

/// How far round the first bead is at `step`, in turns.
fn turn_at(step: usize) -> f32 {
    let step = u16::try_from(step % TURN).map_or(0.0, f32::from);
    let whole = u16::try_from(TURN).map_or(1.0, f32::from);
    step / whole
}

/// A frame: the sac, and the brood with its first bead `turn` round from the top, clockwise,
/// where there is one.
fn drawn(turn: Option<f32>) -> Vec<u8> {
    let mut rgba = Vec::new();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let at = (f32::from(x) + 0.5, f32::from(y) + 0.5);
            let shown = covered_by_sac(at).max(turn.map_or(0.0, |turn| covered_by_brood(at, turn)));
            rgba.extend_from_slice(&[0, 0, 0, alpha(shown)]);
        }
    }
    rgba
}

/// How much of the pixel centred `at` the sac's ring covers, from 0 to 1.
fn covered_by_sac(at: (f32, f32)) -> f32 {
    let from_centre = (at.0 - CENTRE.0).hypot(at.1 - CENTRE.1);
    covered((from_centre - SAC_RADIUS).abs() - SAC_HALF_WIDTH)
}

/// How much of the pixel centred `at` the brood covers, its first bead `turn` round, each bead
/// as strongly as it is drawn.
fn covered_by_brood(at: (f32, f32), turn: f32) -> f32 {
    BEADS
        .iter()
        .map(|bead| {
            let angle = (turn - bead.behind) * TAU;
            let centre = (
                CENTRE.0 + ORBIT * angle.sin(),
                CENTRE.1 - ORBIT * angle.cos(),
            );
            let from_centre = (at.0 - centre.0).hypot(at.1 - centre.1);
            covered(from_centre - bead.radius) * bead.strength
        })
        .fold(0.0, f32::max)
}

/// How much of a pixel a shape covers, from how far its centre is outside the shape's edge, in
/// pixels: inside by half a pixel or more, all of it; outside by as much, none.
fn covered(outside: f32) -> f32 {
    (0.5 - outside).clamp(0.0, 1.0)
}

/// A coverage from 0 to 1 as an alpha from 0 to 255.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped to 0..=255 first, so the cast loses nothing but the fraction rounded off"
)]
fn alpha(coverage: f32) -> u8 {
    (coverage * 255.0).round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The alpha of each pixel of a frame.
    fn alphas(frame: &Image<'_>) -> Vec<u8> {
        frame.rgba().chunks(4).map(|pixel| pixel[3]).collect()
    }

    /// The alpha at pixel (`x`, `y`).
    fn alpha_at(frame: &Image<'_>, x: usize, y: usize) -> u8 {
        alphas(frame)[y * 36 + x]
    }

    #[test]
    fn every_frame_is_twice_as_high_as_the_menu_bar_shows_an_icon_so_it_is_halved_exactly() {
        for frame in std::iter::once(still()).chain((0..TURN).map(turning)) {
            // 22 points is the tallest the menu bar shows an icon. At any other height than 44 the
            // icon would be shown at another size than 18 points wide.
            assert_eq!((frame.width(), frame.height()), (36, 2 * 22));
            assert_eq!(frame.rgba().len(), 36 * 44 * 4);
        }
    }

    #[test]
    fn the_rows_above_and_below_the_drawing_are_empty_in_every_frame() {
        for frame in std::iter::once(still()).chain((0..TURN).map(turning)) {
            let alphas = alphas(&frame);
            let (above, below) = (&alphas[..4 * 36], &alphas[40 * 36..]);
            assert!(above.iter().chain(below).all(|alpha| *alpha == 0));
        }
    }

    #[test]
    fn only_the_alpha_varies_so_the_menu_bar_can_draw_it_in_its_own_colour() {
        for frame in std::iter::once(still()).chain((0..TURN).map(turning)) {
            let coloured = frame.rgba().chunks(4).any(|pixel| pixel[..3] != [0, 0, 0]);
            assert!(!coloured, "a frame has colour in it");
        }
    }

    #[test]
    fn the_sac_is_a_ring_with_smooth_edges() {
        let frame = still();
        // On the ring, inside it and outside it, along the middle row.
        assert_eq!(alpha_at(&frame, 26, 22), 255);
        assert_eq!(alpha_at(&frame, 18, 22), 0);
        assert_eq!(alpha_at(&frame, 34, 22), 0);
        let edges = alphas(&frame)
            .iter()
            .filter(|a| **a > 0 && **a < 255)
            .count();
        assert!(
            edges > 20,
            "the ring's edges are smoothed: {edges} pixels in between"
        );
    }

    #[test]
    fn the_still_frame_has_no_brood() {
        let still = alphas(&still());
        let beyond_the_sac = (0..36 * 44_usize)
            .filter(|i| {
                let (x, y) = (i % 36, i / 36);
                let (dx, dy) = (x.abs_diff(18), y.abs_diff(22));
                dx * dx + dy * dy > 12 * 12
            })
            .any(|i| still[i] > 0);
        assert!(!beyond_the_sac, "nothing is drawn beyond the sac");
    }

    #[test]
    fn the_running_frames_add_the_brood_and_each_differs_from_the_next() {
        let still = still();
        let first = turning(0);
        // The first bead stands straight above the centre, on the orbit, clear of the sac.
        assert_eq!(alpha_at(&first, 18, 7), 255);
        assert_eq!(alpha_at(&still, 18, 7), 0);
        assert_eq!(alpha_at(&first, 18, 10), 0, "a gap between brood and sac");
        let frames: Vec<Vec<u8>> = (0..TURN).map(|step| alphas(&turning(step))).collect();
        for (step, frame) in frames.iter().enumerate() {
            assert_ne!(*frame, alphas(&still), "frame {step} has a brood");
            assert_ne!(*frame, frames[(step + 1) % TURN], "frame {step} moves on");
        }
        assert_eq!(
            alphas(&turning(TURN)),
            frames[0],
            "a whole turn comes back round"
        );
    }
}
