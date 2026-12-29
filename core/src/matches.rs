//! Partidas propias y las estadísticas que salen de ellas.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::queues::{self, QueueGroup};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Match {
    pub id: String,
    /// Milisegundos desde 1970.
    pub started_at: i64,
    pub duration_secs: u32,
    pub queue_id: u16,
    /// Posición del jugador propio en `players`.
    pub me: usize,
    pub players: Vec<Player>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Player {
    pub name: String,
    pub champion: String,
    /// `TOP`, `JUNGLE`, `MIDDLE`, `BOTTOM`, `UTILITY` o vacío.
    pub position: String,
    pub team: u16,
    pub win: bool,
    pub remake: bool,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub minions: u32,
    pub gold: u32,
    pub damage: u32,
    pub vision: u32,
    pub items: Vec<u32>,
}

/// Sumas de varias partidas; las medias se calculan al pedirlas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Totals {
    pub games: u32,
    pub wins: u32,
    kills: u32,
    deaths: u32,
    assists: u32,
    minions: u32,
    gold: u64,
    damage: u64,
    vision: u32,
    seconds: u64,
}

impl Totals {
    fn add(&mut self, player: &Player, seconds: u32) {
        self.games += 1;
        self.wins += u32::from(player.win);
        self.kills += player.kills;
        self.deaths += player.deaths;
        self.assists += player.assists;
        self.minions += player.minions;
        self.gold += u64::from(player.gold);
        self.damage += u64::from(player.damage);
        self.vision += player.vision;
        self.seconds += u64::from(seconds);
    }

    fn per_game(&self, total: f64) -> f64 {
        total / f64::from(self.games.max(1))
    }

    pub fn win_rate(&self) -> f64 {
        self.per_game(f64::from(self.wins))
    }

    /// Sin muertes se divide entre una.
    pub fn kda(&self) -> f64 {
        f64::from(self.kills + self.assists) / f64::from(self.deaths.max(1))
    }

    pub fn minions_per_minute(&self) -> f64 {
        f64::from(self.minions) * 60.0 / self.seconds.max(1) as f64
    }

    pub fn gold_per_game(&self) -> f64 {
        self.per_game(self.gold as f64)
    }

    pub fn damage_per_game(&self) -> f64 {
        self.per_game(self.damage as f64)
    }

    pub fn vision_per_game(&self) -> f64 {
        self.per_game(f64::from(self.vision))
    }
}

/// Partidas de la Grieta del modo pedido (`None`: todos los admitidos).
pub fn filter(matches: &[Match], group: Option<QueueGroup>) -> impl Iterator<Item = &Match> {
    matches.iter().filter(move |game| {
        queues::find(game.queue_id).is_some_and(|queue| group.is_none_or(|g| g == queue.group))
    })
}

/// Agrupa por lo que devuelva `key` (campeón, posición...). Sin "remakes".
pub fn totals_by(
    matches: &[Match],
    group: Option<QueueGroup>,
    key: impl Fn(&Player) -> &str,
) -> Vec<(String, Totals)> {
    let mut groups = BTreeMap::<&str, Totals>::new();
    for game in filter(matches, group) {
        if let Some(me) = game.players.get(game.me)
            && !me.remake
        {
            groups
                .entry(key(me))
                .or_default()
                .add(me, game.duration_secs);
        }
    }
    let mut list: Vec<_> = groups
        .into_iter()
        .map(|(name, totals)| (name.to_owned(), totals))
        .collect();
    list.sort_by_key(|(_, totals)| std::cmp::Reverse(totals.games));
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(queue_id: u16, win: bool, remake: bool) -> Match {
        Match {
            id: String::new(),
            started_at: 0,
            duration_secs: 1800,
            queue_id,
            me: 0,
            players: vec![Player {
                champion: "Annie".into(),
                win,
                remake,
                kills: 6,
                deaths: 2,
                minions: 180,
                ..Default::default()
            }],
        }
    }

    #[test]
    fn filters_and_averages() {
        let games = [
            game(420, true, false),
            game(440, false, false),
            game(450, true, false), // ARAM: fuera de alcance
            game(420, false, true), // remake
        ];
        let all = totals_by(&games, None, |p| &p.champion);
        assert_eq!((all[0].1.games, all[0].1.wins), (2, 1));
        assert_eq!(all[0].1.minions_per_minute(), 6.0);
        assert_eq!(all[0].1.kda(), 3.0);
        let solo = totals_by(&games, Some(QueueGroup::SoloQ), |p| &p.champion);
        assert_eq!(solo[0].1.games, 1);
    }
}
