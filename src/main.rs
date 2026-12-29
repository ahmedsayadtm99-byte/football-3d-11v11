//! Lightweight 11v11 3D Football Game in Rust + macroquad 0.4.

mod ai;
mod formations;
mod input;
mod sim;

use std::f32::consts::TAU;
use std::fmt::Write;

use macroquad::prelude::*;

use formations::{Role, Team};
use input::{InputState, TouchLayout};
use sim::{
    MatchPhase, MatchState, BALL_RADIUS, FIXED_DT, GOAL_DEPTH, GOAL_HALF_WID, GOAL_HEIGHT,
    PITCH_HALF_LEN, PITCH_HALF_WID, POST_RADIUS,
};

#[macroquad::main("Football 3D 11v11")]
async fn main() {
    let mut state = MatchState::new();
    let mut input_state = InputState::default();

    let mut accumulator = 0.0f32;
    let mut cam_target = Vec3::new(0.0, 0.4, 0.0);
    let mut hud_buf = String::with_capacity(64);

    loop {
        let sw = screen_width();
        let sh = screen_height();
        let aspect = (sw / sh.max(1.0)).max(0.25);

        let layout = TouchLayout::from_screen(sw, sh);
        let mut step_input = input_state.poll(&layout);

        // Fixed-timestep simulation with clamped frame delta
        let frame_dt = get_frame_time().min(0.05);
        accumulator += frame_dt;
        while accumulator >= FIXED_DT {
            sim_step(&mut state, &mut step_input);
            accumulator -= FIXED_DT;
        }

        // Smooth broadcast/chase camera tracking the ball & nearby teammates
        let desired_tx = (state.ball.pos.x * 0.72).clamp(-34.0, 34.0);
        let desired_tz = (state.ball.pos.z * 0.52).clamp(-16.0, 16.0);
        let lerp_t = (1.0 - (-5.5 * frame_dt).exp()).clamp(0.0, 1.0);
        cam_target.x += (desired_tx - cam_target.x) * lerp_t;
        cam_target.z += (desired_tz - cam_target.z) * lerp_t;

        let portrait_boost = if sw < sh { 11.5 } else { 0.0 };
        let cam_pos = Vec3::new(
            cam_target.x,
            21.0 + portrait_boost * 0.55,
            cam_target.z + 30.5 + portrait_boost,
        );

        let camera = Camera3D {
            position: cam_pos,
            target: cam_target,
            up: Vec3::Y,
            fovy: 45.0_f32.to_radians(),
            aspect: Some(aspect),
            projection: Projection::Perspective,
            ..Default::default()
        };

        // 3D World Pass
        clear_background(Color::from_rgba(20, 30, 46, 255));
        set_camera(&camera);

        draw_pitch_3d();
        draw_goal_3d(-PITCH_HALF_LEN, -1.0);
        draw_goal_3d(PITCH_HALF_LEN, 1.0);
        draw_players_3d(&state);
        draw_ball_3d(&state);

        // 2D Adaptive HUD Pass
        set_default_camera();
        draw_scoreboard_hud(&state, sw, sh, &mut hud_buf);

        let blue_has_ball = state
            .ball
            .owner
            .map(|o| state.players[o].team == Team::Blue)
            .unwrap_or(false);
        input_state.draw_touch_hud(&layout, blue_has_ball);

        next_frame().await;
    }
}

#[inline]
fn sim_step(state: &mut MatchState, step_input: &mut sim::ControlInput) {
    state.step(step_input);
    // Edge-triggered actions only fire once per press even if accumulator runs multiple substeps
    step_input.pass_pressed = false;
    step_input.shoot_pressed = false;
    step_input.lob_pressed = false;
    step_input.toggle_formation_pressed = false;
    step_input.restart_pressed = false;
}

