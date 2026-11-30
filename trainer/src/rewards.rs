//! Beloningen: een op een overgezet uit rewards.py. Gewichten staan in instellingen.toml.
use rlgymppo::rlgym::{GameState, Reward};
use rlgymppo::rocketsim::{ArenaEvent, CarInfo, CarState, Team, Vec3A};
use rlgymppo::utils::rewards::CombinedRewards;

use crate::{SharedInfo, custom, settings};

const CAR_MAX_SPEED: f32 = 2300.0;
const CAR_MAX_ANG_VEL: f32 = 5.5;
const BALL_MAX_SPEED: f32 = 6000.0;
const CEILING_Z: f32 = 2044.0;
const BACK_NET_Y: f32 = 6000.0;
const GOAL_HEIGHT: f32 = 642.775;
const SUPERSONIC: f32 = 2200.0;

/// Midden achterin het doel. Blauw verdedigt -Y, oranje +Y.
fn goal_back(team: Team) -> Vec3A {
    let y = if team == Team::Blue { -BACK_NET_Y } else { BACK_NET_Y };
    Vec3A::new(0.0, y, GOAL_HEIGHT / 2.0)
}

fn touched(state: &GameState, car: usize) -> bool {
    state
        .events
        .iter()
        .any(|e| matches!(e, ArenaEvent::CarHitBall(h) if h.car_idx == car))
}

fn flat(v: Vec3A) -> Vec3A {
    Vec3A::new(v.x, v.y, 0.0)
}

fn to_ball(state: &GameState, car: &CarState) -> Vec3A {
    (state.ball.pos - car.pos).normalize_or_zero()
}

/// Beloningen die alleen naar de huidige toestand kijken.
macro_rules! simple {
    ($name:ident, |$state:ident, $info:ident, $car:ident| $body:block) => {
        pub struct $name;
        impl<SI> Reward<SI> for $name {
            fn reset(&mut self, _: &GameState, _: &mut SI) {}
            fn get_rewards(&mut self, $state: &GameState, _: &mut SI) -> Vec<f32> {
                let one = |$info: &CarInfo, $car: &CarState| -> f32 { $body };
                $state.cars.iter().map(|(i, c)| one(i, c)).collect()
            }
        }
    };
}

simple!(Touch, |state, info, _car| {
    f32::from(u8::from(touched(state, info.idx)))
});

simple!(SpeedToBall, |state, _info, car| {
    (car.vel.dot(to_ball(state, car)) / CAR_MAX_SPEED).max(0.0)
});

simple!(FaceBall, |state, _info, car| {
    car.rot_mat.x_axis.dot(to_ball(state, car))
});

simple!(InAir, |_state, _info, car| {
    if car.is_on_ground() { 0.0 } else { 1.0 }
});

simple!(AirTouch, |state, info, car| {
    if car.is_on_ground() || !touched(state, info.idx) {
        return 0.0;
    }
    (state.ball.pos.z / CEILING_Z).min(1.0)
});

simple!(VelocityBallToGoal, |state, info, _car| {
    let target = goal_back(info.team.opposite());
    state.ball.vel.dot((target - state.ball.pos).normalize_or_zero()) / BALL_MAX_SPEED
});

simple!(Goal, |state, info, _car| {
    if !state.is_ball_scored() {
        return 0.0;
    }
    // bal in het oranje doel (+Y) = punt voor blauw
    let scorer = if state.ball.pos.y > 0.0 { Team::Blue } else { Team::Orange };
    if info.team == scorer { 1.0 } else { -1.0 }
});

simple!(GoalSide, |state, info, car| {
    let from_goal = (car.pos - goal_back(info.team)).normalize_or_zero();
    from_goal.dot(to_ball(state, car)).max(0.0)
});

simple!(SaveBoost, |_state, _info, car| {
    (car.boost.max(0.0) / 100.0).sqrt()
});

simple!(AirRoll, |state, _info, car| {
    if car.is_on_ground() || car.pos.z < 300.0 || state.ball.pos.distance(car.pos) > 500.0 {
        return 0.0;
    }
    (car.ang_vel.dot(car.rot_mat.x_axis).abs() / CAR_MAX_ANG_VEL).min(1.0)
});

simple!(PowerSlide, |state, _info, car| {
    if !car.is_on_ground() || car.handbrake_val < 0.5 || car.vel.length() < 800.0 {
        return 0.0;
    }
    let dir = to_ball(state, car);
    if car.rot_mat.x_axis.dot(dir) > 0.7 {
        return 0.0; // bal ligt al voor hem
    }
    let axis = car.rot_mat.x_axis.cross(dir).normalize_or_zero();
    (car.ang_vel.dot(axis) / CAR_MAX_ANG_VEL).clamp(0.0, 1.0)
});

simple!(Supersonic, |state, _info, car| {
    if car.vel.length() < SUPERSONIC {
        return 0.0;
    }
    car.vel.normalize_or_zero().dot(to_ball(state, car)).max(0.0)
});

