//! Datos de un jugador tal como los ve la interfaz.

use anyhow::Context;
use serde::{Deserialize, Serialize};

use crate::queues::QueueGroup;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub tag: String,
    /// Código del servidor, p. ej. "euw1".
    pub platform: String,
}

impl Account {
    /// Clave local de la cuenta. No depende del PUUID, que cambia con la clave.
    pub fn id(&self) -> String {
        format!("{}#{}@{}", self.name, self.tag, self.platform).to_lowercase()
    }

    /// `riot_id` con la forma `nombre#tag`.
    pub fn parse(riot_id: &str, platform: &str) -> anyhow::Result<Self> {
        let (name, tag) = riot_id
            .split_once('#')
            .map(|(name, tag)| (name.trim(), tag.trim()))
            .filter(|(name, tag)| !name.is_empty() && !tag.is_empty())
            .context("el Riot ID debe tener la forma nombre#tag")?;
        Ok(Self {
            name: name.into(),
            tag: tag.into(),
            platform: platform.trim().to_lowercase(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub account: Account,
    pub puuid: String,
    pub icon_id: u32,
    pub level: u64,
    /// Solo las colas en las que tiene clasificación.
    pub ranks: Vec<Rank>,
    pub masteries: Vec<Mastery>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rank {
    pub queue: QueueGroup,
    pub tier: String,
    pub division: String,
    pub lp: i32,
    pub wins: u32,
    pub losses: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mastery {
    pub champion_id: u32,
    pub level: u32,
    pub points: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_riot_id() {
        let account = Account::parse("Mi Nombre#EUW", "EUW1").unwrap();
        assert_eq!(account.name, "Mi Nombre");
        assert_eq!(account.platform, "euw1");
        assert!(Account::parse("sin etiqueta", "euw1").is_err());
    }
}
