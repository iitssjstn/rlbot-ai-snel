//! De bouwdoos: eigen beloningen en eigen oefensituaties uit instellingen.toml.
use rlgymppo::rlgym::{GameState, Reward};
use rlgymppo::rocketsim::{ArenaEvent, CarInfo, CarState, Team, Vec3A};

const CAR_MAX_SPEED: f32 = 2300.0;
const BALL_MAX_SPEED: f32 = 6000.0;
const CEILING_Z: f32 = 2044.0;
const BACK_NET_Y: f32 = 6000.0;
const REWARD_KEYS: [&str; 4] = ["naam", "gewicht", "waarde", "wachttijd_seconden"];

/// Ja/nee-voorwaarden.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flag {
    Touch,
    InAir,
    OnWall,
    Supersonic,
    HasFlip,
    BallToGoal,
    BehindBall,
    OwnHalf,
    Scores,
    Bumps,
    PicksBoost,
}

const FLAGS: [(&str, Flag); 11] = [
    ("raakt_bal", Flag::Touch),
    ("auto_in_lucht", Flag::InAir),
    ("auto_op_muur", Flag::OnWall),
    ("supersonic", Flag::Supersonic),
    ("heeft_flip", Flag::HasFlip),
    ("bal_naar_doel", Flag::BallToGoal),
    ("achter_de_bal", Flag::BehindBall),
    ("eigen_helft", Flag::OwnHalf),
    ("scoort", Flag::Scores),
    ("bumpt", Flag::Bumps),
    ("pakt_boost", Flag::PicksBoost),
];

/// Getallen waarop je een minimum (min_...) of maximum (max_...) kunt zetten.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Measure {
    BallHeight,
    CarHeight,
    Speed,
    BallSpeed,
    Boost,
    DistanceToBall,
    OpponentDistance,
    NoseToBall,
    SpeedToBall,
}

const MEASURES: [(&str, Measure); 9] = [
    ("balhoogte", Measure::BallHeight),
    ("autohoogte", Measure::CarHeight),
    ("snelheid", Measure::Speed),
    ("balsnelheid", Measure::BallSpeed),
    ("boost", Measure::Boost),
    ("afstand_tot_bal", Measure::DistanceToBall),
    ("tegenstander_afstand", Measure::OpponentDistance),
    ("neus_naar_bal", Measure::NoseToBall),
    ("snelheid_naar_bal", Measure::SpeedToBall),
];

/// Hoe groot de beloning is als alle voorwaarden kloppen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Amount {
    Fixed,
    BallHeight,
    CarHeight,
    Speed,
    SpeedToBall,
    BallSpeedToGoal,
    NoseToBall,
    Boost,
    NearBall,
    Power,
}

const AMOUNTS: [(&str, Amount); 10] = [
    ("vast", Amount::Fixed),
    ("balhoogte", Amount::BallHeight),
    ("autohoogte", Amount::CarHeight),
    ("snelheid", Amount::Speed),
    ("snelheid_naar_bal", Amount::SpeedToBall),
    ("balsnelheid_naar_doel", Amount::BallSpeedToGoal),
    ("neus_naar_bal", Amount::NoseToBall),
    ("boost", Amount::Boost),
    ("nabijheid_bal", Amount::NearBall),
    ("hardheid", Amount::Power),
];

#[derive(Clone, Debug)]
pub struct Rule {
    /// Naam op het scherm; een keer gemaakt bij het inlezen.
    pub label: &'static str,
    pub weight: f32,
    flags: Vec<(Flag, bool)>,
    limits: Vec<(Measure, bool, f32)>, // (wat, is minimum, grens)
    amount: Amount,
    cooldown_ticks: u64,
}

fn number(value: &toml::Value) -> Option<f64> {
    value
        .as_float()
        .or_else(|| value.as_integer().map(|v| v as f64))
        .filter(|v| v.is_finite())
}

fn names<T>(list: &[(&str, T)]) -> String {
    list.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")
}