/// Tegenstander bumpen (1) of demoen (2).
pub struct Bump;
impl<SI> Reward<SI> for Bump {
    fn reset(&mut self, _: &GameState, _: &mut SI) {}
    fn get_rewards(&mut self, state: &GameState, _: &mut SI) -> Vec<f32> {
        state
            .cars
            .iter()
            .map(|(info, _)| {
                let mut best = 0.0_f32;
                for event in &state.events {
                    if let ArenaEvent::CarHitCar(hit) = event {
                        let opponent = state
                            .cars
                            .iter()
                            .any(|(o, _)| o.idx == hit.victim_car_idx && o.team != info.team);
                        if hit.bumper_car_idx == info.idx && opponent {
                            best = best.max(if hit.is_demo { 2.0 } else { 1.0 });
                        }
                    }
                }
                best
            })
            .collect()
    }
}

/// Dodge, binnen 0,3 s op de wielen landen en sneller zijn dan ervoor.
#[derive(Default)]
pub struct Wavedash {
    prev: Vec<(bool, bool, f32)>, // has_flipped, on_ground, snelheid
    dodge: Vec<Option<(u64, f32)>>,
}
impl Wavedash {
    const WINDOW: u64 = 36;
    const FULL_GAIN: f32 = 500.0;
    fn snapshot(car: &CarState) -> (bool, bool, f32) {
        (car.has_flipped, car.is_on_ground(), flat(car.vel).length())
    }
}
impl<SI> Reward<SI> for Wavedash {
    fn reset(&mut self, state: &GameState, _: &mut SI) {
        self.prev = state.cars.iter().map(|(_, c)| Self::snapshot(c)).collect();
        self.dodge = vec![None; state.cars.len()];
    }
    fn get_rewards(&mut self, state: &GameState, _: &mut SI) -> Vec<f32> {
        let mut out = vec![0.0; state.cars.len()];
        for (i, (_, car)) in state.cars.iter().enumerate() {
            let (flipped, on_ground, speed) = Self::snapshot(car);
            let (was_flipped, was_on_ground, old_speed) = self.prev[i];
            if flipped && !was_flipped && !was_on_ground {
                self.dodge[i] = Some((state.tick_count, old_speed));
            }
            if on_ground {
                if let Some((tick, before)) = self.dodge[i].take() {
                    if state.tick_count - tick <= Self::WINDOW && car.rot_mat.z_axis.z > 0.9 {
                        out[i] = ((speed - before).max(0.0) / Self::FULL_GAIN).min(1.0);
                    }
                }
            }
            self.prev[i] = (flipped, on_ground, speed);
        }
        out
    }
}

/// Hard raken: hoe meer de bal van snelheid verandert, hoe meer.
#[derive(Default)]
pub struct PowerShot {
    last: Vec3A,
}
impl<SI> Reward<SI> for PowerShot {
    fn reset(&mut self, state: &GameState, _: &mut SI) {
        self.last = state.ball.vel;
    }
    fn get_rewards(&mut self, state: &GameState, _: &mut SI) -> Vec<f32> {
        let power = ((state.ball.vel - self.last).length() / 4000.0).min(1.0);
        self.last = state.ball.vel;
        state
            .cars
            .iter()
            .map(|(i, _)| if touched(state, i.idx) { power } else { 0.0 })
            .collect()
    }
}

/// Met de neus raken is goed, met de achterkant slecht.
#[derive(Default)]
pub struct NoseTouch {
    last: Vec3A,
}
impl<SI> Reward<SI> for NoseTouch {
    fn reset(&mut self, state: &GameState, _: &mut SI) {
        self.last = state.ball.vel;
    }
    fn get_rewards(&mut self, state: &GameState, _: &mut SI) -> Vec<f32> {
        let power = ((state.ball.vel - self.last).length() / 2000.0).min(1.0);
        self.last = state.ball.vel;
        state
            .cars
            .iter()
            .map(|(i, car)| {
                if touched(state, i.idx) {
                    power * car.rot_mat.x_axis.dot(to_ball(state, car))
                } else {
                    0.0
                }
            })
            .collect()
    }
}

/// Hoog in de lucht je flip terugkrijgen via de bal.
#[derive(Default)]
pub struct FlipReset {
    jumped: Vec<bool>,
}
impl<SI> Reward<SI> for FlipReset {
    fn reset(&mut self, state: &GameState, _: &mut SI) {
        self.jumped = vec![false; state.cars.len()];
    }
    fn get_rewards(&mut self, state: &GameState, _: &mut SI) -> Vec<f32> {
        let mut out = vec![0.0; state.cars.len()];
        for (i, (_, car)) in state.cars.iter().enumerate() {
            let near = state.ball.pos.distance(car.pos) < 200.0;
            if self.jumped[i] && !car.has_jumped && near && car.pos.z > 300.0 {
                out[i] = 1.0;
            }
            self.jumped[i] = car.has_jumped;
        }
        out
    }
}

