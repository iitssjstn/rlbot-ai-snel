//! Startsituaties: aftrap (kans uit de instellingen), verdedigen, hoge ballen of vrij spel.
use std::f32::consts::PI;

use rand::RngExt;
use rlgymppo::rlgym::StateSetter;
use rlgymppo::rocketsim::{Arena, BallState, CarCore, Mat3A, PhysState, Team, Vec3A};

use crate::SharedInfo;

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
}

impl StateSetter<SharedInfo> for RandomSituation {
    fn apply(&mut self, arena: &mut Arena, shared: &mut SharedInfo) {
        let r = &mut shared.rng;
        arena.reset_to_random_kickoff(Some(r.random()));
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
