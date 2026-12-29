//! `spectator-v5`.

use serde::Deserialize;

use super::{RiotClient, region};
use crate::live::{LiveGame, LivePlayer};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Game {
    #[serde(default)]
    game_queue_config_id: u16,
    #[serde(default)]
    game_start_time: i64,
    participants: Vec<Participant>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Participant {
    /// Falta en bots y jugadores ocultos.
    puuid: Option<String>,
    champion_id: u32,
    team_id: u16,
    spell1_id: u32,
    spell2_id: u32,
    perks: Option<Perks>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Perks {
    #[serde(default)]
    perk_ids: Vec<u32>,
    perk_sub_style: Option<u32>,
}

impl RiotClient {
    /// `None` si no está en partida.
    pub async fn live_game(&self, platform: &str, puuid: &str) -> anyhow::Result<Option<LiveGame>> {
        region(platform)?; // rechaza servidores desconocidos
        let path = [
            "lol",
            "spectator",
            "v5",
            "active-games",
            "by-summoner",
            puuid,
        ];
        let game: Option<Game> = self.find(platform, &path, &[]).await?;
        Ok(game.map(|game| convert(game, puuid)))
    }
}

fn convert(game: Game, me: &str) -> LiveGame {
    let players = game
        .participants
        .into_iter()
        .map(|p| LivePlayer {
            champion_id: p.champion_id,
            team: p.team_id,
            me: p.puuid.as_deref() == Some(me),
            spells: [p.spell1_id, p.spell2_id],
            keystone: p.perks.as_ref().and_then(|r| r.perk_ids.first().copied()),
            secondary_tree: p.perks.and_then(|r| r.perk_sub_style),
        })
        .collect();
    LiveGame {
        queue_id: game.game_queue_config_id,
        started_at: game.game_start_time,
        players,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_live_game() {
        let body = r#"{"gameQueueConfigId":420,"participants":[
            {"puuid":"yo","championId":51,"teamId":100,"spell1Id":4,"spell2Id":7,
             "perks":{"perkIds":[8005,1],"perkStyle":8000,"perkSubStyle":8100}},
            {"puuid":null,"championId":1,"teamId":200,"spell1Id":4,"spell2Id":14}]}"#;
        let game = convert(serde_json::from_str(body).unwrap(), "yo");
        assert!(game.players[0].me && !game.players[1].me);
        assert_eq!(game.players[0].keystone, Some(8005));
        assert_eq!(game.players[1].keystone, None);
    }
}
