#![recursion_limit = "256"]
//! 1v1-training. Fase staat in fase.txt, de waarden per fase in instellingen.toml.
mod beheer;
mod custom;
mod rewards;
mod settings;
mod states;
#[cfg(test)]
mod tests;

use std::path::Path;
use std::sync::Arc;
use std::thread::available_parallelism;

use burn::tensor::Device;
use rand::rngs::SmallRng;
use rand::{Rng, SeedableRng, rng};
use rlgymppo::rlgym::{Env, GameState, SharedInfoProvider, Truncate};
use rlgymppo::rocketsim::{Arena, ArenaEvent, CarBodyConfig, GameMode, Team, init_from_default};
use rlgymppo::utils::actions::DefaultAction;
use rlgymppo::utils::obs::AdvancedObs;
use rlgymppo::utils::shared_info::{SharedInfoReport, SharedInfoRng};
use rlgymppo::utils::terminal::{AnyTerminal, OnGoalCondition};
use rlgymppo::utils::{AvgTracker, Report, rewards::CombinedRewards};
use rlgymppo::{
    LearnerConfig, NormSelection, PpoLearnerConfig, SelfPlayConfig, SkillTrackerConfig,
    any_terminal, default_adamw_optimizer,
};

pub struct SharedInfo {
    pub(crate) rng: SmallRng,
    metrics: Report,
}

impl Default for SharedInfo {
    fn default() -> Self {
        Self {
            rng: SmallRng::seed_from_u64(rng().next_u64()),
            metrics: Report::default(),
        }
    }
}

impl SharedInfoProvider for SharedInfo {
    fn reset(&mut self, _initial_state: &GameState) {}

    fn update(&mut self, game_state: &GameState) {
        for (info, state) in &game_state.cars {
            let dist_to_ball = state.pos.distance(game_state.ball.pos);
            self.metrics["Player/Distance to ball"] += AvgTracker::from(dist_to_ball);

            self.metrics["Player/In Air Ratio"] += AvgTracker::from(!state.is_on_ground());
            self.metrics["Player/Demoed Ratio"] += AvgTracker::from(state.is_demoed);

            self.metrics["Player/Speed"] += AvgTracker::from(state.vel.length());

            let dir_to_ball = (game_state.ball.pos - state.pos).normalize_or_zero();
            let speed_towards_ball = state.vel.dot(dir_to_ball).max(0.0);
            self.metrics["Player/Speed Towards Ball"] += AvgTracker::from(speed_towards_ball);

            self.metrics["Player/Boost"] += AvgTracker::from(state.boost);

            let has_touched = game_state.events.iter().any(
                |event| matches!(event, ArenaEvent::CarHitBall(hit) if hit.car_idx == info.idx),
            );
            self.metrics["Player/Ball Touch Ratio"] += AvgTracker::from(has_touched);
        }

        for event in &game_state.events {
            if let ArenaEvent::CarHitBall(car_hit_ball) = event {
                self.metrics["Player/Touch Height"] +=
                    AvgTracker::from(car_hit_ball.contact_point.z);
            }
        }
    }
}

impl SharedInfoRng for SharedInfo {
    type Rng = SmallRng;

    fn rng(&mut self) -> &mut Self::Rng {
        &mut self.rng
    }
}

impl SharedInfoReport for SharedInfo {
    fn report(&mut self) -> &mut Report {
        &mut self.metrics
    }
}

const NO_TOUCH_TICKS: u64 = 30 * 120;
const MAX_TICKS: u64 = 300 * 120;

/// Stopt een potje na 30 s zonder balcontact of na 5 minuten.
#[derive(Default)]
pub struct Timeouts {
    start: u64,
    last_touch: u64,
}

impl<SI> Truncate<SI> for Timeouts {
    fn reset(&mut self, state: &GameState, _: &mut SI) {
        self.start = state.tick_count;
        self.last_touch = state.tick_count;
    }

    fn should_truncate(&mut self, state: &GameState, _: &mut SI) -> bool {
        if state.events.iter().any(|e| matches!(e, ArenaEvent::CarHitBall(_))) {
            self.last_touch = state.tick_count;
        }
        state.tick_count - self.last_touch >= NO_TOUCH_TICKS
            || state.tick_count - self.start >= MAX_TICKS
    }
}

