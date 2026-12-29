//! Pure formation definitions and dynamic tactical anchors (zero macroquad dependencies).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Team {
    Blue,
    Red,
}

impl Team {
    #[inline]
    pub fn opponent(self) -> Self {
        match self {
            Team::Blue => Team::Red,
            Team::Red => Team::Blue,
        }
    }

    /// Attacking direction along the X axis (+1.0 for Blue, -1.0 for Red).
    #[inline]
    pub fn attack_dir(self) -> f32 {
        match self {
            Team::Blue => 1.0,
            Team::Red => -1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formation {
    F433,
    F442,
}

impl Formation {
    pub fn label(self) -> &'static str {
        match self {
            Formation::F433 => "4-3-3",
            Formation::F442 => "4-4-2",
        }
    }

    pub fn toggle(self) -> Self {
        match self {
            Formation::F433 => Formation::F442,
            Formation::F442 => Formation::F433,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Gk,
    Def,
    Mid,
    Fwd,
}

/// Base tactical coordinates for Blue (attacking +X, defending -X) on a 105x68m pitch.
/// Slot 0 is always the Goalkeeper.
const SLOTS_433: [(Role, f32, f32); 11] = [
    (Role::Gk, -49.0, 0.0),
    // Back 4
    (Role::Def, -32.0, -21.0),
    (Role::Def, -35.0, -7.5),
    (Role::Def, -35.0, 7.5),
    (Role::Def, -32.0, 21.0),
    // Midfield 3
    (Role::Mid, -12.0, -14.0),
    (Role::Mid, -16.0, 0.0),
    (Role::Mid, -12.0, 14.0),
    // Front 3
    (Role::Fwd, 12.0, -19.0),
    (Role::Fwd, 18.0, 0.0),
    (Role::Fwd, 12.0, 19.0),
];

const SLOTS_442: [(Role, f32, f32); 11] = [
    (Role::Gk, -49.0, 0.0),
    // Back 4
    (Role::Def, -33.0, -21.0),
    (Role::Def, -36.0, -7.5),
    (Role::Def, -36.0, 7.5),
    (Role::Def, -33.0, 21.0),
    // Midfield 4
    (Role::Mid, -8.0, -22.0),
    (Role::Mid, -13.0, -7.5),
    (Role::Mid, -13.0, 7.5),
    (Role::Mid, -8.0, 22.0),
    // Front 2
    (Role::Fwd, 15.0, -8.0),
    (Role::Fwd, 15.0, 8.0),
];

#[inline]
pub fn formation_slots(formation: Formation) -> &'static [(Role, f32, f32); 11] {
    match formation {
        Formation::F433 => &SLOTS_433,
        Formation::F442 => &SLOTS_442,
    }
}

/// Returns the kickoff position `(x, z)` for a player slot, strictly inside their own half.
pub fn kickoff_position(team: Team, formation: Formation, slot: usize, kicking_off: bool) -> (f32, f32) {
    let (role, bx, bz) = formation_slots(formation)[slot.min(10)];

    // Compress into own half for kickoff
    let mut x = if role == Role::Gk {
        -49.5
    } else if kicking_off && slot == 9 {
        -0.8
    } else if kicking_off && slot == 10 && formation == Formation::F442 {
        -1.5
    } else {
        // Map [-36, 18] -> [-38, -3]
        ((bx + 36.0) / 54.0).clamp(0.0, 1.0) * 33.0 - 37.0
    };

    let mut z = bz;
    if kicking_off && slot == 9 {
        z = 0.0;
    } else if !kicking_off && x > -9.8 && z.abs() < 9.5 {
        // Keep defending players outside the 9.15m center circle
        x = -10.0;
    }

    match team {
        Team::Blue => (x, z),
        Team::Red => (-x, -z),
    }
}

/// Computes the dynamic tactical anchor `(x, z)` for an outfield or GK player
/// based on ball position and whether their team currently has possession.
pub fn dynamic_anchor(
    team: Team,
    formation: Formation,
    slot: usize,
    ball_x: f32,
    ball_z: f32,
    team_has_ball: bool,
) -> (f32, f32) {
    let (role, bx, bz) = formation_slots(formation)[slot.min(10)];
    let dir = team.attack_dir();

    // Mirror base coordinates for Red
    let base_x = bx * dir;
    let base_z = bz * dir;

    if role == Role::Gk {
        let gk_x = -49.5 * dir + (ball_x * 0.06).clamp(-2.0, 2.0);
        let gk_z = (ball_z * 0.22).clamp(-3.2, 3.2);
        return (gk_x, gk_z);
    }

    // Shift team shape toward the ball along X and slightly along Z
    let possession_push = if team_has_ball { 8.5 * dir } else { -5.5 * dir };
    let ball_shift_x = ball_x * 0.48;
    let ball_shift_z = ball_z * 0.28;

    let role_scale_x = match role {
        Role::Gk => 0.0,
        Role::Def => 0.75,
        Role::Mid => 1.0,
        Role::Fwd => 1.15,
    };

    let target_x = (base_x + ball_shift_x * role_scale_x + possession_push).clamp(-47.0, 47.0);
    let target_z = (base_z + ball_shift_z).clamp(-31.0, 31.0);

    (target_x, target_z)
}
