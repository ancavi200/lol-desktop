//! `match-v5`: identificadores y detalle de partidas.

use anyhow::Context;
use serde::Deserialize;

use super::{RiotClient, match_region};
use crate::matches::{Match, Player};

pub const PAGE: usize = 20;

impl RiotClient {
    /// De la más reciente a la más antigua.
    pub async fn match_ids(
        &self,
        platform: &str,
        puuid: &str,
        start: usize,
    ) -> anyhow::Result<Vec<String>> {
        let start = start.to_string();
        let count = PAGE.to_string();
        self.get(
            match_region(platform)?,
            &["lol", "match", "v5", "matches", "by-puuid", puuid, "ids"],
            &[("start", &start), ("count", &count)],
        )
        .await
    }

    pub async fn game(&self, platform: &str, puuid: &str, id: &str) -> anyhow::Result<Match> {
        let dto: MatchDto = self
            .get(
                match_region(platform)?,
                &["lol", "match", "v5", "matches", id],
                &[],
            )
            .await?;
        convert(dto, puuid)
    }
}

#[derive(Deserialize)]
struct MatchDto {
    metadata: Metadata,
    info: Info,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    match_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    game_creation: i64,
    game_duration: u32,
    queue_id: u16,
    participants: Vec<Participant>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
#[derive(Default)]
struct Participant {
    puuid: String,
    riot_id_game_name: String,
    champion_name: String,
    team_position: String,
    team_id: u16,
    win: bool,
    game_ended_in_early_surrender: bool,
    kills: u32,
    deaths: u32,
    assists: u32,
    total_minions_killed: u32,
    neutral_minions_killed: u32,
    gold_earned: u32,
    total_damage_dealt_to_champions: u32,
    vision_score: u32,
    item0: u32,
    item1: u32,
    item2: u32,
    item3: u32,
    item4: u32,
    item5: u32,
    item6: u32,
}

fn convert(dto: MatchDto, puuid: &str) -> anyhow::Result<Match> {
    let info = dto.info;
    let me = info
        .participants
        .iter()
        .position(|p| p.puuid == puuid)
        .context("la partida no incluye al jugador")?;
    let players = info
        .participants
        .into_iter()
        .map(|p| Player {
            name: p.riot_id_game_name,
            champion: p.champion_name,
            position: p.team_position,
            team: p.team_id,
            win: p.win,
            remake: p.game_ended_in_early_surrender,
            kills: p.kills,
            deaths: p.deaths,
            assists: p.assists,
            minions: p.total_minions_killed + p.neutral_minions_killed,
            gold: p.gold_earned,
            damage: p.total_damage_dealt_to_champions,
            vision: p.vision_score,
            items: vec![
                p.item0, p.item1, p.item2, p.item3, p.item4, p.item5, p.item6,
            ],
        })
        .collect();
    Ok(Match {
        id: dto.metadata.match_id,
        started_at: info.game_creation,
        duration_secs: info.game_duration,
        queue_id: info.queue_id,
        me,
        players,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_a_match() {
        let body = r#"{"metadata":{"matchId":"EUW1_1"},"info":{"gameCreation":1,
            "gameDuration":1500,"queueId":420,"participants":[
            {"puuid":"otro"},
            {"puuid":"yo","totalMinionsKilled":100,"neutralMinionsKilled":20}]}}"#;
        let game = convert(serde_json::from_str(body).unwrap(), "yo").unwrap();
        assert_eq!((game.me, game.players[1].minions), (1, 120));
    }
}
