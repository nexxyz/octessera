use super::{NativeRunner, NativeXyGlide, DEFAULT_XY_SMOOTHING_MS};
use std::time::{Duration, Instant};

pub(super) fn normalize_xy_smoothing_ms(value: u64) -> u16 {
    if value <= u64::from(crate::native_menu::XY_GLIDE_MAX_MS.unsigned_abs()) {
        value as u16
    } else {
        DEFAULT_XY_SMOOTHING_MS
    }
}

impl NativeRunner {
    pub fn next_xy_glide_deadline(&self) -> Option<Instant> {
        [
            self.next_bend_strip_deadline(),
            self.xy
                .x_glide
                .as_ref()
                .and_then(|glide| glide.started_at.checked_add(glide.duration)),
            self.xy
                .y_glide
                .as_ref()
                .and_then(|glide| glide.started_at.checked_add(glide.duration)),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// The mapped axis positions the touch marker stands for, after Invert X/Y.
    fn xy_axis_targets(&self) -> [f32; 2] {
        [
            if self.xy.invert_x {
                1.0 - self.xy.touch.display_x
            } else {
                self.xy.touch.display_x
            },
            if self.xy.invert_y {
                1.0 - self.xy.touch.display_y
            } else {
                self.xy.touch.display_y
            },
        ]
    }

    pub(super) fn retarget_xy_runtime_sources_at(&mut self, now: Instant, force: bool) -> bool {
        let targets = self.xy_axis_targets();
        self.retarget_xy_axis(true, targets[0], now, force);
        self.retarget_xy_axis(false, targets[1], now, force);
        if force {
            self.set_xy_runtime_sources_forced([self.xy.touch.x, self.xy.touch.y])
        } else {
            self.set_xy_runtime_sources([self.xy.touch.x, self.xy.touch.y])
        }
    }

    pub(super) fn set_xy_smoothing_ms_at(&mut self, value: u64, now: Instant) -> bool {
        self.xy.smoothing_ms = normalize_xy_smoothing_ms(value);
        let [x, y] = self.xy_axis_targets();
        self.retarget_xy_axis(true, x, now, true);
        self.retarget_xy_axis(false, y, now, true);
        self.glide_xy_runtime_sources([self.xy.touch.x, self.xy.touch.y])
    }

    pub(super) fn advance_xy_smoothing_at(&mut self, now: Instant) -> Result<(), String> {
        self.advance_bend_strip_at(now);
        let x_changed = advance_xy_axis(&mut self.xy.touch.x, &mut self.xy.x_glide, now);
        let y_changed = advance_xy_axis(&mut self.xy.touch.y, &mut self.xy.y_glide, now);
        if !(x_changed || y_changed) {
            return Ok(());
        }
        if self.glide_xy_runtime_sources([self.xy.touch.x, self.xy.touch.y]) {
            self.process_dirty_modulation_step(true)?;
        }
        Ok(())
    }

    fn retarget_xy_axis(&mut self, x_axis: bool, target: f32, now: Instant, force: bool) {
        let smoothing_ms = self.xy.smoothing_ms;
        let (value, glide) = if x_axis {
            (&mut self.xy.touch.x, &mut self.xy.x_glide)
        } else {
            (&mut self.xy.touch.y, &mut self.xy.y_glide)
        };
        let target_unchanged = glide
            .as_ref()
            .map(|current| (current.target - target).abs() <= f32::EPSILON)
            .unwrap_or_else(|| (*value - target).abs() <= f32::EPSILON);
        let duration_changed = glide.as_ref().is_some_and(|current| {
            current.duration != Duration::from_millis(u64::from(smoothing_ms))
        });
        if !force && target_unchanged && !duration_changed {
            return;
        }
        advance_xy_axis(value, glide, now);
        if smoothing_ms == 0 || (*value - target).abs() <= f32::EPSILON {
            *value = target;
            *glide = None;
        } else {
            *glide = Some(NativeXyGlide {
                from: *value,
                target,
                started_at: now,
                duration: Duration::from_millis(u64::from(smoothing_ms)),
            });
        }
    }
}

fn advance_xy_axis(value: &mut f32, glide: &mut Option<NativeXyGlide>, now: Instant) -> bool {
    let Some(current) = glide.as_ref() else {
        return false;
    };
    let current = current.clone();
    if current.duration.is_zero() {
        let changed = *value != current.target;
        *value = current.target;
        *glide = None;
        return changed;
    }
    let elapsed = now
        .checked_duration_since(current.started_at)
        .unwrap_or_default();
    let progress = (elapsed.as_secs_f64() / current.duration.as_secs_f64()).clamp(0.0, 1.0);
    let next = current.from + (current.target - current.from) * progress as f32;
    let changed = *value != next;
    *value = next;
    if progress >= 1.0 {
        *value = current.target;
        *glide = None;
    }
    changed
}
