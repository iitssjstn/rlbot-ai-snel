//! Beschermt je voortgang: fase-bestand, back-ups en reset bij een fase-wissel.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::settings;

pub const CHECKPOINTS: &str = "checkpoints";
const BACKUPS: &str = "backups";
const PHASE_FILE: &str = "fase.txt"; // dit pas jij aan
const ACTIVE_FILE: &str = "fase_actief.txt"; // dit beheert het programma
const MILESTONE: u64 = 100_000_000;

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn read_stats(checkpoint: &Path) -> Option<toml::Table> {
    fs::read_to_string(checkpoint.join("stats.toml")).ok()?.parse().ok()
}

fn steps(stats: &toml::Table) -> u64 {
    stats.get("cumulative_timesteps").and_then(|v| v.as_integer()).unwrap_or(0) as u64
}

/// Kopieert een checkpoint naar backups/<naam>/<nummer>, een keer.
fn backup(root: &Path, checkpoint: &Path, name: &str) -> io::Result<()> {
    let target = root.join(BACKUPS).join(name);
    if target.exists() {
        return Ok(());
    }
    copy_dir(checkpoint, &target.join(checkpoint.file_name().unwrap_or_default()))
}

/// Nieuwste checkpoint. Half opgeslagen mappen gaan opzij, anders crasht het laden.
fn latest(root: &Path) -> io::Result<Option<PathBuf>> {
    let folder = root.join(CHECKPOINTS);
    if !folder.exists() {
        return Ok(None);
    }
    let mut found: Vec<(u64, PathBuf)> = fs::read_dir(&folder)?
        .filter_map(|e| e.ok())
        .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path())))
        .collect();
    found.sort();
    while let Some((number, path)) = found.pop() {
        let complete = read_stats(&path).is_some()
            && path.join("actor.bpk").is_file()
            && path.join("critic.bpk").is_file();
        if complete {
            return Ok(Some(path));
        }
        let aside = root.join(BACKUPS).join(format!("onvolledig-{number}"));
        fs::create_dir_all(root.join(BACKUPS))?;
        fs::rename(&path, aside)?;
    }
    Ok(None)
}

/// Leest fase en instellingen. Bij een fase-wissel of andere beloningen: eerst een back-up.
pub fn prepare(root: &Path) -> io::Result<(usize, settings::Phase)> {
    let phase_file = root.join(PHASE_FILE);
    if !phase_file.exists() {
        fs::write(&phase_file, "1")?;
    }
    let text = fs::read_to_string(&phase_file)?;
    let phase: usize = match text.trim().trim_start_matches('\u{feff}').parse() {
        Ok(p) if p >= 1 => p,
        _ => {
            let msg = format!("fase.txt moet een fasenummer bevatten, niet '{}'", text.trim());
            return Err(io::Error::new(io::ErrorKind::InvalidData, msg));
        }
    };
    // eerst controleren, zodat een typfout niets aan je checkpoints verandert
    let config = settings::load(root, phase)?;
    let signature = config.reward_signature();

    let active = fs::read_to_string(root.join(ACTIVE_FILE)).unwrap_or_default();
    let mut lines = active.lines().map(str::trim);
    let previous_phase = lines.next().and_then(|l| l.parse::<usize>().ok());
    // oudere versies bewaarden alleen het nummer
    let previous_signature = lines.next();

    let new_phase = previous_phase != Some(phase);
    let new_rewards = previous_signature.is_some_and(|old| old != signature);

    let newest = latest(root)?;
    if let Some(checkpoint) = newest.filter(|_| new_phase || new_rewards) {
        let mut stats = read_stats(&checkpoint).expect("net gecontroleerd");
        let millions = steps(&stats) / 1_000_000;
        let name = if new_phase {
            format!("voor-fase-{phase}-bij-{millions}m")
        } else {
            format!("voor-aanpassing-bij-{millions}m")
        };
        backup(root, &checkpoint, &name)?;
        // de schaal van de beloningen verandert, dus opnieuw meten
        let mut reset = toml::Table::new();
        reset.insert("mean".into(), toml::Value::Float(0.0));
        reset.insert("mean_sqr".into(), toml::Value::Float(0.0));
        reset.insert("count".into(), toml::Value::Integer(0));
        stats.insert("return_stat".into(), toml::Value::Table(reset));
        fs::write(checkpoint.join("stats.toml"), stats.to_string())?;
        println!("Fase of beloningen gewijzigd; back-up: backups/{name}");
    }
    fs::write(root.join(ACTIVE_FILE), format!("{phase}\n{signature}"))?;
    Ok((phase, config))
}

/// Na elke save: bewaar elke 100 miljoen steps een versie die nooit verdwijnt.
pub fn milestone(root: &Path, checkpoint: &Path) -> io::Result<()> {
    let Some(stats) = read_stats(checkpoint) else {
        return Ok(());
    };
    let mark = steps(&stats) / MILESTONE * MILESTONE;
    if mark > 0 {
        backup(root, checkpoint, &format!("{}m", mark / 1_000_000))?;
    }
    Ok(())
}
