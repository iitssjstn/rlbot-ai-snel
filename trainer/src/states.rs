//! Startsituaties: aftrap (kans uit de instellingen), verdedigen, hoge ballen of vrij spel.
use std::f32::consts::PI;

use rand::RngExt;
use rand::rngs::SmallRng;
use rlgymppo::rlgym::StateSetter;
use rlgymppo::rocketsim::{Arena, BallState, CarCore, Mat3A, PhysState, Team, Vec3A};

use crate::SharedInfo;
use crate::custom::Situation;

const BACK_WALL_Y: f32 = 5120.0;
const BALL_REST_Z: f32 = 93.15;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Defend,
    HighBall,
    Free,
}

pub struct RandomSituation {
    pub kickoff_chance: f64,
    pub custom: Vec<Situation>,
}

fn pick(r: &mut SmallRng, range: (f32, f32)) -> f32 {
    r.random_range(range.0..=range.1)
}

fn apply_custom(s: &Situation, arena: &mut Arena, r: &mut SmallRng) {
    let attacker = if r.random_bool(0.5) { Team::Blue } else { Team::Orange };
    // de situatie is beschreven voor blauw; voor oranje draaien we het veld om
    let turn: f32 = if attacker == Team::Blue { 1.0 } else { -1.0 };
    let turned = |v: Vec3A| Vec3A::new(v.x * turn, v.y * turn, v.z);

    let pos = Vec3A::new(
        pick(r, s.ball_pos[0]),
        pick(r, s.ball_pos[1]),
        pick(r, s.ball_pos[2]),
    );
    let vel = Vec3A::new(
        pick(r, s.ball_vel[0]),
        pick(r, s.ball_vel[1]),
        pick(r, s.ball_vel[2]),
    );
    let mut ball = BallState::DEFAULT;
    ball.phys.pos = turned(pos);
    ball.phys.vel = turned(vel);
    ball.phys.ang_vel = Vec3A::ZERO;
    arena.set_ball_state(ball);

    for idx in 0..arena.num_cars() {
        let attacking = arena.get_car_info_and_state(idx).0.team == attacker;
        let (x, y) = if attacking {
            (pos.x + pick(r, s.side), pos.y - pick(r, s.distance))
        } else {
            (pick(r, s.opponent_x), pick(r, s.opponent_y))
        };
        let spot = Vec3A::new(x.clamp(-3900.0, 3900.0), y.clamp(-4900.0, 4900.0), 17.0);
        let spot = turned(spot);
        let yaw = if attacking && !s.face_ball {
            r.random_range(-PI..PI)
        } else {
            let to_ball = ball.phys.pos - spot;
            to_ball.y.atan2(to_ball.x)
        };
        let speed = if attacking { pick(r, s.speed) } else { 0.0 };
        let boost = if attacking {
            pick(r, s.boost)
        } else {
            r.random_range(0.0..100.0)
        };
        let phys = PhysState {
            pos: spot,
            rot_mat: Mat3A::from_rotation_z(yaw),
            vel: Vec3A::new(yaw.cos(), yaw.sin(), 0.0) * speed,
            ang_vel: Vec3A::ZERO,
        };
        arena.set_car_state(idx, CarCore::grounded(phys, boost));
    }
}

impl StateSetter<SharedInfo> for RandomSituation {
    fn apply(&mut self, arena: &mut Arena, shared: &mut SharedInfo) {
        let r = &mut shared.rng;
        arena.reset_to_random_kickoff(Some(r.random()));
        // eigen situaties uit instellingen.toml gaan voor
        if !self.custom.is_empty() {
            let mut roll: f64 = r.random();
            for situation in &self.custom {
                if roll < situation.chance {
                    apply_custom(situation, arena, r);
                    return;
                }
                roll -= situation.chance;
            }
        }
        if r.random_bool(self.kickoff_chance) {
            return;
        }

        let kind = [Kind::Defend, Kind::HighBall, Kind::Free][r.random_range(0..3)];
        let side: f32 = if r.random_bool(0.5) { 1.0 } else { -1.0 }; // doel onder vuur

        let (pos, vel) = match kind {
            Kind::Defend => {
                let pos = Vec3A::new(
                    r.random_range(-3000.0..3000.0),
                    side * r.random_range(0.0..3000.0),
                    r.random_range(100.0..800.0),
                );
                let target = Vec3A::new(
                    r.random_range(-700.0..700.0),
                    side * BACK_WALL_Y,
                    r.random_range(100.0..500.0),
                );
                (pos, (target - pos).normalize() * r.random_range(800.0..2200.0))
            }
            Kind::HighBall => (
                Vec3A::new(
                    r.random_range(-3000.0..3000.0),
                    r.random_range(-4000.0..4000.0),
                    r.random_range(600.0..1700.0),
                ),
                Vec3A::new(
                    r.random_range(-700.0..700.0),
                    r.random_range(-700.0..700.0),
                    r.random_range(-300.0..900.0),
                ),
            ),
            Kind::Free => (
                Vec3A::new(
                    r.random_range(-3500.0..3500.0),
                    r.random_range(-4200.0..4200.0),
                    BALL_REST_Z,
                ),
                Vec3A::new(
                    r.random_range(-1200.0..1200.0),
                    r.random_range(-1200.0..1200.0),
                    0.0,
                ),
            ),
        };

        let mut ball = BallState::DEFAULT;
        ball.phys.pos = pos;
        ball.phys.vel = vel;
        ball.phys.ang_vel = Vec3A::ZERO;
        arena.set_ball_state(ball);

        let mut placed = vec![pos];
        for idx in 0..arena.num_cars() {
            let team = arena.get_car_info_and_state(idx).0.team;
            let own: f32 = if team == Team::Blue { -1.0 } else { 1.0 };
            let spot = loop {
                let mut spot = Vec3A::new(
                    r.random_range(-3500.0..3500.0),
                    r.random_range(-4500.0..4500.0),
                    17.0,
                );
                if kind == Kind::Defend && own == side {
                    spot.y = own * r.random_range(2000.0..4800.0); // verdediger op eigen helft
                }
                let free = placed
                    .iter()
                    .all(|o| (spot.x - o.x).hypot(spot.y - o.y) > 500.0);
                if free {
                    break spot;
                }
            };
            placed.push(spot);

            let yaw: f32 = r.random_range(-PI..PI);
            let phys = PhysState {
                pos: spot,
                rot_mat: Mat3A::from_rotation_z(yaw),
                vel: Vec3A::new(yaw.cos(), yaw.sin(), 0.0) * r.random_range(0.0..1500.0),
                ang_vel: Vec3A::ZERO,
            };
            arena.set_car_state(idx, CarCore::grounded(phys, r.random_range(0.0..100.0)));
        }
    }
}
