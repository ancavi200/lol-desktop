//! Consulta tu perfil y lo deja guardado como cuenta propia.
//!
//! Uso: cargo run -p lol-core --example perfil -- "nombre#tag" euw1
//! La segunda vez basta con: cargo run -p lol-core --example perfil

use anyhow::Context;
use lol_core::{data::DataService, profile::Account};

fn main() -> anyhow::Result<()> {
    let data = DataService::new()?;
    // `DataService` trae su propio tokio; aquí solo hay que esperar.
    let waiter = tokio::runtime::Runtime::new()?;
    let args: Vec<String> = std::env::args().skip(1).collect();

    let account = match args.as_slice() {
        [] => waiter
            .block_on(data.saved_account())
            .context("indica \"nombre#tag\" y servidor la primera vez")?,
        [riot_id] => Account::parse(riot_id, "euw1")?,
        [riot_id, platform, ..] => Account::parse(riot_id, platform)?,
    };

    let profile = waiter.block_on(data.my_profile(account))?;
    let names = waiter
        .block_on(data.champions())
        .unwrap_or_default()
        .by_number;

    let Account {
        name,
        tag,
        platform,
    } = &profile.account;
    println!(
        "{name}#{tag} ({platform}) · nivel {} · icono {}",
        profile.level, profile.icon_id
    );
    if profile.ranks.is_empty() {
        println!("Sin clasificación en SoloQ ni Flex");
    }
    for rank in &profile.ranks {
        println!(
            "{:?}: {} {} · {} LP · {} V / {} D ({} partidas)",
            rank.queue,
            rank.tier,
            rank.division,
            rank.lp,
            rank.wins,
            rank.losses,
            rank.wins + rank.losses
        );
    }
    println!("Maestrías:");
    for mastery in &profile.masteries {
        let champion = names
            .get(&mastery.champion_id)
            .cloned()
            .unwrap_or_else(|| format!("campeón {}", mastery.champion_id));
        println!(
            "  {champion}: nivel {}, {} puntos",
            mastery.level, mastery.points
        );
    }
    Ok(())
}
