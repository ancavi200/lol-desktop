//! Perfiles: API de Riot. La clave se lee de `RIOT_API_KEY`.

mod history;
mod ladder;
mod limiter;
mod live;

use std::time::Duration;

use anyhow::{Context, bail};
use reqwest::{StatusCode, Url};
use serde::{Deserialize, de::DeserializeOwned};

use crate::profile::{Account, Mastery, Profile, Rank};
use crate::queues::QueueGroup;
pub use history::PAGE;
use limiter::Limiter;

pub struct RiotClient {
    http: reqwest::Client,
    key: String,
    limiter: Limiter,
}

impl RiotClient {
    pub fn from_env() -> anyhow::Result<Self> {
        let key = std::env::var("RIOT_API_KEY")
            .ok()
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty())
            .context("falta la variable de entorno RIOT_API_KEY")?;
        Ok(Self {
            http: reqwest::Client::new(),
            key,
            limiter: Limiter::default(),
        })
    }

    /// Identificador del jugador para la clave actual.
    pub async fn puuid(&self, account: &Account) -> anyhow::Result<String> {
        let found: AccountDto = self
            .get(
                region(&account.platform)?,
                &[
                    "riot",
                    "account",
                    "v1",
                    "accounts",
                    "by-riot-id",
                    &account.name,
                    &account.tag,
                ],
                &[],
            )
            .await?;
        Ok(found.puuid)
    }

    pub async fn profile(&self, account: &Account) -> anyhow::Result<Profile> {
        let platform = account.platform.as_str();
        let puuid = self.puuid(account).await?;
        let summoner: SummonerDto = self
            .get(
                platform,
                &["lol", "summoner", "v4", "summoners", "by-puuid", &puuid],
                &[],
            )
            .await?;
        let leagues: Vec<LeagueDto> = self
            .get(
                platform,
                &["lol", "league", "v4", "entries", "by-puuid", &puuid],
                &[],
            )
            .await?;
        let masteries: Vec<MasteryDto> = self
            .get(
                platform,
                &[
                    "lol",
                    "champion-mastery",
                    "v4",
                    "champion-masteries",
                    "by-puuid",
                    &puuid,
                ],
                &[],
            )
            .await?;

        Ok(Profile {
            account: account.clone(),
            puuid,
            icon_id: summoner.profile_icon_id,
            level: summoner.summoner_level,
            ranks: leagues.into_iter().filter_map(LeagueDto::rank).collect(),
            // Llegan ordenadas por puntos: bastan las diez primeras.
            masteries: masteries
                .into_iter()
                .take(10)
                .map(|mastery| Mastery {
                    champion_id: mastery.champion_id,
                    level: mastery.champion_level,
                    points: mastery.champion_points,
                })
                .collect(),
        })
    }

    async fn get<T: DeserializeOwned>(
        &self,
        host: &str,
        path: &[&str],
        query: &[(&str, &str)],
    ) -> anyhow::Result<T> {
        let found = self.find(host, path, query).await?;
        found.context("Riot no encuentra ese jugador en ese servidor")
    }

    /// Como `get`, pero un 404 es `None`.
    async fn find<T: DeserializeOwned>(
        &self,
        host: &str,
        path: &[&str],
        query: &[(&str, &str)],
    ) -> anyhow::Result<Option<T>> {
        let mut url = Url::parse(&format!("https://{host}.api.riotgames.com"))?;
        if let Ok(mut segments) = url.path_segments_mut() {
            // Codifica espacios y caracteres especiales del nombre.
            segments.clear().extend(path);
        }
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        for attempt in 0..2 {
            self.limiter.acquire().await;
            let response = self
                .http
                .get(url.clone())
                .header("X-Riot-Token", &self.key)
                .send()
                .await
                .context("no se pudo conectar con Riot")?;
            match response.status() {
                StatusCode::TOO_MANY_REQUESTS if attempt == 0 => {
                    let seconds = response
                        .headers()
                        .get("Retry-After")
                        .and_then(|value| value.to_str().ok()?.parse().ok())
                        .unwrap_or(10);
                    tokio::time::sleep(Duration::from_secs(seconds)).await;
                }
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                    bail!("Riot rechaza la clave (las de desarrollo caducan cada 24 horas)")
                }
                StatusCode::NOT_FOUND => return Ok(None),
                status if !status.is_success() => bail!("Riot respondió {status}"),
                _ => return Ok(Some(serde_json::from_str(&response.text().await?)?)),
            }
        }
        bail!("se superó el límite de peticiones de Riot")
    }
}

/// Región para `account-v1`, que no existe en `sea`.
fn region(platform: &str) -> anyhow::Result<&'static str> {
    Ok(match platform {
        "euw1" | "eun1" | "tr1" | "ru" | "me1" => "europe",
        "na1" | "br1" | "la1" | "la2" => "americas",
        "kr" | "jp1" | "oc1" | "sg2" | "tw2" | "vn2" => "asia",
        _ => bail!("servidor desconocido: {platform} (usa euw1, eun1, na1, kr...)"),
    })
}

/// Región para `match-v5`.
fn match_region(platform: &str) -> anyhow::Result<&'static str> {
    Ok(match platform {
        "oc1" | "sg2" | "tw2" | "vn2" => "sea",
        other => region(other)?,
    })
}

#[derive(Deserialize)]
struct AccountDto {
    puuid: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SummonerDto {
    profile_icon_id: u32,
    summoner_level: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LeagueDto {
    queue_type: String,
    tier: Option<String>,
    rank: Option<String>,
    #[serde(default)]
    league_points: i32,
    wins: u32,
    losses: u32,
}

impl LeagueDto {
    fn rank(self) -> Option<Rank> {
        let queue = match self.queue_type.as_str() {
            "RANKED_SOLO_5x5" => QueueGroup::SoloQ,
            "RANKED_FLEX_SR" => QueueGroup::Flex,
            _ => return None,
        };
        Some(Rank {
            queue,
            tier: self.tier?,
            division: self.rank?,
            lp: self.league_points,
            wins: self.wins,
            losses: self.losses,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MasteryDto {
    champion_id: u32,
    champion_level: u32,
    champion_points: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_rift_ranks() {
        let body = r#"[
            {"queueType":"RANKED_SOLO_5x5","tier":"GOLD","rank":"II",
             "leaguePoints":40,"wins":10,"losses":8},
            {"queueType":"CHERRY","wins":1,"losses":1}]"#;
        let leagues: Vec<LeagueDto> = serde_json::from_str(body).unwrap();
        let ranks: Vec<_> = leagues.into_iter().filter_map(LeagueDto::rank).collect();
        assert_eq!(ranks.len(), 1);
        assert_eq!((ranks[0].queue, ranks[0].lp), (QueueGroup::SoloQ, 40));
    }
}
