//! Muestra la tier list de una línea con datos en vivo.
//!
//! Uso: cargo run -p lol-core --example tier_list -- mid

use anyhow::Context;
use lol_core::{champions::Position, opgg};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let key = std::env::args().nth(1).unwrap_or_else(|| "mid".to_owned());
    let position = Position::ALL
        .into_iter()
        .find(|position| position.key() == key)
        .context("usa top, jungle, mid, adc o support")?;

    let client = opgg::OpggClient::connect(opgg::URL).await?;
    for entry in client.tier_list(position).await? {
        println!(
            "{:>3}. nivel {}  {:<14} {:>5.1} % victorias  {:>7} partidas",
            entry.rank,
            entry.tier,
            entry.champion,
            entry.win_rate * 100.0,
            entry.plays
        );
    }
    Ok(())
}
