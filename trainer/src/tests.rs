use std::path::Path;
use std::sync::Once;
use std::{fs, process};

use rlgymppo::rlgym::{GameState, Reward, StateSetter};
use rlgymppo::rocketsim::{
    ArenaEvent, CarHitBallEvent, CarHitCarEvent, Mat3A, Vec3A, init_from_default,
};

use crate::rewards::*;
use crate::{SharedInfo, beheer, create_env, custom, settings, states};

fn init() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| init_from_default(true).unwrap());
}

/// Auto 0 (blauw) op de grond bij de oorsprong, neus naar +X, bal op 1000 voor hem.
fn scene() -> GameState {
    init();
    let mut env = create_env(&settings::default_phase(1));
    let mut state = env.reset().0;
    for (_, car) in &mut state.cars {
        car.phys.rot_mat = Mat3A::IDENTITY;
        car.phys.vel = Vec3A::ZERO;
        car.phys.ang_vel = Vec3A::ZERO;
        car.boost = 0.0;
    }
    state.cars[0].1.phys.pos = Vec3A::new(0.0, 0.0, 17.0);
    state.cars[1].1.phys.pos = Vec3A::new(0.0, 3000.0, 17.0);
    state.ball.phys.pos = Vec3A::new(1000.0, 0.0, 17.0);
    state.ball.phys.vel = Vec3A::ZERO;
    state.events.clear();
    state
}

fn one(reward: &mut dyn Reward<()>, state: &GameState) -> f32 {
    reward.get_rewards(state, &mut ())[0]
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-3, "{a} != {b}");
}

fn hit(state: &mut GameState) {
    let car_idx = state.cars[0].0.idx;
    state.events.push(ArenaEvent::CarHitBall(CarHitBallEvent {
        car_idx,
        contact_point: Vec3A::ZERO,
        extra_hit_vel: Vec3A::ZERO,
    }));
}

#[test]
fn driving_and_facing() {
    let mut s = scene();
    s.cars[0].1.phys.vel = Vec3A::new(2300.0, 0.0, 0.0);
    near(one(&mut SpeedToBall, &s), 1.0);
    near(one(&mut FaceBall, &s), 1.0);
    near(one(&mut Supersonic, &s), 1.0);
    s.cars[0].1.phys.vel = Vec3A::new(-2300.0, 0.0, 0.0);
    near(one(&mut SpeedToBall, &s), 0.0);
    near(one(&mut Supersonic, &s), 0.0);
}

#[test]
fn touches() {
    let mut s = scene();
    let mut power = PowerShot::default();
    let mut nose = NoseTouch::default();
    power.reset(&s, &mut ());
    Reward::<()>::reset(&mut nose, &s, &mut ());
    near(one(&mut Touch, &s), 0.0);
    hit(&mut s);
    s.ball.phys.vel = Vec3A::new(2000.0, 0.0, 0.0);
    near(one(&mut Touch, &s), 1.0);
    near(one(&mut power, &s), 0.5);
    near(one(&mut nose, &s), 1.0);
}

#[test]
fn goals_and_direction() {
    let mut s = scene();
    s.ball.phys.pos = Vec3A::new(0.0, 5300.0, 100.0);
    assert_eq!(Goal.get_rewards(&s, &mut ()), vec![1.0, -1.0]);
    s.ball.phys.pos = Vec3A::new(0.0, 0.0, 321.0);
    s.ball.phys.vel = Vec3A::new(0.0, 6000.0, 0.0);
    near(VelocityBallToGoal.get_rewards(&s, &mut ())[0], 1.0);
    near(VelocityBallToGoal.get_rewards(&s, &mut ())[1], -1.0);
}

#[test]
fn bump_only_for_the_bumper() {
    let mut s = scene();
    let (a, b) = (s.cars[0].0.idx, s.cars[1].0.idx);
    s.events.push(ArenaEvent::CarHitCar(CarHitCarEvent {
        bumper_car_idx: a,
        victim_car_idx: b,
        contact_point: Vec3A::ZERO,
        is_demo: true,
    }));
    assert_eq!(Bump.get_rewards(&s, &mut ()), vec![2.0, 0.0]);
}

