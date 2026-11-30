//! Leest instellingen.toml; zo hoef je voor een aanpassing niets opnieuw te bouwen.
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use crate::{custom, rewards};

pub const FILE: &str = "instellingen.toml";
pub const DEFAULT: &str = include_str!("instellingen.toml");
const HELP_FILE: &str = "uitleg-bouwdoos.txt";
const HELP: &str = include_str!("uitleg-bouwdoos.txt");
const MINI_BATCH: i64 = 50_000;
const KEYS: [&str; 8] = [
    "verkenning",
    "leersnelheid",
    "stappen_per_ronde",
    "epochs",
    "aftrap_kans",
    "beloningen",
    "eigen_beloning",
    "situatie",
];

#[derive(Clone, Debug)]
pub struct Phase {
    pub entropy: f32,
    pub learning_rate: f32,
    pub batch: usize,
    pub epochs: usize,
    pub kickoff_chance: f64,
    pub weights: BTreeMap<String, f32>,
    pub rules: Vec<custom::Rule>,
    pub situations: Vec<custom::Situation>,
}

impl Phase {
    /// Verandert dit, dan verandert de schaal van de beloningen.
    pub fn reward_signature(&self) -> String {
        let fixed = self
            .weights
            .iter()
            .filter(|(_, weight)| **weight != 0.0)
            .map(|(name, weight)| format!("{name}={weight}"));
        let own = self
            .rules
            .iter()
            .filter(|rule| rule.weight != 0.0)
            .map(|rule| format!("{rule:?}").replace('\n', " "));
        fixed.chain(own).collect::<Vec<_>>().join(";")
    }
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{FILE}: {message}"))
}

fn number(value: &toml::Value) -> Option<f64> {
    value
        .as_float()
        .or_else(|| value.as_integer().map(|v| v as f64))
        .filter(|v| v.is_finite())
}

fn within(table: &toml::Table, phase: usize, key: &str, min: f64, max: f64) -> io::Result<f64> {
    let value = table
        .get(key)
        .and_then(number)
        .ok_or_else(|| invalid(format!("[fase.{phase}] mist een getal voor '{key}'")))?;
    if !(min..=max).contains(&value) {
        return Err(invalid(format!(
            "[fase.{phase}] {key} = {value} moet tussen {min} en {max} liggen"
        )));
    }
    Ok(value)
}

/// De blokken [[fase.N.<key>]].
fn blocks<'a>(table: &'a toml::Table, key: &str) -> io::Result<Vec<&'a toml::Table>> {
    let Some(value) = table.get(key) else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .and_then(|list| list.iter().map(|v| v.as_table()).collect())
        .ok_or_else(|| invalid(format!("schrijf [[fase.N.{key}]] met dubbele haken")))
}

/// Haalt een fase uit de tekst en controleert op typfouten.
pub fn parse(text: &str, phase: usize) -> io::Result<Phase> {
    let root: toml::Table = text
        .trim_start_matches('\u{feff}')
        .parse()
        .map_err(|error| invalid(format!("kan niet gelezen worden:\n{error}")))?;
    let table = root
        .get("fase")
        .and_then(|v| v.as_table())
        .and_then(|t| t.get(&phase.to_string()))
        .and_then(|v| v.as_table())
        .ok_or_else(|| invalid(format!("[fase.{phase}] bestaat niet (kijk in fase.txt)")))?;

    if let Some(key) = table.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(invalid(format!("[fase.{phase}] onbekende instelling '{key}'")));
    }

    let rewards_table = table
        .get("beloningen")
        .and_then(|v| v.as_table())
        .ok_or_else(|| invalid(format!("[fase.{phase}.beloningen] ontbreekt")))?;
    let names = rewards::names();
    let mut weights = BTreeMap::new();
    for (name, value) in rewards_table {
        if !names.contains(&name.as_str()) {
            return Err(invalid(format!(
                "onbekende beloning '{name}'. Mogelijk: {}",
                names.join(", ")
            )));
        }
        let weight = number(value)
            .ok_or_else(|| invalid(format!("beloning '{name}' is geen getal")))?;
        weights.insert(name.clone(), weight as f32);
    }
    let rules = blocks(table, "eigen_beloning")?
        .into_iter()
        .map(|block| custom::parse_rule(block).map_err(invalid))
        .collect::<io::Result<Vec<_>>>()?;
    for (index, rule) in rules.iter().enumerate() {
        if rules[..index].iter().any(|other| other.label == rule.label) {
            return Err(invalid(format!("twee keer dezelfde naam: {}", rule.label)));
        }
    }
    let situations = blocks(table, "situatie")?
        .into_iter()
        .map(|block| custom::parse_situation(block).map_err(invalid))
        .collect::<io::Result<Vec<_>>>()?;
    if situations.iter().map(|s| s.chance).sum::<f64>() > 1.0 + 1e-9 {
        return Err(invalid(format!("[fase.{phase}] de kansen van de situaties zijn samen meer dan 1")));
    }

    if weights.values().all(|w| *w == 0.0) && rules.iter().all(|r| r.weight == 0.0) {
        return Err(invalid(format!("[fase.{phase}] alle beloningen staan op 0")));
    }

    let batch = within(table, phase, "stappen_per_ronde", 50_000.0, 1_000_000.0)?;
    if batch % MINI_BATCH as f64 != 0.0 {
        return Err(invalid(format!(
            "[fase.{phase}] stappen_per_ronde moet een veelvoud van {MINI_BATCH} zijn"
        )));
    }

    Ok(Phase {
        entropy: within(table, phase, "verkenning", 0.0, 1.0)? as f32,
        learning_rate: within(table, phase, "leersnelheid", 0.000_001, 0.01)? as f32,
        batch: batch as usize,
        epochs: within(table, phase, "epochs", 1.0, 10.0)? as usize,
        kickoff_chance: within(table, phase, "aftrap_kans", 0.0, 1.0)?,
        weights,
        rules,
        situations,
    })
}

/// Maakt het bestand met de standaard als het ontbreekt en leest de fase.
pub fn load(root: &Path, phase: usize) -> io::Result<Phase> {
    let path = root.join(FILE);
    if !path.exists() {
        fs::write(&path, DEFAULT.replace('\r', "").replace('\n', "\r\n"))?;
    }
    let help = HELP.replace('\r', "").replace('\n', "\r\n");
    fs::write(root.join(HELP_FILE), help)?;
    parse(&fs::read_to_string(&path)?, phase)
}

#[cfg(test)]
pub fn default_phase(phase: usize) -> Phase {
    parse(DEFAULT, phase).expect("standaardinstellingen")
}
