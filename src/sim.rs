//! Pure 3D football physics, match rules, and state machine (zero macroquad dependencies).

use crate::ai;
use crate::formations::{dynamic_anchor, formation_slots, kickoff_position, Formation, Role, Team};

pub const FIXED_DT: f32 = 1.0 / 60.0;
pub const PITCH_HALF_LEN: f32 = 52.5;
pub const PITCH_HALF_WID: f32 = 34.0;
pub const GOAL_HALF_WID: f32 = 3.66;
pub const GOAL_HEIGHT: f32 = 2.44;
pub const GOAL_DEPTH: f32 = 2.2;
pub const POST_RADIUS: f32 = 0.08;
pub const BALL_RADIUS: f32 = 0.22;
pub const PLAYER_RADIUS: f32 = 0.55;
pub const GRAVITY: f32 = -22.0;
pub const MATCH_DURATION_SECS: f32 = 180.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3Sim {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3Sim {
    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ControlInput {
    pub move_x: f32,
    pub move_z: f32,
    pub sprint: bool,
    pub pass_pressed: bool,
    pub shoot_pressed: bool,
    pub lob_pressed: bool,
    pub toggle_formation_pressed: bool,
    pub restart_pressed: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub pos: Vec3Sim,
    pub vel: Vec3Sim,
    pub owner: Option<usize>,
    pub last_touch_team: Option<Team>,
    pub pickup_lock: f32,
    pub spin_angle: f32,
}

impl Default for Ball {
    fn default() -> Self {
        Self {
            pos: Vec3Sim::new(0.0, BALL_RADIUS, 0.0),
            vel: Vec3Sim::default(),
            owner: None,
            last_touch_team: None,
            pickup_lock: 0.0,
            spin_angle: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Player {
    pub team: Team,
    pub slot: usize,
    pub role: Role,
    pub x: f32,
    pub z: f32,
    pub vx: f32,
    pub vz: f32,
    pub facing_x: f32,
    pub facing_z: f32,
    pub stamina: f32,
    pub kick_cd: f32,
    pub tackle_cd: f32,
    pub stun_cd: f32,
}

impl Player {
    fn new(team: Team, slot: usize, role: Role, x: f32, z: f32) -> Self {
        Self {
            team,
            slot,
            role,
            x,
            z,
            vx: 0.0,
            vz: 0.0,
            facing_x: team.attack_dir(),
            facing_z: 0.0,
            stamina: 1.0,
            kick_cd: 0.0,
            tackle_cd: 0.0,
            stun_cd: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MatchPhase {
    Playing,
    GoalCelebration { scorer_team: Team, timer: f32 },
    FullTime,
}

pub struct MatchState {
    pub players: [Player; 22],
    pub ball: Ball,
    pub active_blue: usize,
    pub blue_formation: Formation,
    pub red_formation: Formation,
    pub blue_score: u32,
    pub red_score: u32,
    pub time_remaining: f32,
    pub phase: MatchPhase,
    pub kickoff_team: Team,
    pub last_event: &'static str,
    pub event_timer: f32,
}

impl MatchState {
    pub fn new() -> Self {
        let blue_formation = Formation::F433;
        let red_formation = Formation::F442;
        let mut players = [Player::new(Team::Blue, 0, Role::Gk, 0.0, 0.0); 22];

        let blue_slots = formation_slots(blue_formation);
        for slot in 0..11 {
            let (x, z) = kickoff_position(Team::Blue, blue_formation, slot, true);
            players[slot] = Player::new(Team::Blue, slot, blue_slots[slot].0, x, z);
        }

        let red_slots = formation_slots(red_formation);
        for slot in 0..11 {
            let (x, z) = kickoff_position(Team::Red, red_formation, slot, false);
            players[11 + slot] = Player::new(Team::Red, slot, red_slots[slot].0, x, z);
        }

        Self {
            players,
            ball: Ball::default(),
            active_blue: 9,
            blue_formation,
            red_formation,
            blue_score: 0,
            red_score: 0,
            time_remaining: MATCH_DURATION_SECS,
            phase: MatchPhase::Playing,
            kickoff_team: Team::Blue,
            last_event: "KICKOFF",
            event_timer: 2.0,
        }
    }

    pub fn reset_match(&mut self) {
        self.blue_score = 0;
        self.red_score = 0;
        self.time_remaining = MATCH_DURATION_SECS;
        self.kickoff_team = Team::Blue;
        self.phase = MatchPhase::Playing;
        self.setup_kickoff(Team::Blue);
        self.last_event = "KICKOFF";
        self.event_timer = 2.0;
    }

    pub fn setup_kickoff(&mut self, kicking_team: Team) {
        self.kickoff_team = kicking_team;
        self.ball = Ball::default();

        let blue_slots = formation_slots(self.blue_formation);
        for slot in 0..11 {
            let (x, z) = kickoff_position(
                Team::Blue,
                self.blue_formation,
                slot,
                kicking_team == Team::Blue,
            );
            let p = &mut self.players[slot];
            p.role = blue_slots[slot].0;
            p.x = x;
            p.z = z;
            p.vx = 0.0;
            p.vz = 0.0;
            p.facing_x = 1.0;
            p.facing_z = 0.0;
            p.kick_cd = 0.0;
            p.tackle_cd = 0.0;
            p.stun_cd = 0.0;
        }

        let red_slots = formation_slots(self.red_formation);
        for slot in 0..11 {
            let (x, z) = kickoff_position(
                Team::Red,
                self.red_formation,
                slot,
                kicking_team == Team::Red,
            );
            let p = &mut self.players[11 + slot];
            p.role = red_slots[slot].0;
            p.x = x;
            p.z = z;
            p.vx = 0.0;
            p.vz = 0.0;
            p.facing_x = -1.0;
            p.facing_z = 0.0;
            p.kick_cd = 0.0;
            p.tackle_cd = 0.0;
            p.stun_cd = 0.0;
        }

        self.active_blue = 9;
    }

    /// Advances the entire 3D simulation by one fixed timestep (`FIXED_DT`).
    pub fn step(&mut self, input: &ControlInput) {
        if input.toggle_formation_pressed {
            self.blue_formation = self.blue_formation.toggle();
            self.last_event = if self.blue_formation == Formation::F433 {
                "BLUE: 4-3-3"
            } else {
                "BLUE: 4-4-2"
            };
            self.event_timer = 1.5;
        }

        if input.restart_pressed {
            self.reset_match();
            return;
        }

        if self.event_timer > 0.0 {
            self.event_timer = (self.event_timer - FIXED_DT).max(0.0);
        }

        match self.phase {
            MatchPhase::FullTime => {
                return;
            }
            MatchPhase::GoalCelebration {
                scorer_team,
                mut timer,
            } => {
                timer -= FIXED_DT;
                self.step_ball_physics(true);
                if timer <= 0.0 {
                    self.phase = MatchPhase::Playing;
                    self.setup_kickoff(scorer_team.opponent());
                } else {
                    self.phase = MatchPhase::GoalCelebration { scorer_team, timer };
                }
                return;
            }
            MatchPhase::Playing => {}
        }

        // Update match clock
        self.time_remaining = (self.time_remaining - FIXED_DT).max(0.0);
        if self.time_remaining <= 0.0 {
            self.phase = MatchPhase::FullTime;
            self.last_event = "FULL TIME";
            self.event_timer = 10.0;
            return;
        }

        // Decrement cooldowns
        if self.ball.pickup_lock > 0.0 {
            self.ball.pickup_lock = (self.ball.pickup_lock - FIXED_DT).max(0.0);
        }
        for p in &mut self.players {
            if p.kick_cd > 0.0 {
                p.kick_cd = (p.kick_cd - FIXED_DT).max(0.0);
            }
            if p.tackle_cd > 0.0 {
                p.tackle_cd = (p.tackle_cd - FIXED_DT).max(0.0);
            }
            if p.stun_cd > 0.0 {
                p.stun_cd = (p.stun_cd - FIXED_DT).max(0.0);
            }
        }

        // Automatic defender switching when Blue does not own the ball
        self.update_active_defender();

        // Handle user actions on active_blue
        self.handle_user_input(input);

        // Run AI decisions for all non-user players
        ai::update_ai_players(self);

        // Apply separation force to prevent clumping
        self.apply_separation_force();

        // Integrate player positions & clamp to pitch
        self.integrate_players();

        // Ball pickup / possession / dribble
        self.update_ball_possession();

        // Step 3D ball physics + goalposts + goal detection
        self.step_ball_physics(false);
    }

    fn update_active_defender(&mut self) {
        if let Some(owner) = self.ball.owner {
            if self.players[owner].team == Team::Blue {
                self.active_blue = owner;
                return;
            }
        }

        let bx = self.ball.pos.x;
        let bz = self.ball.pos.z;
        let cur = self.active_blue.min(10);
        let cur_dx = self.players[cur].x - bx;
        let cur_dz = self.players[cur].z - bz;
        let cur_dist_sq = cur_dx * cur_dx + cur_dz * cur_dz;

        let mut best_idx = cur;
        let mut best_dist_sq = cur_dist_sq;

        // Prefer outfield players (1..11)
        for i in 1..11 {
            if self.players[i].stun_cd > 0.0 {
                continue;
            }
            let dx = self.players[i].x - bx;
            let dz = self.players[i].z - bz;
            let d2 = dx * dx + dz * dz;
            if d2 + 2.5 < best_dist_sq {
                best_dist_sq = d2;
                best_idx = i;
            }
        }
        self.active_blue = best_idx;
    }

    fn handle_user_input(&mut self, input: &ControlInput) {
        let idx = self.active_blue.min(10);
        if self.players[idx].stun_cd > 0.0 {
            return;
        }

        // Movement
        let mag = (input.move_x * input.move_x + input.move_z * input.move_z).sqrt();
        let (nx, nz) = if mag > 0.08 {
            let scale = mag.min(1.0) / mag;
            (input.move_x * scale, input.move_z * scale)
        } else {
            (0.0, 0.0)
        };

        let sprinting = input.sprint && self.players[idx].stamina > 0.08 && mag > 0.1;
        let max_speed = if sprinting { 9.2 } else { 6.9 };
        let has_ball = self.ball.owner == Some(idx);
        let speed = if has_ball { max_speed * 0.90 } else { max_speed };

        if sprinting {
            self.players[idx].stamina = (self.players[idx].stamina - 0.28 * FIXED_DT).max(0.0);
        } else {
            self.players[idx].stamina = (self.players[idx].stamina + 0.18 * FIXED_DT).min(1.0);
        }

        self.players[idx].vx = nx * speed;
        self.players[idx].vz = nz * speed;
        if mag > 0.1 {
            self.players[idx].facing_x = nx / mag.min(1.0);
            self.players[idx].facing_z = nz / mag.min(1.0);
        }

        if has_ball {
            if input.shoot_pressed {
                self.kick_shoot(idx);
            } else if input.lob_pressed {
                self.kick_lob(idx);
            } else if input.pass_pressed {
                self.kick_pass(idx);
            }
        } else {
            // Defending actions
            if input.pass_pressed {
                self.manual_switch_blue();
            } else if input.shoot_pressed && self.players[idx].tackle_cd <= 0.0 {
                self.perform_tackle(idx);
            }
        }
    }

    fn manual_switch_blue(&mut self) {
        let bx = self.ball.pos.x;
        let bz = self.ball.pos.z;
        let mut best_idx = self.active_blue;
        let mut best_d2 = f32::MAX;
        for i in 1..11 {
            if i == self.active_blue {
                continue;
            }
            let dx = self.players[i].x - bx;
            let dz = self.players[i].z - bz;
            let d2 = dx * dx + dz * dz;
            if d2 < best_d2 {
                best_d2 = d2;
                best_idx = i;
            }
        }
        self.active_blue = best_idx;
    }

    pub fn kick_pass(&mut self, passer_idx: usize) {
        let passer = self.players[passer_idx];
        let team = passer.team;
        let start = if team == Team::Blue { 0 } else { 11 };
        let end = start + 11;

        // Find best teammate aligned with facing direction
        let mut best_mate = None;
        let mut best_score = f32::NEG_INFINITY;

        for i in start..end {
            if i == passer_idx {
                continue;
            }
            let dx = self.players[i].x - passer.x;
            let dz = self.players[i].z - passer.z;
            let dist = (dx * dx + dz * dz).sqrt();
            if dist < 1.5 || dist > 48.0 {
                continue;
            }
            let dot = (dx * passer.facing_x + dz * passer.facing_z) / dist;
            let score = dot * 2.2 - dist * 0.03;
            if score > best_score {
                best_score = score;
                best_mate = Some(i);
            }
        }

        let (tx, tz) = if let Some(mate_idx) = best_mate {
            let mate = self.players[mate_idx];
            // Lead pass slightly
            let lead_x = mate.x + mate.vx * 0.25;
            let lead_z = mate.z + mate.vz * 0.25;
            if team == Team::Blue {
                self.active_blue = mate_idx;
            }
            (lead_x - passer.x, lead_z - passer.z)
        } else {
            (passer.facing_x * 16.0, passer.facing_z * 16.0)
        };

        let dist = (tx * tx + tz * tz).sqrt().max(0.01);
        let power = (13.0 + dist * 0.35).clamp(14.0, 26.0);

        self.ball.owner = None;
        self.ball.pickup_lock = 0.18;
        self.ball.last_touch_team = Some(team);
        self.ball.vel = Vec3Sim::new((tx / dist) * power, 1.5, (tz / dist) * power);
        self.players[passer_idx].kick_cd = 0.25;
    }

    pub fn kick_lob(&mut self, passer_idx: usize) {
        let passer = self.players[passer_idx];
        let dir = passer.team.attack_dir();
        let fx = if passer.facing_x.abs() < 0.2 && passer.facing_z.abs() < 0.2 {
            dir
        } else {
            passer.facing_x
        };
        let fz = passer.facing_z;
        let len = (fx * fx + fz * fz).sqrt().max(0.01);

        self.ball.owner = None;
        self.ball.pickup_lock = 0.22;
        self.ball.last_touch_team = Some(passer.team);
        self.ball.vel = Vec3Sim::new((fx / len) * 20.5, 9.6, (fz / len) * 20.5);
        self.players[passer_idx].kick_cd = 0.3;
    }

    pub fn kick_shoot(&mut self, shooter_idx: usize) {
        let shooter = self.players[shooter_idx];
        let goal_x = shooter.team.attack_dir() * PITCH_HALF_LEN;
        // Aim toward far corner relative to shooter's Z
        let aim_z = if shooter.z > 0.5 {
            -2.1
        } else if shooter.z < -0.5 {
            2.1
        } else {
            shooter.facing_z * 2.2
        };

        let dx = goal_x - shooter.x;
        let dz = aim_z - shooter.z;
        let dist = (dx * dx + dz * dz).sqrt().max(0.01);
        let power = (24.0 + (45.0 - dist.min(45.0)) * 0.18).clamp(24.0, 32.0);
        let loft = (3.4 + dist * 0.065).clamp(3.6, 6.4);

        self.ball.owner = None;
        self.ball.pickup_lock = 0.22;
        self.ball.last_touch_team = Some(shooter.team);
        self.ball.vel = Vec3Sim::new((dx / dist) * power, loft, (dz / dist) * power);
        self.players[shooter_idx].kick_cd = 0.35;
    }

    pub fn perform_tackle(&mut self, tackler_idx: usize) {
        let tackler = self.players[tackler_idx];
        let dx = self.ball.pos.x - tackler.x;
        let dz = self.ball.pos.z - tackler.z;
        let dist = (dx * dx + dz * dz).sqrt().max(0.01);

        // Lunge toward ball
        self.players[tackler_idx].vx = (dx / dist) * 11.5;
        self.players[tackler_idx].vz = (dz / dist) * 11.5;
        self.players[tackler_idx].tackle_cd = 0.65;

        if dist < 2.1 && self.ball.pos.y < 1.3 {
            if let Some(prev_owner) = self.ball.owner {
                if self.players[prev_owner].team != tackler.team {
                    self.players[prev_owner].stun_cd = 0.55;
                    self.ball.owner = Some(tackler_idx);
                    self.ball.last_touch_team = Some(tackler.team);
                    self.ball.pickup_lock = 0.15;
                }
            } else {
                self.ball.owner = Some(tackler_idx);
                self.ball.last_touch_team = Some(tackler.team);
                self.ball.pickup_lock = 0.15;
            }
        }
    }

    fn apply_separation_force(&mut self) {
        let min_dist = PLAYER_RADIUS * 2.15;
        let min_dist_sq = min_dist * min_dist;

        for i in 0..22 {
            for j in (i + 1)..22 {
                let dx = self.players[j].x - self.players[i].x;
                let dz = self.players[j].z - self.players[i].z;
                let d2 = dx * dx + dz * dz;
                if d2 < min_dist_sq && d2 > 0.0001 {
                    let d = d2.sqrt();
                    let overlap = (min_dist - d) * 0.5;
                    let nx = dx / d;
                    let nz = dz / d;
                    self.players[i].x -= nx * overlap;
                    self.players[i].z -= nz * overlap;
                    self.players[j].x += nx * overlap;
                    self.players[j].z += nz * overlap;
                }
            }
        }
    }

    fn integrate_players(&mut self) {
        for p in &mut self.players {
            if p.stun_cd > 0.0 {
                p.vx *= 0.85;
                p.vz *= 0.85;
            }
            p.x += p.vx * FIXED_DT;
            p.z += p.vz * FIXED_DT;
            p.x = p.x.clamp(-PITCH_HALF_LEN - 0.5, PITCH_HALF_LEN + 0.5);
            p.z = p.z.clamp(-PITCH_HALF_WID - 0.5, PITCH_HALF_WID + 0.5);
        }
    }

    fn update_ball_possession(&mut self) {
        if let Some(owner_idx) = self.ball.owner {
            let p = self.players[owner_idx];
            if p.stun_cd > 0.0 {
                self.ball.owner = None;
                return;
            }
            // Keep ball at feet in facing direction
            let dribble_dist = PLAYER_RADIUS + BALL_RADIUS + 0.12;
            self.ball.pos.x = p.x + p.facing_x * dribble_dist;
            self.ball.pos.z = p.z + p.facing_z * dribble_dist;
            self.ball.pos.y = BALL_RADIUS;
            self.ball.vel = Vec3Sim::new(p.vx, 0.0, p.vz);
            let speed = (p.vx * p.vx + p.vz * p.vz).sqrt();
            self.ball.spin_angle += (speed / BALL_RADIUS) * FIXED_DT;
            return;
        }

        if self.ball.pickup_lock > 0.0 || self.ball.pos.y > 1.35 {
            return;
        }

        // Find closest eligible player within pickup radius
        let pickup_r = PLAYER_RADIUS + BALL_RADIUS + 0.35;
        let pickup_r_sq = pickup_r * pickup_r;
        let mut best_idx = None;
        let mut best_d2 = pickup_r_sq;

        for (i, p) in self.players.iter().enumerate() {
            if p.kick_cd > 0.0 || p.stun_cd > 0.0 {
                continue;
            }
            let dx = p.x - self.ball.pos.x;
            let dz = p.z - self.ball.pos.z;
            let d2 = dx * dx + dz * dz;
            if d2 < best_d2 {
                best_d2 = d2;
                best_idx = Some(i);
            }
        }

        if let Some(idx) = best_idx {
            self.ball.owner = Some(idx);
            self.ball.last_touch_team = Some(self.players[idx].team);
            if self.players[idx].team == Team::Blue {
                self.active_blue = idx;
            }
        }
    }

    fn step_ball_physics(&mut self, in_goal_net: bool) {
        if self.ball.owner.is_some() && !in_goal_net {
            return;
        }

        // Gravity
        if self.ball.pos.y > BALL_RADIUS || self.ball.vel.y > 0.0 {
            self.ball.vel.y += GRAVITY * FIXED_DT;
        }

        // Integrate position
        self.ball.pos.x += self.ball.vel.x * FIXED_DT;
        self.ball.pos.y += self.ball.vel.y * FIXED_DT;
        self.ball.pos.z += self.ball.vel.z * FIXED_DT;

        let horiz_speed = (self.ball.vel.x * self.ball.vel.x + self.ball.vel.z * self.ball.vel.z).sqrt();
        self.ball.spin_angle += (horiz_speed / BALL_RADIUS) * FIXED_DT;

        // Ground bounce & friction
        if self.ball.pos.y <= BALL_RADIUS {
            self.ball.pos.y = BALL_RADIUS;
            if self.ball.vel.y < -0.9 {
                self.ball.vel.y = -self.ball.vel.y * 0.58;
            } else {
                self.ball.vel.y = 0.0;
            }
            // Ground rolling friction
            let drag = 1.0 - 1.65 * FIXED_DT;
            self.ball.vel.x *= drag;
            self.ball.vel.z *= drag;
        } else {
            // Air drag
            let air_drag = 1.0 - 0.25 * FIXED_DT;
            self.ball.vel.x *= air_drag;
            self.ball.vel.z *= air_drag;
        }

        // 3D Goalposts & Crossbar collisions
        self.collide_goal_frame();

        if in_goal_net {
            // Keep ball inside the net box during celebration
            self.ball.pos.x = self
                .ball
                .pos
                .x
                .clamp(-PITCH_HALF_LEN - GOAL_DEPTH + BALL_RADIUS, PITCH_HALF_LEN + GOAL_DEPTH - BALL_RADIUS);
            self.ball.pos.z = self
                .ball
                .pos
                .z
                .clamp(-GOAL_HALF_WID + BALL_RADIUS, GOAL_HALF_WID - BALL_RADIUS);
            self.ball.pos.y = self.ball.pos.y.min(GOAL_HEIGHT - BALL_RADIUS);
            self.ball.vel.x *= 0.88;
            self.ball.vel.z *= 0.88;
            return;
        }

        // Goal detection
        let in_goal_mouth_z = self.ball.pos.z.abs() < (GOAL_HALF_WID - POST_RADIUS);
        let under_crossbar = self.ball.pos.y < (GOAL_HEIGHT - POST_RADIUS);

        if in_goal_mouth_z && under_crossbar {
            if self.ball.pos.x > PITCH_HALF_LEN + BALL_RADIUS {
                self.blue_score += 1;
                self.phase = MatchPhase::GoalCelebration {
                    scorer_team: Team::Blue,
                    timer: 2.2,
                };
                self.last_event = "GOAL! BLUE SCORES!";
                self.event_timer = 2.2;
                return;
            } else if self.ball.pos.x < -PITCH_HALF_LEN - BALL_RADIUS {
                self.red_score += 1;
                self.phase = MatchPhase::GoalCelebration {
                    scorer_team: Team::Red,
                    timer: 2.2,
                };
                self.last_event = "GOAL! RED SCORES!";
                self.event_timer = 2.2;
                return;
            }
        }

        // Touchline & Goal-line clamping (outside goal mouth)
        if self.ball.pos.z > PITCH_HALF_WID - BALL_RADIUS {
            self.ball.pos.z = PITCH_HALF_WID - BALL_RADIUS;
            self.ball.vel.z = -self.ball.vel.z.abs() * 0.65;
        } else if self.ball.pos.z < -PITCH_HALF_WID + BALL_RADIUS {
            self.ball.pos.z = -PITCH_HALF_WID + BALL_RADIUS;
            self.ball.vel.z = self.ball.vel.z.abs() * 0.65;
        }

        if !in_goal_mouth_z || !under_crossbar {
            if self.ball.pos.x > PITCH_HALF_LEN - BALL_RADIUS {
                self.ball.pos.x = PITCH_HALF_LEN - BALL_RADIUS;
                self.ball.vel.x = -self.ball.vel.x.abs() * 0.65;
            } else if self.ball.pos.x < -PITCH_HALF_LEN + BALL_RADIUS {
                self.ball.pos.x = -PITCH_HALF_LEN + BALL_RADIUS;
                self.ball.vel.x = self.ball.vel.x.abs() * 0.65;
            }
        }
    }

    fn collide_goal_frame(&mut self) {
        let min_r = POST_RADIUS + BALL_RADIUS;
        let goal_xs = [-PITCH_HALF_LEN, PITCH_HALF_LEN];
        let post_zs = [-GOAL_HALF_WID, GOAL_HALF_WID];

        for &gx in &goal_xs {
            // 2 vertical goalposts
            if self.ball.pos.y <= GOAL_HEIGHT + BALL_RADIUS {
                for &pz in &post_zs {
                    let dx = self.ball.pos.x - gx;
                    let dz = self.ball.pos.z - pz;
                    let d2 = dx * dx + dz * dz;
                    if d2 < min_r * min_r && d2 > 0.00001 {
                        let d = d2.sqrt();
                        let nx = dx / d;
                        let nz = dz / d;
                        self.ball.pos.x = gx + nx * min_r;
                        self.ball.pos.z = pz + nz * min_r;
                        let vn = self.ball.vel.x * nx + self.ball.vel.z * nz;
                        if vn < 0.0 {
                            self.ball.vel.x -= 1.72 * vn * nx;
                            self.ball.vel.z -= 1.72 * vn * nz;
                        }
                    }
                }
            }

            // Horizontal crossbar
            if self.ball.pos.z.abs() <= GOAL_HALF_WID + BALL_RADIUS {
                let dx = self.ball.pos.x - gx;
                let dy = self.ball.pos.y - GOAL_HEIGHT;
                let d2 = dx * dx + dy * dy;
                if d2 < min_r * min_r && d2 > 0.00001 {
                    let d = d2.sqrt();
                    let nx = dx / d;
                    let ny = dy / d;
                    self.ball.pos.x = gx + nx * min_r;
                    self.ball.pos.y = GOAL_HEIGHT + ny * min_r;
                    let vn = self.ball.vel.x * nx + self.ball.vel.y * ny;
                    if vn < 0.0 {
                        self.ball.vel.x -= 1.72 * vn * nx;
                        self.ball.vel.y -= 1.72 * vn * ny;
                    }
                }
            }
        }
    }

    pub fn tactical_anchor_for(&self, idx: usize) -> (f32, f32) {
        let p = self.players[idx];
        let form = match p.team {
            Team::Blue => self.blue_formation,
            Team::Red => self.red_formation,
        };
        let team_has_ball = self
            .ball
            .owner
            .map(|o| self.players[o].team == p.team)
            .unwrap_or(false);
        dynamic_anchor(
            p.team,
            form,
            p.slot,
            self.ball.pos.x,
            self.ball.pos.z,
            team_has_ball,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_11v11_initialization() {
        let state = MatchState::new();
        assert_eq!(state.players.len(), 22);
        let blue_count = state.players.iter().filter(|p| p.team == Team::Blue).count();
        let red_count = state.players.iter().filter(|p| p.team == Team::Red).count();
        assert_eq!(blue_count, 11);
        assert_eq!(red_count, 11);
        assert_eq!(state.blue_score, 0);
        assert_eq!(state.red_score, 0);
    }

    #[test]
    fn test_ball_gravity_and_bounce() {
        let mut state = MatchState::new();
        state.ball.owner = None;
        state.ball.pos = Vec3Sim::new(0.0, 5.0, 0.0);
        state.ball.vel = Vec3Sim::new(0.0, 0.0, 0.0);

        for _ in 0..120 {
            state.step_ball_physics(false);
        }

        assert!(state.ball.pos.y >= BALL_RADIUS - 0.001);
        assert!(state.ball.pos.y < 1.5);
    }

    #[test]
    fn test_crossbar_bounce() {
        let mut state = MatchState::new();
        state.ball.owner = None;
        state.ball.pos = Vec3Sim::new(PITCH_HALF_LEN - 0.35, GOAL_HEIGHT, 0.0);
        state.ball.vel = Vec3Sim::new(15.0, 0.0, 0.0);

        for _ in 0..5 {
            state.step_ball_physics(false);
        }

        assert!(state.ball.vel.x < 0.0, "Ball should bounce back off crossbar");
        assert_eq!(state.blue_score, 0);
    }

    #[test]
    fn test_goal_detection_and_kickoff_reset() {
        let mut state = MatchState::new();
        state.ball.owner = None;
        state.ball.pos = Vec3Sim::new(PITCH_HALF_LEN + 0.15, 1.0, 0.0);
        state.ball.vel = Vec3Sim::new(12.0, 0.0, 0.0);

        state.step(&ControlInput::default());
        assert_eq!(state.blue_score, 1);
        assert!(matches!(
            state.phase,
            MatchPhase::GoalCelebration {
                scorer_team: Team::Blue,
                ..
            }
        ));

        // Step through 2.2 seconds of celebration
        for _ in 0..133 {
            state.step(&ControlInput::default());
        }

        assert_eq!(state.phase, MatchPhase::Playing);
        assert_eq!(state.kickoff_team, Team::Red);
        assert!((state.ball.pos.x).abs() < 0.01);
    }

    #[test]
    fn test_separation_prevents_clumping() {
        let mut state = MatchState::new();
        state.players[1].x = 5.0;
        state.players[1].z = 5.0;
        state.players[2].x = 5.05;
        state.players[2].z = 5.0;

        state.apply_separation_force();
        let dx = state.players[2].x - state.players[1].x;
        let dz = state.players[2].z - state.players[1].z;
        let dist = (dx * dx + dz * dz).sqrt();
        assert!(dist >= PLAYER_RADIUS * 2.0);
    }
}
