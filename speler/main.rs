//! Speelt als RLBot v5-bot met het nieuwste checkpoint uit de trainingsmap.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use burn::prelude::*;
use burn::tensor::Device;
use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use rlbot_rocketsim::rlbot::RLBotConnection;
use rlbot_rocketsim::rlbot::agents::{BotAgent, run_bot_agents};
use rlbot_rocketsim::rlbot::flat::{
    ControllableInfo, ControllerState, FieldInfo, GamePacket, MatchConfiguration, MatchPhase,
    PlayerInput,
};
use rlbot_rocketsim::rlbot::util::{AgentEnvironment, PacketQueue};
use rlbot_rocketsim::{GameStateEnricher, MatchContext};
use rlgymppo_model::{NormSelection, Policy, PolicyConfig};
use rlgymppo_rlbot::RlbotAction;
use rlgymppo_utils::actions::DefaultAction;
use rlgymppo_utils::obs::AdvancedObs;
use rlgymppo_utils::rlgym::{Action, GameState, Obs};
use rlgymppo_utils::rocketsim::{CarControls, init_from_default};
use rlgymppo_utils::shared_info::SharedInfoRng;

struct SharedInfo {
    rng: SmallRng,
}

impl SharedInfoRng for SharedInfo {
    type Rng = SmallRng;

    fn rng(&mut self) -> &mut Self::Rng {
        &mut self.rng
    }
}

/// Nieuwste volledig opgeslagen checkpoint.
fn latest_checkpoint() -> PathBuf {
    std::fs::read_dir("checkpoints")
        .expect("map 'checkpoints' niet gevonden: train eerst en zet 'speler' in de trainingsmap")
        .filter_map(Result::ok)
        .filter_map(|e| Some((e.file_name().to_str()?.parse::<u64>().ok()?, e.path())))
        .filter(|(_, p)| p.join("stats.toml").is_file() && p.join("actor.bpk").is_file())
        .max_by_key(|(number, _)| *number)
        .map(|(_, path)| path)
        .expect("nog geen opgeslagen checkpoint: stop de training een keer met q")
}

struct Bot {
    player_index: usize,
    enricher: GameStateEnricher,
    observation: AdvancedObs<1>,
    actions: DefaultAction<2, 8, 0>,
    shared: SharedInfo,
    policy: Policy,
    device: Device,
    held: CarControls,
    next_decision: Option<u32>,
}

impl Bot {
    fn decide(&mut self, frame: u32) {
        let arena = self.enricher.arena_state();
        let state = GameState {
            game_mode: arena.game_mode(),
            tick_count: arena.tick_count,
            ball: arena.ball,
            cars: arena.cars,
            boost_pads: arena.boost_pads,
            events: Vec::new(),
        };
        let observations = self.observation.build_obs(&state, &mut self.shared);
        let masks = self.actions.get_action_masks(&state, &mut self.shared);
        let obs = observations[self.player_index].clone();
        let mask: Vec<f32> = masks[self.player_index]
            .iter()
            .map(|&ok| if ok { 1.0 } else { 0.0 })
            .collect();
        let (obs_len, mask_len) = (obs.len(), mask.len());
        let input = Tensor::<2>::from_data(TensorData::new(obs, [1, obs_len]), &self.device);
        let mask = Tensor::<2>::from_data(TensorData::new(mask, [1, mask_len]), &self.device);
        let probs: Vec<f32> = self
            .policy
            .infer(input, Some(mask))
            .into_data()
            .try_into_vec::<f32>()
            .expect("kansen uitlezen");

        // Kiezen volgens de kansen, net als bij de training (en je Python-bot).
        let mut pick = self.shared.rng.random::<f32>() * probs.iter().sum::<f32>();
        let mut action = probs.len() - 1;
        for (index, p) in probs.iter().enumerate() {
            pick -= p;
            if pick <= 0.0 {
                action = index;
                break;
            }
        }

        self.held = self.actions.get_action(action);
        self.next_decision = Some(frame + 8);
    }
}

impl BotAgent for Bot {
    fn new(
        _team: u32,
        info: ControllableInfo,
        match_config: Arc<MatchConfiguration>,
        field_info: Arc<FieldInfo>,
        _queue: &mut PacketQueue,
    ) -> Self {
        let context = MatchContext::new(&match_config, &field_info).expect("RocketSim-context");
        let device = Device::flex();
        let observation = AdvancedObs::<1>::default();
        let actions = DefaultAction::<2, 8, 0>::default();
        let shared = SharedInfo {
            rng: SmallRng::seed_from_u64(info.identifier as u64),
        };
        // Moet gelijk zijn aan trainer/src/lib.rs.
        let config = PolicyConfig {
            input_size: observation.get_obs_space(&shared),
            action_size: actions.get_action_space(&shared),
            actor_layer_sizes: vec![512; 3],
            shared_head_layer_sizes: vec![],
            norm: NormSelection::None,
        };
        let checkpoint = latest_checkpoint();
        println!("Checkpoint: {}", checkpoint.display());
        let policy = Policy::load(&checkpoint, &config, &device).expect("checkpoint laden");

        Self {
            player_index: info.index as usize,
            enricher: GameStateEnricher::from_match_context(context),
            observation,
            actions,
            shared,
            policy,
            device,
            held: CarControls::default(),
            next_decision: None,
        }
    }

    fn tick(&mut self, packet: &GamePacket, queue: &mut PacketQueue) {
        let frame = packet.match_info.frame_num;
        let playing = matches!(
            packet.match_info.match_phase,
            MatchPhase::Kickoff | MatchPhase::Active
        );
        if self.enricher.update(packet).is_ok()
            && playing
            && packet.players.get(self.player_index).is_some()
            && self.next_decision.is_none_or(|next| frame >= next)
        {
            self.decide(frame);
        }

        let c = self.held;
        queue.push(PlayerInput {
            player_index: self.player_index as u32,
            controller_state: ControllerState {
                throttle: c.throttle,
                steer: c.steer,
                pitch: c.pitch,
                yaw: c.yaw,
                roll: c.roll,
                jump: c.jump,
                boost: c.boost,
                handbrake: c.handbrake,
                use_item: false,
            },
        });
    }
}

fn main() {
    // De exe staat in <trainingsmap>\speler; checkpoints en collision_meshes een map hoger.
    let exe = std::env::current_exe().expect("pad van de speler");
    let own_dir = exe.parent().expect("map van de speler").to_path_buf();
    let log = own_dir.join("speler-fout.txt");
    std::panic::set_hook(Box::new(move |info| {
        eprintln!("{info}");
        let _ = std::fs::write(&log, info.to_string());
    }));
    std::env::set_current_dir(own_dir.parent().unwrap_or(Path::new(".")))
        .expect("trainingsmap openen");
    init_from_default(true).expect("collision_meshes laden");

    let AgentEnvironment {
        server_addr,
        agent_id,
    } = AgentEnvironment::from_env();
    let agent_id = agent_id.unwrap_or_else(|| "local/rlbot-ai-snel".into());
    let connection = RLBotConnection::new(&server_addr).expect("verbinden met RLBot");

    run_bot_agents::<Bot>(agent_id, false, false, connection).expect("RLBot-agent");
}