#[test]
fn boost_pickup() {
    let mut s = scene();
    let mut reward = BoostPickup::default();
    Reward::<()>::reset(&mut reward, &s, &mut ());
    s.cars[0].1.boost = 100.0;
    near(one(&mut reward, &s), 1.5);
    near(one(&mut reward, &s), 0.0);
}

#[test]
fn front_flip_forward_not_backward() {
    for (speed, expected) in [(500.0, 1.0), (-500.0, 0.0)] {
        let mut s = scene();
        s.ball.phys.pos = Vec3A::new(3000.0, 0.0, 93.0);
        s.cars[0].1.phys.vel = Vec3A::new(1000.0, 0.0, 0.0);
        let mut reward = FrontFlip::default();
        Reward::<()>::reset(&mut reward, &s, &mut ());
        s.cars[0].1.has_flipped = true;
        s.cars[0].1.phys.vel.x += speed;
        near(one(&mut reward, &s), expected);
    }
}

#[test]
fn every_phase_runs_and_stays_finite() {
    init();
    for phase in 1..=3 {
        let mut env = create_env(&settings::default_phase(phase));
        for _ in 0..20 {
            let mut state = env.reset().0;
            for step in 0..50 {
                let result = env.step(&state, &[(step * 7) % 90, (step * 13) % 90]);
                assert!(result.rewards.iter().all(|r| r.is_finite()));
                assert!(result.obs.iter().all(|o| o.len() == 87 && o.iter().all(|v| v.is_finite())));
                state = result.state;
            }
        }
    }
}

#[test]
fn random_situations_move_the_ball() {
    init();
    let mut env = create_env(&settings::default_phase(2));
    let mut shared = SharedInfo::default();
    let mut moved = 0;
    for _ in 0..200 {
        states::RandomSituation {
            kickoff_chance: 0.5,
            custom: Vec::new(),
        }
        .apply(&mut env.arena, &mut shared);
        let before = env.current_state().ball.pos;
        for _ in 0..30 {
            env.arena.step_tick();
        }
        if env.current_state().ball.pos.distance(before) > 20.0 {
            moved += 1;
        }
    }
    // ongeveer de helft is aftrap (bal ligt stil), de rest moet echt bewegen
    assert!((60..=140).contains(&moved), "{moved} van 200");
}