/// Boost oppakken; een grote pad levert het meest op.
#[derive(Default)]
pub struct BoostPickup {
    last: Vec<f32>,
}
impl<SI> Reward<SI> for BoostPickup {
    fn reset(&mut self, state: &GameState, _: &mut SI) {
        self.last = state.cars.iter().map(|(_, c)| c.boost).collect();
    }
    fn get_rewards(&mut self, state: &GameState, _: &mut SI) -> Vec<f32> {
        let mut out = vec![0.0; state.cars.len()];
        for (i, (_, car)) in state.cars.iter().enumerate() {
            let (now, before) = (car.boost, self.last[i]);
            self.last[i] = now;
            let mut gain = ((now.max(0.0) / 100.0).sqrt() - (before.max(0.0) / 100.0).sqrt()).max(0.0);
            if now - before > 20.0 {
                gain *= 1.5;
            }
            out[i] = gain;
        }
        out
    }
}

/// Vooruit flippen voor snelheid richting de bal, alleen als die nog ver weg is.
#[derive(Default)]
pub struct FrontFlip {
    prev: Vec<(bool, Vec3A)>,
}
impl<SI> Reward<SI> for FrontFlip {
    fn reset(&mut self, state: &GameState, _: &mut SI) {
        self.prev = state.cars.iter().map(|(_, c)| (c.has_flipped, flat(c.vel))).collect();
    }
    fn get_rewards(&mut self, state: &GameState, _: &mut SI) -> Vec<f32> {
        let mut out = vec![0.0; state.cars.len()];
        for (i, (_, car)) in state.cars.iter().enumerate() {
            let (was_flipped, old) = self.prev[i];
            let (flipped, now) = (car.has_flipped, flat(car.vel));
            self.prev[i] = (flipped, now);
            let ball = flat(state.ball.pos - car.pos);
            if !flipped || was_flipped || ball.length() < 1000.0 {
                continue;
            }
            let gain = (now - old).dot(flat(car.rot_mat.x_axis).normalize_or_zero());
            let aim = now.normalize_or_zero().dot(ball.normalize_or_zero());
            out[i] = (gain / 500.0).clamp(0.0, 1.0) * aim.max(0.0);
        }
        out
    }
}

/// Alle beloningen: naam in instellingen.toml, naam op het scherm, functie.
fn table() -> Vec<(&'static str, &'static str, Box<dyn Reward<SharedInfo> + Send>)> {
    vec![
        ("bal_raken", "Reward/Touch", Box::new(Touch)),
        ("snelheid_naar_bal", "Reward/Speed to ball", Box::new(SpeedToBall)),
        ("neus_naar_bal", "Reward/Face ball", Box::new(FaceBall)),
        ("in_de_lucht", "Reward/In air", Box::new(InAir)),
        ("luchtraak", "Reward/Air touch", Box::new(AirTouch)),
        ("bal_richting_doel", "Reward/Ball to goal", Box::new(VelocityBallToGoal)),
        ("doelpunt", "Reward/Goal", Box::new(Goal)),
        ("hard_schot", "Reward/Power shot", Box::new(PowerShot::default())),
        ("neus_raak", "Reward/Nose touch", Box::new(NoseTouch::default())),
        ("powerslide", "Reward/Power slide", Box::new(PowerSlide)),
        ("supersonic", "Reward/Supersonic", Box::new(Supersonic)),
        ("boost_oppakken", "Reward/Boost pickup", Box::new(BoostPickup::default())),
        ("front_flip", "Reward/Front flip", Box::new(FrontFlip::default())),
        ("goede_kant", "Reward/Goal side", Box::new(GoalSide)),
        ("boost_sparen", "Reward/Save boost", Box::new(SaveBoost)),
        ("bump", "Reward/Bump", Box::new(Bump)),
        ("wavedash", "Reward/Wavedash", Box::new(Wavedash::default())),
        ("flip_reset", "Reward/Flip reset", Box::new(FlipReset::default())),
        ("air_roll", "Reward/Air roll", Box::new(AirRoll)),
    ]
}

pub fn names() -> Vec<&'static str> {
    table().into_iter().map(|(key, _, _)| key).collect()
}

/// Vaste en eigen beloningen uit de instellingen. Gewicht 0 = uit.
pub fn for_settings(phase: &settings::Phase) -> CombinedRewards<SharedInfo> {
    type Entry = (&'static str, Box<dyn Reward<SharedInfo> + Send>, f32);
    let own = phase.rules.iter().filter(|r| r.weight != 0.0).map(|rule| -> Entry {
        let reward = custom::CustomReward::new(rule.clone());
        (rule.label, Box::new(reward), rule.weight)
    });
    CombinedRewards::new(
        table()
            .into_iter()
            .filter_map(|(key, name, reward)| {
                let weight = phase.weights.get(key).copied().unwrap_or(0.0);
                (weight != 0.0).then_some((name, reward, weight))
            })
            .chain(own)
            .collect(),
    )
}
