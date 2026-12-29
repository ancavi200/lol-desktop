//! `league-v4` (ligas altas) y nombre de un jugador por su PUUID.

use serde::Deserialize;

use super::{RiotClient, region};
use crate::ladder::{Apex, LadderEntry};
use crate::queues::QueueGroup;

impl RiotClient {
    /// Ordenada de más a menos LP.
    pub async fn ladder(
        &self,
        platform: &str,
        apex: Apex,
        queue: QueueGroup,
    ) -> anyhow::Result<Vec<LadderEntry>> {
        #[derive(Deserialize)]
        struct League {
            entries: Vec<LadderEntry>,
        }
        region(platform)?; // rechaza servidores desconocidos
        let list = match apex {
            Apex::Challenger => "challengerleagues",
            Apex::Grandmaster => "grandmasterleagues",
            Apex::Master => "masterleagues",
        };
        let queue = match queue {
            QueueGroup::Flex => "RANKED_FLEX_SR",
            _ => "RANKED_SOLO_5x5",
        };
        let path = ["lol", "league", "v4", list, "by-queue", queue];
        let mut league: League = self.get(platform, &path, &[]).await?;
        league.entries.sort_by_key(|e| std::cmp::Reverse(e.lp));
        Ok(league.entries)
    }

    /// `nombre#tag` del jugador.
    pub async fn riot_id(&self, platform: &str, puuid: &str) -> anyhow::Result<String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Account {
            game_name: String,
            tag_line: String,
        }
        let path = ["riot", "account", "v1", "accounts", "by-puuid", puuid];
        let account: Account = self.get(region(platform)?, &path, &[]).await?;
        Ok(format!("{}#{}", account.game_name, account.tag_line))
    }
}
