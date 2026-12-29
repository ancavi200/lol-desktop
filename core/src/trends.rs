//! Evolución del LP y tendencias recientes.

use crate::matches::{Match, Player, Totals, filter, totals_by};
use crate::queues::QueueGroup;

/// Clasificación anotada en una consulta.
#[derive(Debug, Clone)]
pub struct LpPoint {
    pub queue: QueueGroup,
    /// Segundos desde 1970.
    pub taken_at: i64,
    pub tier: String,
    pub division: String,
    pub lp: i32,
    pub wins: u32,
    pub losses: u32,
}

impl LpPoint {
    /// LP acumulado desde Hierro IV, para comparar entre divisiones.
    /// A partir de Maestro no hay divisiones.
    pub fn score(&self) -> i32 {
        const TIERS: [&str; 7] = [
            "IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND",
        ];
        let Some(tier) = TIERS.iter().position(|t| *t == self.tier) else {
            return 2800 + self.lp;
        };
        let division = match self.division.as_str() {
            "III" => 1,
            "II" => 2,
            "I" => 3,
            _ => 0,
        };
        tier as i32 * 400 + division * 100 + self.lp
    }
}

/// Las consultas de una cola en las que cambió algo, en orden.
pub fn lp_changes(points: &[LpPoint], queue: QueueGroup) -> Vec<&LpPoint> {
    let mut list: Vec<&LpPoint> = points.iter().filter(|p| p.queue == queue).collect();
    list.sort_by_key(|p| p.taken_at);
    list.dedup_by_key(|p| (p.score(), p.wins, p.losses));
    list
}

fn sum(games: &[Match]) -> Option<Totals> {
    // Una sola clave: todo cae en el mismo grupo.
    fn all(_: &Player) -> &str {
        ""
    }
    totals_by(games, None, all).pop().map(|(_, totals)| totals)
}

#[derive(Debug)]
pub struct Recent {
    pub last: Totals,
    /// Las partidas anteriores a `last`, para comparar.
    pub previous: Option<Totals>,
    /// Resultados iguales seguidos: (victoria, cuántos).
    pub streak: (bool, usize),
}

/// Compara las últimas `size` partidas con las `size` anteriores.
pub fn recent(matches: &[Match], group: Option<QueueGroup>, size: usize) -> Option<Recent> {
    let mut games: Vec<Match> = filter(matches, group)
        .filter(|game| game.players.get(game.me).is_some_and(|me| !me.remake))
        .cloned()
        .collect();
    games.sort_by_key(|game| std::cmp::Reverse(game.started_at));

    let won = |game: &Match| game.players[game.me].win;
    let first = won(games.first()?);
    let length = games.iter().take_while(|game| won(game) == first).count();
    let (last, rest) = games.split_at(size.min(games.len()));

    Some(Recent {
        last: sum(last)?,
        previous: sum(&rest[..size.min(rest.len())]),
        streak: (first, length),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(taken_at: i64, division: &str, lp: i32) -> LpPoint {
        LpPoint {
            queue: QueueGroup::SoloQ,
            taken_at,
            tier: "GOLD".into(),
            division: division.into(),
            lp,
            wins: 0,
            losses: 0,
        }
    }

    #[test]
    fn follows_lp_across_divisions() {
        let points = [point(2, "III", 5), point(1, "IV", 90), point(3, "III", 5)];
        let changes = lp_changes(&points, QueueGroup::SoloQ);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[1].score() - changes[0].score(), 15);
    }

    #[test]
    fn compares_recent_games() {
        let game = |started_at, win| Match {
            id: String::new(),
            started_at,
            duration_secs: 1800,
            queue_id: 440,
            me: 0,
            players: vec![Player {
                win,
                ..Default::default()
            }],
        };
        let games = [game(1, false), game(3, true), game(2, true)];
        let recent = recent(&games, None, 2).unwrap();
        assert_eq!((recent.last.wins, recent.streak), (2, (true, 2)));
        assert_eq!(recent.previous.map(|t| t.games), Some(1));
    }
}