type TrainingEnv = Env<
    states::RandomSituation,
    AdvancedObs<1>,
    DefaultAction<2, 8, 0>,
    CombinedRewards<SharedInfo>,
    AnyTerminal<SharedInfo>,
    Timeouts,
    SharedInfo,
>;

pub fn create_env(phase: &settings::Phase) -> TrainingEnv {
    let mut arena = Arena::new(GameMode::Soccar);
    arena.add_car(Team::Blue, CarBodyConfig::OCTANE);
    arena.add_car(Team::Orange, CarBodyConfig::OCTANE);

    Env::new(
        arena,
        states::RandomSituation {
            kickoff_chance: phase.kickoff_chance,
            custom: phase.situations.clone(),
        },
        AdvancedObs,
        DefaultAction::default(),
        rewards::for_settings(phase),
        any_terminal![OnGoalCondition],
        Timeouts::default(),
        SharedInfo::default(),
    )
}

pub fn default_config(
    phase: &settings::Phase,
    device: Device,
    render_device: Device,
    skill_tracker_device: Option<Device>,
) -> LearnerConfig {
    // SMOKE=<aantal> is alleen voor de automatische proefrun op GitHub.
    let smoke: Option<u64> = std::env::var("SMOKE").ok().and_then(|v| v.parse().ok());
    let batch_size = if smoke.is_some() { 4_000 } else { phase.batch };
    let num_pools = if smoke.is_some() { 1 } else { 2 };
    let games = if smoke.is_some() { 8 } else { 512 / num_pools };

    LearnerConfig {
        render: false,
        num_pools,
        num_threads_per_pool: (available_parallelism().unwrap().get() / num_pools).max(1),
        num_games_per_pool: games,
        num_additional_iterations: smoke,
        timesteps_per_save: 10_000_000,
        checkpoints_limit: Some(10),
        checkpoints_folder: beheer::CHECKPOINTS.into(),
        checkpoint_callback: Some(Box::new(|checkpoint: &Path| {
            if let Err(error) = beheer::milestone(Path::new("."), checkpoint) {
                eprintln!("Back-up mislukt: {error}");
            }
        })),
        ppo: PpoLearnerConfig {
            timesteps_per_iteration: batch_size,
            batch_size,
            mini_batch_size: if smoke.is_some() { 2_000 } else { 50_000 },
            gpu_timestep_buffer_size: batch_size,
            truncation_value_batch_size: batch_size,
            epochs: phase.epochs,
            learning_rate: phase.learning_rate,
            // aandeel van de maximale entropy
            entropy_scale: phase.entropy,
            max_episode_length: Some((MAX_TICKS / 8) as usize),
            ..Default::default()
        },
        self_play: SelfPlayConfig::default(),
        skill_tracker: SkillTrackerConfig::default(),
        shared_head_layer_sizes: vec![],
        policy_layer_sizes: vec![512; 3],
        critic_layer_sizes: vec![512; 3],
        norm: NormSelection::None,
        device,
        render_device,
        skill_tracker_device,
        #[cfg(feature = "wandb")]
        wandb_project_name: Some("rlgym-ppo".into()),
        #[cfg(feature = "wandb")]
        wandb_run_name: Some("ppo-bot-v1".into()),
        ..Default::default()
    }
}

pub fn run(
    device: Device,
    render_device: Device,
    skill_tracker_device: Option<Device>,
    _async_skill_tracker: bool,
) {
    init_from_default(cfg!(not(debug_assertions))).unwrap();
    let (number, phase) = match beheer::prepare(Path::new(".")) {
        Ok(found) => found,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    println!(
        "Fase {number}: verkenning {}, leersnelheid {}, {} stappen per ronde",
        phase.entropy, phase.learning_rate, phase.batch
    );

    let config = default_config(&phase, device, render_device, skill_tracker_device);
    let phase = Arc::new(phase);
    let mut learner = config.init(move |_| create_env(&phase), default_adamw_optimizer());
    learner.load();
    learner.learn();
}