fn draw_pitch_3d() {
    // Outer stadium apron
    draw_cube(
        Vec3::new(0.0, -0.18, 0.0),
        Vec3::new(PITCH_HALF_LEN * 2.0 + 14.0, 0.2, PITCH_HALF_WID * 2.0 + 14.0),
        None,
        Color::from_rgba(32, 82, 42, 255),
    );

    // 10 alternating mowed grass stripes
    let stripes = 10;
    let stripe_w = (PITCH_HALF_LEN * 2.0) / stripes as f32;
    for i in 0..stripes {
        let cx = -PITCH_HALF_LEN + stripe_w * (i as f32 + 0.5);
        let col = if i % 2 == 0 {
            Color::from_rgba(46, 138, 62, 255)
        } else {
            Color::from_rgba(54, 150, 70, 255)
        };
        draw_cube(
            Vec3::new(cx, -0.05, 0.0),
            Vec3::new(stripe_w, 0.1, PITCH_HALF_WID * 2.0),
            None,
            col,
        );
    }

    // Crisp 3D white line markings
    let y = 0.02;
    let line_col = Color::from_rgba(245, 248, 245, 255);

    // Outer boundary & halfway line
    draw_rect_3d(-PITCH_HALF_LEN, -PITCH_HALF_WID, PITCH_HALF_LEN, PITCH_HALF_WID, y, line_col);
    draw_line_3d(Vec3::new(0.0, y, -PITCH_HALF_WID), Vec3::new(0.0, y, PITCH_HALF_WID), line_col);

    // Center circle (28 segments) & center spot
    draw_circle_3d(0.0, y, 0.0, 9.15, 28, line_col);
    draw_cylinder(Vec3::new(0.0, 0.012, 0.0), 0.3, 0.3, 0.02, None, line_col);

    // Penalty boxes (16.5m x 40.32m) & Goal boxes (5.5m x 18.32m)
    draw_rect_3d(-PITCH_HALF_LEN, -20.16, -PITCH_HALF_LEN + 16.5, 20.16, y, line_col);
    draw_rect_3d(PITCH_HALF_LEN - 16.5, -20.16, PITCH_HALF_LEN, 20.16, y, line_col);

    draw_rect_3d(-PITCH_HALF_LEN, -9.16, -PITCH_HALF_LEN + 5.5, 9.16, y, line_col);
    draw_rect_3d(PITCH_HALF_LEN - 5.5, -9.16, PITCH_HALF_LEN, 9.16, y, line_col);

    // Penalty spots
    draw_cylinder(Vec3::new(-PITCH_HALF_LEN + 11.0, 0.012, 0.0), 0.22, 0.22, 0.02, None, line_col);
    draw_cylinder(Vec3::new(PITCH_HALF_LEN - 11.0, 0.012, 0.0), 0.22, 0.22, 0.02, None, line_col);
}

#[inline]
fn draw_rect_3d(x1: f32, z1: f32, x2: f32, z2: f32, y: f32, color: Color) {
    draw_line_3d(Vec3::new(x1, y, z1), Vec3::new(x2, y, z1), color);
    draw_line_3d(Vec3::new(x2, y, z1), Vec3::new(x2, y, z2), color);
    draw_line_3d(Vec3::new(x2, y, z2), Vec3::new(x1, y, z2), color);
    draw_line_3d(Vec3::new(x1, y, z2), Vec3::new(x1, y, z1), color);
}

#[inline]
fn draw_circle_3d(cx: f32, y: f32, cz: f32, radius: f32, segments: usize, color: Color) {
    let step = TAU / segments as f32;
    for i in 0..segments {
        let a0 = i as f32 * step;
        let a1 = (i + 1) as f32 * step;
        draw_line_3d(
            Vec3::new(cx + a0.cos() * radius, y, cz + a0.sin() * radius),
            Vec3::new(cx + a1.cos() * radius, y, cz + a1.sin() * radius),
            color,
        );
    }
}

