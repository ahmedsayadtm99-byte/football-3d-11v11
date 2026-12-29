//! Adaptive multi-touch virtual joystick + action buttons + keyboard fallback.

use macroquad::prelude::*;

use crate::sim::ControlInput;

#[derive(Clone, Copy, Debug)]
pub struct CircleBtn {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}

impl CircleBtn {
    #[inline]
    fn contains(self, px: f32, py: f32) -> bool {
        let dx = px - self.x;
        let dy = py - self.y;
        dx * dx + dy * dy <= self.r * self.r * 1.25
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TouchLayout {
    pub joy_cx: f32,
    pub joy_cy: f32,
    pub joy_r: f32,
    pub pass_btn: CircleBtn,
    pub shoot_btn: CircleBtn,
    pub lob_btn: CircleBtn,
    pub sprint_btn: CircleBtn,
    pub form_btn: CircleBtn,
}

impl TouchLayout {
    /// Computes adaptive control positions from current `screen_width()` and `screen_height()`.
    pub fn from_screen(w: f32, h: f32) -> Self {
        let short = w.min(h);
        let unit = (short * 0.085).clamp(26.0, 56.0);
        let margin = unit * 1.45;

        let joy_r = unit * 1.45;
        let joy_cx = margin + joy_r * 0.75;
        let joy_cy = h - margin - joy_r * 0.55;

        let btn_r = unit * 0.88;
        let rx = w - margin - btn_r * 0.6;
        let by = h - margin - btn_r * 0.5;

        Self {
            joy_cx,
            joy_cy,
            joy_r,
            pass_btn: CircleBtn {
                x: rx - btn_r * 2.25,
                y: by + btn_r * 0.15,
                r: btn_r,
            },
            shoot_btn: CircleBtn {
                x: rx,
                y: by - btn_r * 0.35,
                r: btn_r * 1.08,
            },
            lob_btn: CircleBtn {
                x: rx - btn_r * 1.35,
                y: by - btn_r * 2.05,
                r: btn_r * 0.86,
            },
            sprint_btn: CircleBtn {
                x: rx - btn_r * 3.35,
                y: by - btn_r * 1.45,
                r: btn_r * 0.82,
            },
            form_btn: CircleBtn {
                x: w - unit * 1.4,
                y: unit * 0.95,
                r: unit * 0.62,
            },
        }
    }
}

#[derive(Default)]
pub struct InputState {
    joy_touch_id: Option<u64>,
    pub joy_knob_x: f32,
    pub joy_knob_y: f32,
    prev_pass: bool,
    prev_shoot: bool,
    prev_lob: bool,
    prev_form: bool,
    pub touch_active: bool,
}

impl InputState {
    pub fn poll(&mut self, layout: &TouchLayout) -> ControlInput {
        let mut out = ControlInput::default();

        // Keyboard fallback (WASD / Arrows + J/K/L + Shift/Space)
        let mut kx = 0.0f32;
        let mut kz = 0.0f32;
        if is_key_down(KeyCode::A) || is_key_down(KeyCode::Left) {
            kx -= 1.0;
        }
        if is_key_down(KeyCode::D) || is_key_down(KeyCode::Right) {
            kx += 1.0;
        }
        if is_key_down(KeyCode::W) || is_key_down(KeyCode::Up) {
            kz -= 1.0;
        }
        if is_key_down(KeyCode::S) || is_key_down(KeyCode::Down) {
            kz += 1.0;
        }

        let key_sprint = is_key_down(KeyCode::LeftShift)
            || is_key_down(KeyCode::RightShift)
            || is_key_down(KeyCode::Space);
        let key_pass = is_key_pressed(KeyCode::J);
        let key_shoot = is_key_pressed(KeyCode::K);
        let key_lob = is_key_pressed(KeyCode::L);
        let key_form = is_key_pressed(KeyCode::F);
        let key_restart = is_key_pressed(KeyCode::R);

        // Multi-touch polling
        let touch_list = touches();
        if !touch_list.is_empty() {
            self.touch_active = true;
        }

        let mut tx = 0.0f32;
        let mut tz = 0.0f32;
        let mut joy_still_down = false;
        let mut t_pass = false;
        let mut t_shoot = false;
        let mut t_lob = false;
        let mut t_sprint = false;
        let mut t_form = false;

        let sw = screen_width();

        for t in &touch_list {
            let px = t.position.x;
            let py = t.position.y;

            match t.phase {
                TouchPhase::Ended | TouchPhase::Cancelled => {
                    if self.joy_touch_id == Some(t.id) {
                        self.joy_touch_id = None;
                    }
                    continue;
                }
                TouchPhase::Started => {
                    if self.joy_touch_id.is_none() && px < sw * 0.48 && py > screen_height() * 0.25 {
                        self.joy_touch_id = Some(t.id);
                    }
                }
                TouchPhase::Moved | TouchPhase::Stationary => {}
            }

            if self.joy_touch_id == Some(t.id) {
                joy_still_down = true;
                let dx = px - layout.joy_cx;
                let dy = py - layout.joy_cy;
                let dist = (dx * dx + dy * dy).sqrt();
                let clamped = dist.min(layout.joy_r);
                if dist > 0.001 {
                    tx = (dx / dist) * (clamped / layout.joy_r);
                    tz = (dy / dist) * (clamped / layout.joy_r);
                }
            } else {
                if layout.pass_btn.contains(px, py) {
                    t_pass = true;
                }
                if layout.shoot_btn.contains(px, py) {
                    t_shoot = true;
                }
                if layout.lob_btn.contains(px, py) {
                    t_lob = true;
                }
                if layout.sprint_btn.contains(px, py) {
                    t_sprint = true;
                }
                if layout.form_btn.contains(px, py) {
                    t_form = true;
                }
            }
        }

        if !joy_still_down {
            self.joy_touch_id = None;
        }
        self.joy_knob_x = tx;
        self.joy_knob_y = tz;

        // Combine keyboard + touch
        out.move_x = if tx.abs() > 0.05 || tz.abs() > 0.05 { tx } else { kx };
        out.move_z = if tx.abs() > 0.05 || tz.abs() > 0.05 { tz } else { kz };
        out.sprint = key_sprint || t_sprint;

        out.pass_pressed = key_pass || (t_pass && !self.prev_pass);
        out.shoot_pressed = key_shoot || (t_shoot && !self.prev_shoot);
        out.lob_pressed = key_lob || (t_lob && !self.prev_lob);
        out.toggle_formation_pressed = key_form || (t_form && !self.prev_form);
        out.restart_pressed = key_restart;

        self.prev_pass = t_pass;
        self.prev_shoot = t_shoot;
        self.prev_lob = t_lob;
        self.prev_form = t_form;

        out
    }

    pub fn draw_touch_hud(&self, layout: &TouchLayout, has_ball: bool) {
        let base_alpha = if self.touch_active { 0.42 } else { 0.18 };

        // Virtual joystick base & knob
        draw_circle(
            layout.joy_cx,
            layout.joy_cy,
            layout.joy_r,
            Color::new(1.0, 1.0, 1.0, base_alpha * 0.45),
        );
        draw_circle_lines(
            layout.joy_cx,
            layout.joy_cy,
            layout.joy_r,
            2.0,
            Color::new(1.0, 1.0, 1.0, base_alpha * 1.1),
        );

        let knob_x = layout.joy_cx + self.joy_knob_x * layout.joy_r * 0.72;
        let knob_y = layout.joy_cy + self.joy_knob_y * layout.joy_r * 0.72;
        draw_circle(
            knob_x,
            knob_y,
            layout.joy_r * 0.36,
            Color::new(0.95, 0.98, 1.0, base_alpha * 1.45),
        );

        // Action buttons (contextual labels when defending vs attacking)
        let pass_lbl = if has_ball { "PASS" } else { "SWCH" };
        let shoot_lbl = if has_ball { "SHOOT" } else { "TCKL" };

        draw_btn(layout.pass_btn, pass_lbl, Color::new(0.2, 0.65, 1.0, base_alpha), self.prev_pass);
        draw_btn(layout.shoot_btn, shoot_lbl, Color::new(0.95, 0.3, 0.25, base_alpha), self.prev_shoot);
        draw_btn(layout.lob_btn, "LOB", Color::new(0.95, 0.75, 0.2, base_alpha), self.prev_lob);
        draw_btn(layout.sprint_btn, "RUN", Color::new(0.3, 0.85, 0.45, base_alpha), false);
        draw_btn(layout.form_btn, "FORM", Color::new(0.7, 0.7, 0.8, base_alpha), self.prev_form);
    }
}

fn draw_btn(btn: CircleBtn, label: &str, mut color: Color, pressed: bool) {
    if pressed {
        color.a = (color.a * 1.8).min(0.85);
    }
    draw_circle(btn.x, btn.y, btn.r, color);
    draw_circle_lines(btn.x, btn.y, btn.r, 2.0, Color::new(1.0, 1.0, 1.0, color.a + 0.25));

    let font_size = (btn.r * 0.46).clamp(11.0, 22.0);
    let dims = measure_text(label, None, font_size as u16, 1.0);
    draw_text(
        label,
        btn.x - dims.width * 0.5,
        btn.y + dims.height * 0.35,
        font_size,
        Color::new(1.0, 1.0, 1.0, (color.a + 0.45).min(0.95)),
    );
}