pub fn parse_rule(table: &toml::Table) -> Result<Rule, String> {
    let name = table
        .get("naam")
        .and_then(|v| v.as_str())
        .ok_or("elke [[eigen_beloning]] heeft een naam = \"...\" nodig")?;
    let fail = |message: String| format!("eigen beloning '{name}': {message}");
    let weight = table
        .get("gewicht")
        .and_then(number)
        .ok_or_else(|| fail("gewicht = getal ontbreekt".into()))?;

    let mut rule = Rule {
        label: Box::leak(format!("Reward/Eigen {name}").into_boxed_str()),
        weight: weight as f32,
        flags: Vec::new(),
        limits: Vec::new(),
        amount: Amount::Fixed,
        cooldown_ticks: 0,
    };

    if let Some(value) = table.get("waarde") {
        rule.amount = value
            .as_str()
            .and_then(|text| AMOUNTS.iter().find(|(n, _)| *n == text))
            .map(|(_, amount)| *amount)
            .ok_or_else(|| fail(format!("waarde moet een van deze zijn: {}", names(&AMOUNTS))))?;
    }
    if let Some(value) = table.get("wachttijd_seconden") {
        let seconds = number(value)
            .filter(|s| (0.0..=300.0).contains(s))
            .ok_or_else(|| fail("wachttijd_seconden moet tussen 0 en 300 liggen".into()))?;
        rule.cooldown_ticks = (seconds * 120.0) as u64;
    }

    for (key, value) in table {
        let key = key.as_str();
        if REWARD_KEYS.contains(&key) {
            continue;
        }
        if let Some((_, flag)) = FLAGS.iter().find(|(n, _)| *n == key) {
            let wanted = value
                .as_bool()
                .ok_or_else(|| fail(format!("{key} moet true of false zijn")))?;
            rule.flags.push((*flag, wanted));
            continue;
        }
        let limit = key
            .strip_prefix("min_")
            .map(|rest| (rest, true))
            .or_else(|| key.strip_prefix("max_").map(|rest| (rest, false)))
            .and_then(|(rest, is_min)| {
                let found = MEASURES.iter().find(|(n, _)| *n == rest)?;
                Some((found.1, is_min))
            });
        let Some((measure, is_min)) = limit else {
            return Err(fail(format!(
                "onbekende regel '{key}'. Ja/nee: {}. Met min_ of max_: {}",
                names(&FLAGS),
                names(&MEASURES)
            )));
        };
        let bound = number(value).ok_or_else(|| fail(format!("{key} moet een getal zijn")))?;
        rule.limits.push((measure, is_min, bound as f32));
    }
    Ok(rule)
}

fn goal_back(team: Team) -> Vec3A {
    let y = if team == Team::Blue { -BACK_NET_Y } else { BACK_NET_Y };
    Vec3A::new(0.0, y, 321.0)
}

/// Wat er sinds de vorige stap gebeurde.
struct Moment {
    power: f32,
    boost_before: f32,
}

fn flag(flag: Flag, state: &GameState, info: &CarInfo, car: &CarState, moment: &Moment) -> bool {
    let touched = || {
        state
            .events
            .iter()
            .any(|e| matches!(e, ArenaEvent::CarHitBall(h) if h.car_idx == info.idx))
    };
    // +1 = richting het doel van de tegenstander
    let forward = if info.team == Team::Blue { 1.0 } else { -1.0 };
    match flag {
        Flag::Touch => touched(),
        Flag::InAir => !car.is_on_ground(),
        Flag::OnWall => car.is_on_ground() && car.rot_mat.z_axis.z < 0.5 && car.pos.z > 100.0,
        Flag::Supersonic => car.vel.length() >= 2200.0,
        Flag::HasFlip => car.has_flip_or_jump(),
        Flag::BallToGoal => {
            let target = goal_back(info.team.opposite());
            state.ball.vel.dot((target - state.ball.pos).normalize_or_zero()) > 0.0
        }
        Flag::BehindBall => (state.ball.pos.y - car.pos.y) * forward > 0.0,
        Flag::OwnHalf => car.pos.y * forward < 0.0,
        Flag::Scores => state.is_ball_scored() && state.ball.pos.y * forward > 0.0,
        Flag::Bumps => state.events.iter().any(|e| {
            matches!(e, ArenaEvent::CarHitCar(h) if h.bumper_car_idx == info.idx
                && state.cars.iter().any(|(o, _)| o.idx == h.victim_car_idx && o.team != info.team))
        }),
        Flag::PicksBoost => car.boost > moment.boost_before + 0.5,
    }
}

