//! Pure AI decision-making for 11v11 teammates, opponents, and goalkeepers (zero macroquad dependencies).

use crate::formations::{Role, Team};
use crate::sim::{MatchState, PITCH_HALF_LEN};

pub fn update_ai_players(state: &mut MatchState) {
    let bx = state.ball.pos.x;
    let bz = state.ball.pos.z;

    let blue_chaser = closest_outfield_to_ball(state, Team::Blue);
    let red_chaser = closest_outfield_to_ball(state, Team::Red);

    for i in 0..22 {
        // Skip user-controlled Blue player
        if i == state.active_blue {
            continue;
        }
        if state.players[i].stun_cd > 0.0 {
            continue;
        }

        let p = state.players[i];
        let is_owner = state.ball.owner == Some(i);

        if is_owner {
            handle_ai_with_ball(state, i);
            continue;
        }

        if p.role == Role::Gk {
            handle_goalkeeper_ai(state, i, bx, bz);
            continue;
        }

        let is_chaser = match p.team {
            Team::Blue => blue_chaser == Some(i),
            Team::Red => red_chaser == Some(i),
        };

        let team_has_ball = state
            .ball
            .owner
            .map(|o| state.players[o].team == p.team)
            .unwrap_or(false);

        if is_chaser && !team_has_ball {
            // Press the ball or ball carrier
            move_player_toward(state, i, bx, bz, 6.7);

            let dx = bx - p.x;
            let dz = bz - p.z;
            let dist = (dx * dx + dz * dz).sqrt();
            if dist < 1.85 && p.tackle_cd <= 0.0 && state.ball.owner.is_some() {
                state.perform_tackle(i);
            }
        } else {
            let (ax, az) = state.tactical_anchor_for(i);
            let speed = if team_has_ball { 6.2 } else { 5.8 };
            move_player_toward(state, i, ax, az, speed);
        }
    }
}

fn handle_goalkeeper_ai(state: &mut MatchState, idx: usize, bx: f32, bz: f32) {
    let p = state.players[idx];
    let dir = p.team.attack_dir();
    let own_goal_x = -dir * PITCH_HALF_LEN;

    // Rush out if ball is loose inside our penalty area
    let in_own_box = (bx - own_goal_x).abs() < 16.0 && bz.abs() < 16.0;
    let opponent_has_ball = state
        .ball
        .owner
        .map(|o| state.players[o].team != p.team)
        .unwrap_or(false);

    if in_own_box && (state.ball.owner.is_none() || opponent_has_ball) {
        move_player_toward(state, idx, bx, bz, 6.8);
        let dx = bx - p.x;
        let dz = bz - p.z;
        if dx * dx + dz * dz < 1.8 * 1.8 && p.tackle_cd <= 0.0 && opponent_has_ball {
            state.perform_tackle(idx);
        }
    } else {
        let (ax, az) = state.tactical_anchor_for(idx);
        move_player_toward(state, idx, ax, az, 5.6);
        // Always face the ball
        let fx = bx - p.x;
        let fz = bz - p.z;
        let len = (fx * fx + fz * fz).sqrt().max(0.01);
        state.players[idx].facing_x = fx / len;
        state.players[idx].facing_z = fz / len;
    }
}

fn handle_ai_with_ball(state: &mut MatchState, idx: usize) {
    let p = state.players[idx];
    let dir = p.team.attack_dir();

    if p.role == Role::Gk {
        // GK immediately passes to a teammate or clears
        if p.kick_cd <= 0.0 {
            state.kick_pass(idx);
        }
        return;
    }

    let goal_x = dir * PITCH_HALF_LEN;
    let dist_to_goal = ((goal_x - p.x).powi(2) + p.z.powi(2)).sqrt();

    // Shoot if within range
    if dist_to_goal < 24.5 && p.kick_cd <= 0.0 {
        state.kick_shoot(idx);
        return;
    }

    // Check if an opponent is pressing closely
    let opp_start = if p.team == Team::Blue { 11 } else { 0 };
    let mut nearest_opp_d2 = f32::MAX;
    let mut avoid_x = 0.0;
    let mut avoid_z = 0.0;

    for o in opp_start..(opp_start + 11) {
        let dx = p.x - state.players[o].x;
        let dz = p.z - state.players[o].z;
        let d2 = dx * dx + dz * dz;
        if d2 < nearest_opp_d2 {
            nearest_opp_d2 = d2;
        }
        if d2 < 25.0 && d2 > 0.01 {
            let d = d2.sqrt();
            avoid_x += (dx / d) * (5.0 - d) * 0.4;
            avoid_z += (dz / d) * (5.0 - d) * 0.4;
        }
    }

    if nearest_opp_d2 < 18.0 && p.kick_cd <= 0.0 {
        state.kick_pass(idx);
        return;
    }

    // Dribble toward opponent goal while steering slightly away from defenders
    let target_x = (goal_x + avoid_x).clamp(-PITCH_HALF_LEN + 2.0, PITCH_HALF_LEN - 2.0);
    let target_z = (p.z * 0.6 + avoid_z).clamp(-26.0, 26.0);
    move_player_toward(state, idx, target_x, target_z, 6.2);
}

fn closest_outfield_to_ball(state: &MatchState, team: Team) -> Option<usize> {
    let start = if team == Team::Blue { 1 } else { 12 };
    let end = if team == Team::Blue { 11 } else { 22 };
    let bx = state.ball.pos.x;
    let bz = state.ball.pos.z;

    let mut best_idx = None;
    let mut best_d2 = f32::MAX;

    for i in start..end {
        if state.players[i].stun_cd > 0.0 {
            continue;
        }
        let dx = state.players[i].x - bx;
        let dz = state.players[i].z - bz;
        let d2 = dx * dx + dz * dz;
        if d2 < best_d2 {
            best_d2 = d2;
            best_idx = Some(i);
        }
    }

    best_idx
}

fn move_player_toward(state: &mut MatchState, idx: usize, tx: f32, tz: f32, max_speed: f32) {
    let dx = tx - state.players[idx].x;
    let dz = tz - state.players[idx].z;
    let dist = (dx * dx + dz * dz).sqrt();

    if dist < 0.35 {
        state.players[idx].vx = 0.0;
        state.players[idx].vz = 0.0;
        return;
    }

    let speed = if dist < 1.5 {
        max_speed * (dist / 1.5).max(0.25)
    } else {
        max_speed
    };

    let nx = dx / dist;
    let nz = dz / dist;
    state.players[idx].vx = nx * speed;
    state.players[idx].vz = nz * speed;
    state.players[idx].facing_x = nx;
    state.players[idx].facing_z = nz;
}
