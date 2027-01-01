//! Subtle UI motion: short eased transitions driven by a 30 fps tick that only runs
//! while something is actually animating (so idle CPU stays low).

use crate::state::Modal;
use std::time::{Duration, Instant};

/// Command palette and modal open.
pub const DUR_OVERLAY_OPEN: Duration = Duration::from_millis(190);
/// Command palette and modal close.
pub const DUR_OVERLAY_CLOSE: Duration = Duration::from_millis(150);
/// Screen content fade when the route changes.
pub const DUR_SCREEN_FADE: Duration = Duration::from_millis(180);
/// Toast enter.
pub const DUR_TOAST_IN: Duration = Duration::from_millis(180);
/// Toast exit (runs during the last part of its lifetime).
pub const DUR_TOAST_OUT: Duration = Duration::from_millis(220);
/// Expanding a job output panel or tunnel log.
pub const DUR_EXPAND: Duration = Duration::from_millis(170);

/// Linear progress of an animation started at `start`, clamped to 0..=1.
fn progress(start: Instant, duration: Duration) -> f32 {
    if duration.is_zero() {
        return 1.0;
    }
    (start.elapsed().as_secs_f32() / duration.as_secs_f32()).clamp(0.0, 1.0)
}

/// Cubic ease-out: quick start, gentle landing.
pub fn ease_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Eased 0..=1 opening progress.
pub fn opening(start: Instant, duration: Duration) -> f32 {
    ease_out(progress(start, duration))
}

/// Eased 1..=0 closing progress.
pub fn closing(start: Instant, duration: Duration) -> f32 {
    ease_out(1.0 - progress(start, duration))
}

/// Motion state for the app's overlays and screen transitions.
#[derive(Debug)]
pub struct AnimState {
    pub route_enter: Instant,
    pub modal_enter: Instant,
    pub modal_closing: Option<(Modal, Instant)>,
    pub palette_enter: Instant,
    pub palette_closing: Option<Instant>,
}

impl AnimState {
    pub fn new() -> Self {
        let now = Instant::now();
        AnimState {
            route_enter: now,
            modal_enter: now,
            modal_closing: None,
            palette_enter: now,
            palette_closing: None,
        }
    }

    /// Starts the short screen fade-in (route change or back navigation).
    pub fn begin_route(&mut self) {
        self.route_enter = Instant::now();
    }

    /// Starts the opening motion for a newly opened modal.
    pub fn begin_modal(&mut self) {
        self.modal_enter = Instant::now();
        self.modal_closing = None;
    }

    /// Keeps a snapshot of the modal for its short closing animation.
    pub fn stock_closing_modal(&mut self, modal: Modal) {
        self.modal_closing = Some((modal, Instant::now()));
    }

    /// Starts the opening motion for the command palette.
    pub fn begin_palette(&mut self) {
        self.palette_enter = Instant::now();
        self.palette_closing = None;
    }

    /// Starts the closing motion for the command palette.
    pub fn stock_closing_palette(&mut self) {
        self.palette_closing = Some(Instant::now());
    }

    /// Drops finished closing snapshots. Returns true when something was removed.
    pub fn prune(&mut self) -> bool {
        let mut changed = false;
        if let Some((_, at)) = &self.modal_closing {
            if at.elapsed() >= DUR_OVERLAY_CLOSE {
                self.modal_closing = None;
                changed = true;
            }
        }
        if let Some(at) = self.palette_closing {
            if at.elapsed() >= DUR_OVERLAY_CLOSE {
                self.palette_closing = None;
                changed = true;
            }
        }
        changed
    }

    /// True while the 30 fps animation tick is still needed.
    pub fn active(&self) -> bool {
        self.route_enter.elapsed() < DUR_SCREEN_FADE
            || self.modal_enter.elapsed() < DUR_OVERLAY_OPEN
            || self.palette_enter.elapsed() < DUR_OVERLAY_OPEN
            || self.modal_closing.as_ref().map(|(_, at)| at.elapsed() < DUR_OVERLAY_CLOSE).unwrap_or(false)
            || self.palette_closing.map(|at| at.elapsed() < DUR_OVERLAY_CLOSE).unwrap_or(false)
    }

    /// Modal visibility 0..=1: opening while open, closing while a snapshot fades out.
    pub fn modal_visibility(&self, is_open: bool) -> f32 {
        if is_open {
            opening(self.modal_enter, DUR_OVERLAY_OPEN)
        } else if let Some((_, at)) = &self.modal_closing {
            closing(*at, DUR_OVERLAY_CLOSE)
        } else {
            1.0
        }
    }

    /// Palette visibility 0..=1: opening while open, closing while fading out.
    pub fn palette_visibility(&self, is_open: bool) -> f32 {
        if is_open {
            opening(self.palette_enter, DUR_OVERLAY_OPEN)
        } else if let Some(at) = self.palette_closing {
            closing(at, DUR_OVERLAY_CLOSE)
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn easing_is_clamped_and_monotonic() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.5) > 0.5);
        assert_eq!(ease_out(-1.0), 0.0);
        assert_eq!(ease_out(2.0), 1.0);
        let old = Instant::now() - Duration::from_secs(5);
        assert_eq!(opening(old, DUR_OVERLAY_OPEN), 1.0);
        assert_eq!(closing(old, DUR_OVERLAY_CLOSE), 0.0);
        let fresh = Instant::now();
        assert!(opening(fresh, DUR_OVERLAY_OPEN) < 0.05);
        assert!(closing(fresh, DUR_OVERLAY_CLOSE) > 0.95);
    }

    #[test]
    fn closing_snapshots_are_pruned_after_the_animation() {
        let mut anim = AnimState::new();
        anim.stock_closing_palette();
        assert!(!anim.prune());
        anim.palette_closing = Some(Instant::now() - DUR_OVERLAY_CLOSE - Duration::from_millis(20));
        assert!(anim.prune());
        assert!(anim.palette_closing.is_none());
    }
}
