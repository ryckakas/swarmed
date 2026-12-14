//! The menu bar icon's frames (#699): the sac, alone while nothing runs, and with the brood
//! circling it while anything does, as the sidebar draws them (`StatusMark.tsx`).
//!
//! - **Drawn here, in code,** as 36×36 RGBA, 18 points at twice the pixels, so the app carries
//!   no image file for the icon and links no image crate.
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

/// How wide and tall each frame is, in pixels.
pub(crate) const SIZE: u32 = 36;

/// How many frames a whole turn of the brood takes.
pub(crate) const TURN: usize = 12;

/// The frames' centre, in pixels from the top left.
const CENTRE: f32 = 18.0;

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
    Image::new(&frames().still, SIZE, SIZE)
}

/// The frame `step` twelfths of a turn into the brood's circling, counted from any step.
pub(crate) fn turning(step: usize) -> Image<'static> {
    Image::new(&frames().turning[step % TURN], SIZE, SIZE)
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
    let side = u16::try_from(SIZE).unwrap_or(u16::MAX);
    let mut rgba = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let at = (f32::from(x) + 0.5, f32::from(y) + 0.5);
            let shown = covered_by_sac(at).max(turn.map_or(0.0, |turn| covered_by_brood(at, turn)));
            rgba.extend_from_slice(&[0, 0, 0, alpha(shown)]);
        }
    }
    rgba
}

/// How much of the pixel centred `at` the sac's ring covers, from 0 to 1.
fn covered_by_sac(at: (f32, f32)) -> f32 {
    let from_centre = (at.0 - CENTRE).hypot(at.1 - CENTRE);
    covered((from_centre - SAC_RADIUS).abs() - SAC_HALF_WIDTH)
}

/// How much of the pixel centred `at` the brood covers, its first bead `turn` round, each bead
/// as strongly as it is drawn.
fn covered_by_brood(at: (f32, f32), turn: f32) -> f32 {
    BEADS
        .iter()
        .map(|bead| {
            let angle = (turn - bead.behind) * TAU;
            let centre = (CENTRE + ORBIT * angle.sin(), CENTRE - ORBIT * angle.cos());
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
    fn every_frame_is_36_pixels_square_in_rgba() {
        for frame in std::iter::once(still()).chain((0..TURN).map(turning)) {
            assert_eq!((frame.width(), frame.height()), (36, 36));
            assert_eq!(frame.rgba().len(), 36 * 36 * 4);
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
        assert_eq!(alpha_at(&frame, 26, 18), 255);
        assert_eq!(alpha_at(&frame, 18, 18), 0);
        assert_eq!(alpha_at(&frame, 34, 18), 0);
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
        let beyond_the_sac = (0..36 * 36_usize)
            .filter(|i| {
                let (x, y) = (i % 36, i / 36);
                let (dx, dy) = (x.abs_diff(18), y.abs_diff(18));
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
        assert_eq!(alpha_at(&first, 18, 3), 255);
        assert_eq!(alpha_at(&still, 18, 3), 0);
        assert_eq!(alpha_at(&first, 18, 6), 0, "a gap between brood and sac");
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