fn draw_goal_3d(goal_x: f32, outward_dir: f32) {
    let frame_col = Color::from_rgba(245, 245, 250, 255);
    let net_col = Color::from_rgba(215, 225, 235, 190);
    let back_x = goal_x + outward_dir * GOAL_DEPTH;

    // Left & right goalposts
    draw_cylinder(
        Vec3::new(goal_x, 0.0, -GOAL_HALF_WID),
        POST_RADIUS,
        POST_RADIUS,
        GOAL_HEIGHT,
        None,
        frame_col,
    );
    draw_cylinder(
        Vec3::new(goal_x, 0.0, GOAL_HALF_WID),
        POST_RADIUS,
        POST_RADIUS,
        GOAL_HEIGHT,
        None,
        frame_col,
    );
    // Crossbar
    draw_cube(
        Vec3::new(goal_x, GOAL_HEIGHT, 0.0),
        Vec3::new(POST_RADIUS * 2.0, POST_RADIUS * 2.0, GOAL_HALF_WID * 2.0 + POST_RADIUS * 2.0),
        None,
        frame_col,
    );

    // Back support frame
    draw_line_3d(Vec3::new(goal_x, GOAL_HEIGHT, -GOAL_HALF_WID), Vec3::new(back_x, GOAL_HEIGHT, -GOAL_HALF_WID), frame_col);
    draw_line_3d(Vec3::new(goal_x, GOAL_HEIGHT, GOAL_HALF_WID), Vec3::new(back_x, GOAL_HEIGHT, GOAL_HALF_WID), frame_col);
    draw_line_3d(Vec3::new(back_x, GOAL_HEIGHT, -GOAL_HALF_WID), Vec3::new(back_x, GOAL_HEIGHT, GOAL_HALF_WID), frame_col);
    draw_line_3d(Vec3::new(back_x, 0.02, -GOAL_HALF_WID), Vec3::new(back_x, GOAL_HEIGHT, -GOAL_HALF_WID), frame_col);
    draw_line_3d(Vec3::new(back_x, 0.02, GOAL_HALF_WID), Vec3::new(back_x, GOAL_HEIGHT, GOAL_HALF_WID), frame_col);
    draw_line_3d(Vec3::new(back_x, 0.02, -GOAL_HALF_WID), Vec3::new(back_x, 0.02, GOAL_HALF_WID), frame_col);
    draw_line_3d(Vec3::new(goal_x, 0.02, -GOAL_HALF_WID), Vec3::new(back_x, 0.02, -GOAL_HALF_WID), frame_col);
    draw_line_3d(Vec3::new(goal_x, 0.02, GOAL_HALF_WID), Vec3::new(back_x, 0.02, GOAL_HALF_WID), frame_col);

    // Net mesh lines (back & roof)
    for i in 1..6 {
        let t = i as f32 / 6.0;
        let z = -GOAL_HALF_WID + t * GOAL_HALF_WID * 2.0;
        draw_line_3d(Vec3::new(back_x, 0.02, z), Vec3::new(back_x, GOAL_HEIGHT, z), net_col);
        draw_line_3d(Vec3::new(goal_x, GOAL_HEIGHT, z), Vec3::new(back_x, GOAL_HEIGHT, z), net_col);
    }
    for j in 1..4 {
        let y = (j as f32 / 4.0) * GOAL_HEIGHT;
        draw_line_3d(Vec3::new(back_x, y, -GOAL_HALF_WID), Vec3::new(back_x, y, GOAL_HALF_WID), net_col);
        draw_line_3d(Vec3::new(goal_x, y, -GOAL_HALF_WID), Vec3::new(back_x, y, -GOAL_HALF_WID), net_col);
        draw_line_3d(Vec3::new(goal_x, y, GOAL_HALF_WID), Vec3::new(back_x, y, GOAL_HALF_WID), net_col);
    }
}

fn draw_players_3d(state: &MatchState) {
    let shadow_col = Color::from_rgba(10, 20, 12, 115);
    let skin_col = Color::from_rgba(236, 194, 158, 255);
    let active_ring_col = Color::from_rgba(65, 240, 255, 255);
    let owner_ring_col = Color::from_rgba(255, 225, 70, 255);

    for (i, p) in state.players.iter().enumerate() {
        // Ground shadow disc
        draw_cylinder(Vec3::new(p.x, 0.015, p.z), 0.52, 0.52, 0.01, None, shadow_col);

        // Active-player highlight ring or ball-owner ring
        if i == state.active_blue {
            draw_circle_3d(p.x, 0.035, p.z, 0.92, 14, active_ring_col);
        } else if state.ball.owner == Some(i) {
            draw_circle_3d(p.x, 0.035, p.z, 0.84, 12, owner_ring_col);
        }

        let body_col = match (p.team, p.role) {
            (Team::Blue, Role::Gk) => Color::from_rgba(55, 195, 255, 255),
            (Team::Blue, _) => Color::from_rgba(28, 95, 232, 255),
            (Team::Red, Role::Gk) => Color::from_rgba(255, 165, 45, 255),
            (Team::Red, _) => Color::from_rgba(220, 38, 42, 255),
        };

        // Procedural 3D figure: torso cylinder + head sphere
        draw_cylinder(Vec3::new(p.x, 0.02, p.z), 0.34, 0.28, 1.18, None, body_col);
        draw_sphere(Vec3::new(p.x, 1.46, p.z), 0.26, None, skin_col);
    }
}