fn measure(what: Measure, state: &GameState, info: &CarInfo, car: &CarState) -> f32 {
    let to_ball = (state.ball.pos - car.pos).normalize_or_zero();
    match what {
        Measure::BallHeight => state.ball.pos.z,
        Measure::CarHeight => car.pos.z,
        Measure::Speed => car.vel.length(),
        Measure::BallSpeed => state.ball.vel.length(),
        Measure::Boost => car.boost,
        Measure::DistanceToBall => car.pos.distance(state.ball.pos),
        Measure::OpponentDistance => state
            .cars
            .iter()
            .filter(|(o, _)| o.team != info.team)
            .map(|(_, c)| c.pos.distance(state.ball.pos))
            .fold(f32::MAX, f32::min),
        Measure::NoseToBall => car.rot_mat.x_axis.dot(to_ball),
        Measure::SpeedToBall => car.vel.dot(to_ball),
    }
}

fn amount(
    kind: Amount,
    state: &GameState,
    info: &CarInfo,
    car: &CarState,
    moment: &Moment,
) -> f32 {
    let to_ball = (state.ball.pos - car.pos).normalize_or_zero();
    match kind {
        Amount::Fixed => 1.0,
        Amount::BallHeight => (state.ball.pos.z / CEILING_Z).clamp(0.0, 1.0),
        Amount::CarHeight => (car.pos.z / CEILING_Z).clamp(0.0, 1.0),
        Amount::Speed => (car.vel.length() / CAR_MAX_SPEED).min(1.0),
        Amount::SpeedToBall => (car.vel.dot(to_ball) / CAR_MAX_SPEED).clamp(0.0, 1.0),
        Amount::BallSpeedToGoal => {
            let target = goal_back(info.team.opposite());
            state.ball.vel.dot((target - state.ball.pos).normalize_or_zero()) / BALL_MAX_SPEED
        }
        Amount::NoseToBall => car.rot_mat.x_axis.dot(to_ball),
        Amount::Boost => (car.boost / 100.0).clamp(0.0, 1.0),
        Amount::NearBall => (1.0 - car.pos.distance(state.ball.pos) / 4000.0).clamp(0.0, 1.0),
        Amount::Power => moment.power,
    }
}

/// Een eigen beloning tijdens de training.
pub struct CustomReward {
    rule: Rule,
    last_ball_vel: Vec3A,
    last_boost: Vec<f32>,
    last_paid: Vec<Option<u64>>,
}

impl CustomReward {
    pub fn new(rule: Rule) -> Self {
        Self {
            rule,
            last_ball_vel: Vec3A::ZERO,
            last_boost: Vec::new(),
            last_paid: Vec::new(),
        }
    }
}

impl<SI> Reward<SI> for CustomReward {
    fn reset(&mut self, state: &GameState, _: &mut SI) {
        self.last_ball_vel = state.ball.vel;
        self.last_boost = state.cars.iter().map(|(_, c)| c.boost).collect();
        self.last_paid = vec![None; state.cars.len()];
    }

    fn get_rewards(&mut self, state: &GameState, _: &mut SI) -> Vec<f32> {
        let power = ((state.ball.vel - self.last_ball_vel).length() / 4000.0).min(1.0);
        self.last_ball_vel = state.ball.vel;
        let mut out = vec![0.0; state.cars.len()];
        for (i, (info, car)) in state.cars.iter().enumerate() {
            let moment = Moment {
                power,
                boost_before: self.last_boost[i],
            };
            self.last_boost[i] = car.boost;

            let waiting = self.last_paid[i]
                .is_some_and(|tick| state.tick_count - tick < self.rule.cooldown_ticks);
            let matches = !waiting
                && self
                    .rule
                    .flags
                    .iter()
                    .all(|(f, wanted)| flag(*f, state, info, car, &moment) == *wanted)
                && self.rule.limits.iter().all(|(what, is_min, bound)| {
                    let value = measure(*what, state, info, car);
                    if *is_min { value >= *bound } else { value <= *bound }
                });
            if matches {
                out[i] = amount(self.rule.amount, state, info, car, &moment);
                self.last_paid[i] = Some(state.tick_count);
            }
        }
        out
    }
}

