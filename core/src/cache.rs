//! Caché local en SQLite, con la fecha y el parche de cada descarga.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

use crate::matches::Match;
use crate::profile::Profile;
use crate::queues::QueueGroup;
use crate::trends::LpPoint;

pub const TTL: Duration = Duration::from_secs(6 * 60 * 60);

pub struct Entry<T> {
    pub value: T,
    pub fetched_at: SystemTime,
    /// Parche vigente al descargar, si se pudo consultar.
    pub patch: Option<String>,
}

impl<T> Entry<T> {
    /// Sirve sin volver a descargar: no ha caducado y es del mismo parche.
    pub fn is_fresh(&self, current_patch: Option<&str>) -> bool {
        self.is_fresh_for(TTL, current_patch)
    }

    pub fn is_fresh_for(&self, max_age: Duration, current_patch: Option<&str>) -> bool {
        let young = self.fetched_at.elapsed().is_ok_and(|age| age < max_age);
        young && current_patch.is_none_or(|current| self.patch.as_deref() == Some(current))
    }
}

pub struct Cache(Connection);

impl Cache {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        Self::init(Connection::open(path)?)
    }

    fn init(connection: Connection) -> anyhow::Result<Self> {
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS cache (
                key TEXT PRIMARY KEY,
                patch TEXT,
                fetched_at INTEGER NOT NULL,
                json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS lp_history (
                account TEXT NOT NULL,
                queue TEXT NOT NULL,
                taken_at INTEGER NOT NULL,
                tier TEXT NOT NULL,
                division TEXT NOT NULL,
                lp INTEGER NOT NULL,
                wins INTEGER NOT NULL,
                losses INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS matches (
                account TEXT NOT NULL,
                match_id TEXT NOT NULL,
                started_at INTEGER NOT NULL,
                json TEXT NOT NULL,
                PRIMARY KEY (account, match_id)
            )",
        )?;
        Ok(Self(connection))
    }

    /// Guarda la clasificación de cada consulta, para ver cómo evoluciona.
    pub fn record_ranks(&self, profile: &Profile) -> anyhow::Result<()> {
        let now = i64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())?;
        // Por Riot ID: el PUUID cambia al cambiar de clave.
        let account = profile.account.id();
        for rank in &profile.ranks {
            self.0.execute(
                "INSERT INTO lp_history VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    account,
                    format!("{:?}", rank.queue),
                    now,
                    rank.tier,
                    rank.division,
                    rank.lp,
                    rank.wins,
                    rank.losses
                ],
            )?;
        }
        Ok(())
    }

    pub fn lp_history(&self, account: &str) -> anyhow::Result<Vec<LpPoint>> {
        let mut query = self.0.prepare(
            "SELECT queue, taken_at, tier, division, lp, wins, losses
             FROM lp_history WHERE account = ?1 ORDER BY taken_at",
        )?;
        let rows = query.query_map([account], |row| {
            Ok(LpPoint {
                queue: match row.get::<_, String>(0)?.as_str() {
                    "Flex" => QueueGroup::Flex,
                    _ => QueueGroup::SoloQ,
                },
                taken_at: row.get(1)?,
                tier: row.get(2)?,
                division: row.get(3)?,
                lp: row.get(4)?,
                wins: row.get(5)?,
                losses: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn match_ids(&self, account: &str) -> anyhow::Result<HashSet<String>> {
        let mut query = self
            .0
            .prepare("SELECT match_id FROM matches WHERE account = ?1")?;
        let ids = query.query_map([account], |row| row.get(0))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    pub fn put_match(&self, account: &str, game: &Match) -> anyhow::Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO matches VALUES (?1, ?2, ?3, ?4)",
            params![
                account,
                game.id,
                game.started_at,
                serde_json::to_string(game)?
            ],
        )?;
        Ok(())
    }

    /// De la más reciente a la más antigua.
    pub fn matches(&self, account: &str) -> anyhow::Result<Vec<Match>> {
        let mut query = self
            .0
            .prepare("SELECT json FROM matches WHERE account = ?1 ORDER BY started_at DESC")?;
        let rows = query.query_map([account], |row| row.get::<_, String>(0))?;
        rows.map(|json| Ok(serde_json::from_str(&json?)?)).collect()
    }

    pub fn get<T: DeserializeOwned>(&self, key: &str) -> anyhow::Result<Option<Entry<T>>> {
        let row = self
            .0
            .query_row(
                "SELECT patch, fetched_at, json FROM cache WHERE key = ?1",
                [key],
                |row| {
                    Ok((
                        row.get::<_, Option<String>>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((patch, seconds, json)) = row else {
            return Ok(None);
        };
        // Si cambió la forma de los datos, es como si no hubiera nada.
        let Ok(value) = serde_json::from_str(&json) else {
            return Ok(None);
        };
        Ok(Some(Entry {
            value,
            fetched_at: UNIX_EPOCH + Duration::from_secs(seconds.try_into()?),
            patch,
        }))
    }

    pub fn put<T: Serialize>(&self, key: &str, entry: &Entry<T>) -> anyhow::Result<()> {
        let seconds = i64::try_from(entry.fetched_at.duration_since(UNIX_EPOCH)?.as_secs())?;
        self.0.execute(
            "INSERT OR REPLACE INTO cache (key, patch, fetched_at, json) VALUES (?1, ?2, ?3, ?4)",
            params![
                key,
                entry.patch,
                seconds,
                serde_json::to_string(&entry.value)?
            ],
        )?;
        Ok(())
    }
}

/// `%LOCALAPPDATA%\LoLDesktop\cache.db` en Windows.
pub fn default_path() -> anyhow::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .context("no se encontró la carpeta de datos del usuario")?;
    Ok(base.join("LoLDesktop").join("cache.db"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_and_expires() {
        let cache = Cache::init(Connection::open_in_memory().unwrap()).unwrap();
        assert!(cache.get::<u32>("a").unwrap().is_none());

        let mut entry = Entry {
            value: 7_u32,
            fetched_at: SystemTime::now(),
            patch: Some("16.24".into()),
        };
        cache.put("a", &entry).unwrap();
        let stored = cache.get::<u32>("a").unwrap().unwrap();
        assert_eq!(stored.value, 7);
        assert!(stored.is_fresh(Some("16.24")));
        assert!(stored.is_fresh(None)); // sin saber el parche
        assert!(!stored.is_fresh(Some("17.1")));

        entry.fetched_at -= TTL;
        assert!(!entry.is_fresh(Some("16.24")));
    }
}