fn draw_ball_3d(state: &MatchState) {
    let b = state.ball;
    let height_above_ground = (b.pos.y - BALL_RADIUS).max(0.0);
    let shadow_scale = (1.0 - height_above_ground * 0.1).clamp(0.35, 1.0);
    let shadow_alpha = ((1.0 - height_above_ground * 0.12).clamp(0.25, 0.7) * 200.0) as u8;

    draw_cylinder(
        Vec3::new(b.pos.x, 0.018, b.pos.z),
        BALL_RADIUS * 1.25 * shadow_scale,
        BALL_RADIUS * 1.25 * shadow_scale,
        0.01,
        None,
        Color::from_rgba(10, 15, 10, shadow_alpha),
    );

    draw_sphere(
        Vec3::new(b.pos.x, b.pos.y, b.pos.z),
        BALL_RADIUS,
        None,
        Color::from_rgba(248, 248, 242, 255),
    );
}

fn draw_scoreboard_hud(state: &MatchState, sw: f32, sh: f32, buf: &mut String) {
    let short = sw.min(sh);
    let scale = (short / 720.0).clamp(0.65, 1.35);

    let bar_w = (330.0 * scale).min(sw * 0.86);
    let bar_h = 44.0 * scale;
    let bar_x = (sw - bar_w) * 0.5;
    let bar_y = 10.0 * scale;

    draw_rectangle(bar_x, bar_y, bar_w, bar_h, Color::from_rgba(12, 16, 26, 205));
    draw_rectangle_lines(bar_x, bar_y, bar_w, bar_h, 1.5, Color::from_rgba(255, 255, 255, 80));

    let secs = state.time_remaining.ceil() as u32;
    let mins = secs / 60;
    let rem_secs = secs % 60;

    buf.clear();
    let _ = write!(
        buf,
        "BLU {}  -  {} RED   |  {:02}:{:02}  |  {}",
        state.blue_score,
        state.red_score,
        mins,
        rem_secs,
        state.blue_formation.label()
    );

    let font_size = (21.0 * scale).clamp(13.0, 28.0);
    let dims = measure_text(buf.as_str(), None, font_size as u16, 1.0);
    draw_text(
        buf.as_str(),
        sw * 0.5 - dims.width * 0.5,
        bar_y + bar_h * 0.66,
        font_size,
        WHITE,
    );

    // Event banner (GOAL / KICKOFF / FORMATION / FULL TIME)
    if state.event_timer > 0.0 || state.phase == MatchPhase::FullTime {
        let banner_size = (34.0 * scale).clamp(20.0, 44.0);
        let msg = if state.phase == MatchPhase::FullTime {
            "FULL TIME - PRESS R TO RESTART"
        } else {
            state.last_event
        };
        let b_dims = measure_text(msg, None, banner_size as u16, 1.0);
        draw_rectangle(
            sw * 0.5 - b_dims.width * 0.56,
            bar_y + bar_h + 12.0 * scale,
            b_dims.width * 1.12,
            b_dims.height * 1.8,
            Color::from_rgba(10, 14, 22, 195),
        );
        draw_text(
            msg,
            sw * 0.5 - b_dims.width * 0.5,
            bar_y + bar_h + 12.0 * scale + b_dims.height * 1.25,
            banner_size,
            Color::from_rgba(255, 225, 70, 255),
        );
    }
}
