//! Actualiza tu historial y muestra estadísticas. Antes hay que haber
//! ejecutado el ejemplo `perfil`.
//!
//! Uso: cargo run -p lol-core --example historial -- [soloq|flex|normales]

use anyhow::Context;
use lol_core::{
    data::DataService,
    matches::{Player, Totals, filter, totals_by},
    queues::{self, QueueGroup},
};

fn main() -> anyhow::Result<()> {
    let group = match std::env::args().nth(1).as_deref() {
        None => None,
        Some("soloq") => Some(QueueGroup::SoloQ),
        Some("flex") => Some(QueueGroup::Flex),
        Some("normales") => Some(QueueGroup::Normal),
        Some(other) => anyhow::bail!("modo desconocido: {other}"),
    };
    let data = DataService::new()?;
    let waiter = tokio::runtime::Runtime::new()?;
    let account = waiter
        .block_on(data.saved_account())
        .context("ejecuta antes el ejemplo `perfil`")?;

    match waiter.block_on(data.sync_history(account.clone())) {
        Ok(new) => println!("Partidas nuevas: {new}"),
        // Sin conexión se muestra lo que ya hay.
        Err(error) => println!("No se pudo actualizar: {error:#}"),
    }
    let matches = waiter.block_on(data.history(account))?;

    println!("\nÚltimas partidas:");
    for game in filter(&matches, group).take(20) {
        let Some(me) = game.players.get(game.me) else {
            continue;
        };
        let queue = queues::find(game.queue_id).map_or("?", |queue| queue.name);
        let result = match (me.remake, me.win) {
            (true, _) => "Remake",
            (false, true) => "Victoria",
            (false, false) => "Derrota",
        };
        println!(
            "  {result:<8} {queue:<20} {:<14} {}/{}/{}  {} min",
            me.champion,
            me.kills,
            me.deaths,
            me.assists,
            game.duration_secs / 60
        );
    }

    let table = |title: &str, key: fn(&Player) -> &str| {
        println!("\nPor {title} (sobre las partidas guardadas):");
        for (name, totals) in totals_by(&matches, group, key) {
            let name = if name.is_empty() {
                "sin posición"
            } else {
                &name
            };
            println!("  {name:<14} {}", summary(&totals));
        }
    };
    table("campeón", |player| &player.champion);
    table("posición", |player| &player.position);
    Ok(())
}

fn summary(totals: &Totals) -> String {
    format!(
        "{:>3} partidas  {:>3.0} % vic.  KDA {:.2}  {:.1} súb/min  {:.0} oro  {:.0} daño  {:.0} visión",
        totals.games,
        totals.win_rate() * 100.0,
        totals.kda(),
        totals.minions_per_minute(),
        totals.gold_per_game(),
        totals.damage_per_game(),
        totals.vision_per_game()
    )
}