#[test]
fn phase_change_backs_up_and_resets() {
    let root = std::env::temp_dir().join(format!("rlbot-beheer-{}", process::id()));
    let checkpoint = root.join(beheer::CHECKPOINTS).join("100");
    fs::create_dir_all(&checkpoint).unwrap();
    let stats = "cumulative_timesteps = 250000000\n[return_stat]\nmean = 5.0\nmean_sqr = 9.0\ncount = 10\n";
    fs::write(checkpoint.join("stats.toml"), stats).unwrap();
    fs::write(checkpoint.join("actor.bpk"), "a").unwrap();
    fs::write(checkpoint.join("critic.bpk"), "c").unwrap();
    fs::create_dir_all(root.join(beheer::CHECKPOINTS).join("200")).unwrap(); // half opgeslagen

    fs::write(root.join("fase.txt"), "2").unwrap();
    assert_eq!(beheer::prepare(&root).unwrap().0, 2);
    let new = fs::read_to_string(checkpoint.join("stats.toml")).unwrap();
    assert!(new.contains("count = 0"), "{new}");
    let saved = root.join("backups/voor-fase-2-bij-250m/100/stats.toml");
    assert!(fs::read_to_string(saved).unwrap().contains("count = 10"));
    assert!(root.join("backups/onvolledig-200").exists());

    // zelfde fase, andere beloning: ook een back-up en opnieuw meten
    fs::write(checkpoint.join("stats.toml"), stats).unwrap();
    beheer::prepare(&root).unwrap();
    let same = fs::read_to_string(checkpoint.join("stats.toml")).unwrap();
    assert!(same.contains("count = 10"), "{same}");
    let file = root.join(settings::FILE);
    let edited = fs::read_to_string(&file).unwrap().replace("doelpunt = 200.0", "doelpunt = 300.0");
    fs::write(&file, edited).unwrap();
    beheer::prepare(&root).unwrap();
    assert!(root.join("backups/voor-aanpassing-bij-250m/100/stats.toml").exists());
    let changed = fs::read_to_string(checkpoint.join("stats.toml")).unwrap();
    assert!(changed.contains("count = 0"), "{changed}");

    beheer::milestone(&root, &checkpoint).unwrap();
    assert!(root.join("backups/200m/100/actor.bpk").exists());
    fs::write(root.join("fase.txt"), "9").unwrap();
    assert!(beheer::prepare(Path::new(&root)).is_err());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn default_settings_keep_the_old_weights() {
    let two = settings::default_phase(2);
    assert_eq!(two.weights["doelpunt"], 200.0);
    assert_eq!(two.weights["bal_raken"], 0.0);
    assert_eq!(two.weights.len(), rewards_count());
    assert_eq!(two.batch, 100_000);
    assert!((two.entropy - 0.02).abs() < 1e-6);
}

fn rewards_count() -> usize {
    crate::rewards::names().len()
}

#[test]
fn typos_are_reported() {
    let bad = settings::DEFAULT.replace("doelpunt =", "doelpnt =");
    let error = settings::parse(&bad, 1).unwrap_err().to_string();
    assert!(error.contains("doelpnt"), "{error}");
    let bad = settings::DEFAULT.replace("stappen_per_ronde = 50000", "stappen_per_ronde = 60000");
    assert!(settings::parse(&bad, 1).is_err());
    assert!(settings::parse(settings::DEFAULT, 7).is_err());
}

fn block(text: &str) -> toml::Table {
    text.parse().unwrap()
}

#[test]
fn own_reward_needs_all_conditions_and_waits() {
    let rule = custom::parse_rule(&block(
        "naam = \"t\"\ngewicht = 2.0\nraakt_bal = true\nmin_balhoogte = 400\nwachttijd_seconden = 1.0",
    ))
    .unwrap();
    let mut reward = custom::CustomReward::new(rule);
    let mut s = scene();
    Reward::<()>::reset(&mut reward, &s, &mut ());
    hit(&mut s);
    near(one(&mut reward, &s), 0.0); // bal te laag
    s.ball.phys.pos.z = 800.0;
    near(one(&mut reward, &s), 1.0);
    near(one(&mut reward, &s), 0.0); // wachttijd
    s.tick_count += 121;
    near(one(&mut reward, &s), 1.0);
}

#[test]
fn own_reward_and_situation_typos_are_reported() {
    let error = custom::parse_rule(&block("naam = \"t\"\ngewicht = 1\nraakt_ball = true"))
        .unwrap_err();
    assert!(error.contains("raakt_ball"), "{error}");
    assert!(custom::parse_situation(&block("kans = 0.1\nbal_z = [900, 100]")).is_err());
    assert!(custom::parse_situation(&block("kans = 0.1\nbal_hoogte = 5")).is_err());
}

#[test]
fn own_situation_is_used_for_both_teams() {
    init();
    let situation = custom::parse_situation(&block(
        "kans = 1.0\nbal_x = 0\nbal_y = 1000\nbal_z = 800\nauto_afstand = 1500\nauto_zijwaarts = 0\nauto_boost = 100",
    ))
    .unwrap();
    let mut setter = states::RandomSituation {
        kickoff_chance: 0.5,
        custom: vec![situation],
    };
    let mut env = create_env(&settings::default_phase(3));
    let mut shared = SharedInfo::default();
    let mut sides = [false; 2];
    for _ in 0..40 {
        setter.apply(&mut env.arena, &mut shared);
        let state = env.current_state();
        near(state.ball.pos.z, 800.0);
        near(state.ball.pos.y.abs(), 1000.0);
        let turn = state.ball.pos.y.signum();
        sides[usize::from(turn > 0.0)] = true;
        assert!(state.cars.iter().any(|(_, c)| {
            (c.pos.y * turn + 500.0).abs() < 1.0 && (c.boost - 100.0).abs() < 1e-3
        }));
    }
    assert_eq!(sides, [true, true]);
}

#[test]
fn default_phase_three_has_the_aerial_examples() {
    let three = settings::default_phase(3);
    assert_eq!(three.rules.len(), 1);
    assert_eq!(three.situations.len(), 1);
    assert!(three.reward_signature().contains("echte aerial"));
    assert!(!settings::default_phase(2).reward_signature().contains("Eigen"));
}
