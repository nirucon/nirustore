//! The NIRU X11 toolkit comes from NIRUKIT (the crate shared by the NIRUX
//! GUI apps); NIRUSTORE adds its window icons.
pub use nirukit::{canvas, pixfont, shell, text, theme, x};

use canvas::{Canvas, Rect};
use theme::{blend, Palette};

/// ARGB window icons: a box with an upward arrow (an update).
pub fn icons(p: &Palette) -> Vec<(u32, u32, Vec<u32>)> {
    [16u32, 32, 48]
        .iter()
        .map(|&s| {
            let si = s as i32;
            let mut cv = Canvas::new(si, si);
            let b = (si / 10).max(1);
            cv.fill(Rect::new(0, 0, si, si), blend(p.border, p.accent, 0.5));
            cv.fill(
                Rect::new(b, b, si - 2 * b, si - 2 * b),
                blend(p.background, 0, 0.3),
            );
            // The arrow: a stem and a widening head, in the accent.
            let cx = si / 2;
            let stem = (si / 8).max(1);
            let top = si / 4;
            let bottom = si - si / 4;
            cv.fill(
                Rect::new(
                    cx - stem / 2 - stem % 2,
                    top + si / 6,
                    stem + stem % 2,
                    bottom - top - si / 6,
                ),
                p.accent,
            );
            let head = si / 4;
            for i in 0..head {
                cv.fill(Rect::new(cx - i, top + i, 2 * i + 1, 1), p.accent);
            }
            // A base line: the system the update lands on.
            cv.fill(
                Rect::new(si / 4, bottom + b, si / 2, (si / 16).max(1)),
                p.muted,
            );
            let argb = cv.pixels().iter().map(|v| 0xff00_0000 | v).collect();
            (s, s, argb)
        })
        .collect()
}
