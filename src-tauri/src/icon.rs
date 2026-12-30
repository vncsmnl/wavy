//! Draws the tray icon: a rounded tile holding water, or two bars while paused.

use tauri::image::Image;
use wavy_core::{Mode, Snapshot};

pub const LEVELS: u32 = 5;
const SIZE: u32 = 32;
/// Each pixel averages this many samples per side, which smooths the edges.
const SAMPLES: u32 = 4;

const WATER: [u8; 3] = [0x3d, 0xa5, 0xe0];
const PAUSED: [u8; 3] = [0x8e, 0x8e, 0x93];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// From 0 (empty) to `LEVELS` (goal met).
    Water(u32),
    Paused,
}

impl Icon {
    pub fn of(snapshot: &Snapshot) -> Self {
        if snapshot.paused.is_some() {
            return Self::Paused;
        }
        // A passive diary shows no progress, even when an old goal is on file.
        match (snapshot.mode, snapshot.goal_ml) {
            (Mode::Active, Some(goal)) if goal > 0 => {
                Self::Water(snapshot.pure_ml.min(goal) * LEVELS / goal)
            }
            _ => Self::Water(0),
        }
    }

    /// Colour does not matter to macOS, which only reads the opacity of a template image.
    pub fn image(self) -> Image<'static> {
        let color = match self {
            Self::Water(_) => WATER,
            Self::Paused => PAUSED,
        };
        let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let inside = (0..SAMPLES * SAMPLES)
                    .filter(|sample| {
                        let offset = |step: u32| (step as f32 + 0.5) / SAMPLES as f32;
                        self.covers(
                            x as f32 + offset(sample % SAMPLES),
                            y as f32 + offset(sample / SAMPLES),
                        )
                    })
                    .count() as u32;
                rgba.extend(color);
                rgba.push((inside * 255 / (SAMPLES * SAMPLES)) as u8);
            }
        }
        Image::new_owned(rgba, SIZE, SIZE)
    }

    fn covers(self, x: f32, y: f32) -> bool {
        if !in_tile(x, y, 1.0) {
            return false;
        }
        if !in_tile(x, y, 3.5) {
            return true;
        }
        match self {
            // The gap to the border keeps a full tile different from a solid square.
            Self::Water(level) => {
                in_tile(x, y, 5.5) && y >= 26.5 - 21.0 * level as f32 / LEVELS as f32
            }
            Self::Paused => {
                (10.0..22.0).contains(&y)
                    && ((10.5..14.0).contains(&x) || (18.0..21.5).contains(&x))
            }
        }
    }
}

/// Whether a point is inside the rounded square that starts `inset` pixels from the edge.
fn in_tile(x: f32, y: f32, inset: f32) -> bool {
    let half = SIZE as f32 / 2.0 - inset;
    let radius = (8.0 - inset).max(1.0);
    let beyond = |at: f32| ((at - SIZE as f32 / 2.0).abs() - (half - radius)).max(0.0);
    beyond(x).hypot(beyond(y)) <= radius
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_snapshot;

    fn with(pure_ml: u32, goal_ml: Option<u32>) -> Icon {
        Icon::of(&Snapshot {
            pure_ml,
            goal_ml,
            ..test_snapshot()
        })
    }

    #[test]
    fn full_only_when_the_goal_is_met_and_never_beyond() {
        assert_eq!(with(0, Some(2000)), Icon::Water(0));
        assert_eq!(with(1000, Some(2000)), Icon::Water(2));
        assert_eq!(with(1999, Some(2000)), Icon::Water(4));
        assert_eq!(with(2000, Some(2000)), Icon::Water(5));
        assert_eq!(with(9000, Some(2000)), Icon::Water(5));
        assert_eq!(with(500, None), Icon::Water(0));
    }

    #[test]
    fn a_passive_diary_shows_no_progress() {
        let passive = Snapshot {
            mode: Mode::Passive,
            pure_ml: 1500,
            goal_ml: Some(2000),
            ..test_snapshot()
        };
        assert_eq!(Icon::of(&passive), Icon::Water(0));
    }

    #[test]
    fn every_state_draws_a_different_shape() {
        // Opacity only, because that is all macOS shows.
        let shapes: std::collections::HashSet<Vec<u8>> = (0..=LEVELS)
            .map(Icon::Water)
            .chain([Icon::Paused])
            .map(|icon| {
                icon.image()
                    .rgba()
                    .iter()
                    .skip(3)
                    .step_by(4)
                    .copied()
                    .collect()
            })
            .collect();
        assert_eq!(shapes.len(), 7);
    }
}
