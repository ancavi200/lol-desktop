//! Clasificación de las ligas más altas.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apex {
    Challenger,
    Grandmaster,
    Master,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LadderEntry {
    pub puuid: String,
    #[serde(rename(deserialize = "leaguePoints", serialize = "leaguePoints"))]
    pub lp: i32,
    pub wins: u32,
    pub losses: u32,
}