/// Eigen oefensituatie. Gezien vanuit de aanvaller: +y is richting het doel van de ander.
#[derive(Clone, Debug)]
pub struct Situation {
    pub chance: f64,
    pub ball_pos: [(f32, f32); 3],
    pub ball_vel: [(f32, f32); 3],
    pub distance: (f32, f32),
    pub side: (f32, f32),
    pub boost: (f32, f32),
    pub speed: (f32, f32),
    pub face_ball: bool,
    pub opponent_x: (f32, f32),
    pub opponent_y: (f32, f32),
}

const SITUATION_KEYS: [&str; 15] = [
    "naam",
    "kans",
    "bal_x",
    "bal_y",
    "bal_z",
    "bal_vx",
    "bal_vy",
    "bal_vz",
    "auto_afstand",
    "auto_zijwaarts",
    "auto_boost",
    "auto_snelheid",
    "auto_naar_bal",
    "tegenstander_x",
    "tegenstander_y",
];

pub fn parse_situation(table: &toml::Table) -> Result<Situation, String> {
    let name = table.get("naam").and_then(|v| v.as_str()).unwrap_or("zonder naam");
    let fail = |message: String| format!("situatie '{name}': {message}");
    if let Some(key) = table.keys().find(|k| !SITUATION_KEYS.contains(&k.as_str())) {
        return Err(fail(format!(
            "onbekende regel '{key}'. Mogelijk: {}",
            SITUATION_KEYS.join(", ")
        )));
    }
    // een getal, of [van, tot]
    let range = |key: &str, default: (f32, f32), min: f32, max: f32| {
        let Some(value) = table.get(key) else {
            return Ok(default);
        };
        let pair = match value.as_array() {
            Some(list) if list.len() == 2 => number(&list[0]).zip(number(&list[1])),
            Some(_) => None,
            None => number(value).map(|v| (v, v)),
        };
        match pair {
            Some((a, b)) if a <= b && a >= f64::from(min) && b <= f64::from(max) => {
                Ok((a as f32, b as f32))
            }
            _ => Err(fail(format!(
                "{key} moet een getal of [van, tot] zijn tussen {min} en {max}"
            ))),
        }
    };
    let chance = table
        .get("kans")
        .and_then(number)
        .filter(|c| (0.0..=1.0).contains(c))
        .ok_or_else(|| fail("kans = getal tussen 0 en 1 ontbreekt".into()))?;
    let face_ball = match table.get("auto_naar_bal") {
        Some(v) => v
            .as_bool()
            .ok_or_else(|| fail("auto_naar_bal moet true of false zijn".into()))?,
        None => true,
    };
    Ok(Situation {
        chance,
        ball_pos: [
            range("bal_x", (-3000.0, 3000.0), -3900.0, 3900.0)?,
            range("bal_y", (-3000.0, 3000.0), -4900.0, 4900.0)?,
            range("bal_z", (93.15, 93.15), 93.0, 1900.0)?,
        ],
        ball_vel: [
            range("bal_vx", (0.0, 0.0), -4000.0, 4000.0)?,
            range("bal_vy", (0.0, 0.0), -4000.0, 4000.0)?,
            range("bal_vz", (0.0, 0.0), -4000.0, 4000.0)?,
        ],
        distance: range("auto_afstand", (800.0, 2000.0), -8000.0, 8000.0)?,
        side: range("auto_zijwaarts", (-300.0, 300.0), -6000.0, 6000.0)?,
        boost: range("auto_boost", (30.0, 100.0), 0.0, 100.0)?,
        speed: range("auto_snelheid", (0.0, 1000.0), 0.0, 2300.0)?,
        face_ball,
        opponent_x: range("tegenstander_x", (-1500.0, 1500.0), -3900.0, 3900.0)?,
        opponent_y: range("tegenstander_y", (2000.0, 4800.0), -4900.0, 4900.0)?,
    })
}
