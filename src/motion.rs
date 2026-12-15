use eframe::egui::{Context, Id, Pos2, Rect, emath::TSTransform, vec2};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Origin {
    pub instant: bool,
    point: Pos2,
    screen: Rect,
    widget: Option<(Id, Rect)>,
}
impl Origin {
    pub fn capture(ctx: &Context) -> Self {
        let screen = ctx.content_rect();
        let clicked = ctx.interaction_snapshot(|i| i.clicked);
        let widget = clicked.and_then(|id| ctx.read_response(id).map(|r| (id, r.rect)));
        let point = ctx
            .input(|i| i.pointer.interact_pos())
            .filter(|_| clicked.is_some())
            .or_else(|| widget.map(|(_, r)| r.center()))
            .unwrap_or(screen.center());
        Self {
            instant: false,
            point,
            screen,
            widget,
        }
    }
    pub fn position(&self, ctx: &Context) -> Pos2 {
        let window = ctx.content_rect();
        let live = self
            .widget
            .and_then(|(id, _)| ctx.read_response(id).map(|r| r.rect));
        self.resolve(window, live)
    }
    fn resolve(&self, window: Rect, live: Option<Rect>) -> Pos2 {
        let p = self.point;
        let dock = p.y >= self.screen.bottom() - 84.;
        let sidebar = p.x
            < if self.screen.width() >= 1100. {
                260.
            } else {
                202.
            };
        // Keep the precise point inside a persistent control, even when its label changes width.
        if (dock || sidebar)
            && let (Some((_, old)), Some(new)) = (self.widget, live)
            && old.contains(p)
            && new.is_finite()
            && new.is_positive()
            && window.intersects(new)
        {
            return window.clamp(new.min + (p - old.min).min(new.size()));
        }
        if window == self.screen {
            return p;
        }
        if dock {
            return window.clamp(p + vec2(0., window.bottom() - self.screen.bottom()));
        }
        if sidebar {
            return window.clamp(p);
        }
        window.clamp(
            window.min
                + (p - self.screen.min) * window.size() / self.screen.size().max(vec2(1., 1.)),
        )
    }
}
pub const OPEN: f32 = 0.39;
pub const CLOSE: f32 = 0.26;
pub fn reverse(seconds: f32) -> Instant {
    Instant::now() - Duration::from_secs_f32(CLOSE * (1. - (seconds / OPEN).min(1.)))
}
pub fn phase(start: Instant, closing: Option<Instant>, reduce: bool) -> f32 {
    if reduce {
        return 1.;
    }
    closing
        .map_or_else(
            || start.elapsed().as_secs_f32() / OPEN,
            |c| 1. - c.elapsed().as_secs_f32() / CLOSE,
        )
        .clamp(0., 1.)
}
pub fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
pub fn map(area: Rect, source: Pos2, scale: f32) -> TSTransform {
    // Move the center only after the surface starts to unfold under the cursor.
    let travel = ease(((scale - 0.08) / 0.92).clamp(0., 1.));
    let target = source.lerp(area.center(), travel);
    TSTransform::new(target.to_vec2() - area.center().to_vec2() * scale, scale)
}
#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    #[test]
    fn corners_meet_source_and_finish_at_identity() {
        let area = Rect::from_min_max(pos2(292., 26.), pos2(1148., 676.));
        for p in [
            pos2(41., 90.),
            pos2(52., 718.),
            pos2(941., 163.),
            pos2(311.25, 299.75),
        ] {
            for corner in [area.min, area.max, area.left_bottom(), area.right_top()] {
                assert_eq!(map(area, p, 0.) * corner, p);
                assert_eq!(map(area, p, 1.) * corner, corner);
            }
            for i in 0..=100 {
                let t = i as f32 / 100.;
                let a = map(area, p, ease(t)) * area.center();
                let b = map(area, p, ease(1. - (1. - t))) * area.center();
                assert!(a.distance(b) < 0.001);
            }
        }
    }
    #[test]
    fn retains_dock_pixel_after_resize() {
        let source = Origin {
            instant: false,
            point: pos2(64., 708.),
            screen: Rect::from_min_size(Pos2::ZERO, vec2(1180., 760.)),
            widget: Some((
                Id::new("dock"),
                Rect::from_min_size(pos2(23., 694.), vec2(150., 46.)),
            )),
        };
        assert_eq!(
            source.resolve(
                Rect::from_min_size(Pos2::ZERO, vec2(920., 590.)),
                Some(Rect::from_min_size(pos2(23., 524.), vec2(110., 46.)))
            ),
            pos2(64., 538.)
        );
    }
}
