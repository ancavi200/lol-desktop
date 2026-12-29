//! Las páginas de runas distintas más usadas. La fuente solo da la favorita
//! de cada rango, así que se comparan las de tramos que no se solapan.

use crate::champions::{RankFilter, Runes};

/// Tramos sin partidas en común; "Diamante+" incluye de Maestro para arriba.
pub const BRACKETS: [RankFilter; 7] = [
    RankFilter::Iron,
    RankFilter::Bronze,
    RankFilter::Silver,
    RankFilter::Gold,
    RankFilter::Platinum,
    RankFilter::Emerald,
    RankFilter::DiamondPlus,
];

#[derive(Debug, Clone)]
pub struct RuneVariant {
    /// Con las partidas y victorias sumadas de sus tramos.
    pub runes: Runes,
    pub ranks: Vec<RankFilter>,
}

/// Hasta tres páginas distintas, de más a menos partidas.
pub fn top_variants(pages: Vec<(RankFilter, Runes)>) -> Vec<RuneVariant> {
    let same = |a: &Runes, b: &Runes| {
        let secondary = |r: &Runes| {
            let mut ids = r.secondary_rune_ids.clone();
            ids.sort_unstable();
            ids
        };
        a.primary_rune_ids == b.primary_rune_ids && secondary(a) == secondary(b)
    };
    let mut list: Vec<RuneVariant> = Vec::new();
    for (rank, runes) in pages {
        match list.iter_mut().find(|v| same(&v.runes, &runes)) {
            Some(found) => {
                found.runes.sample.plays += runes.sample.plays;
                found.runes.sample.wins += runes.sample.wins;
                found.ranks.push(rank);
            }
            None => list.push(RuneVariant {
                runes,
                ranks: vec![rank],
            }),
        }
    }
    list.sort_by_key(|v| std::cmp::Reverse(v.runes.sample.plays));
    list.truncate(3);
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::champions::Sample;

    fn page(first: u32, plays: u32) -> Runes {
        Runes {
            primary_page_name: String::new(),
            primary_rune_ids: vec![first],
            primary_rune_names: Vec::new(),
            secondary_page_name: String::new(),
            secondary_rune_ids: vec![2, 3],
            secondary_rune_names: Vec::new(),
            stat_mod_ids: Vec::new(),
            sample: Sample {
                plays,
                wins: plays / 2,
                pick_rate: 0.5,
            },
        }
    }

    #[test]
    fn groups_and_orders_pages() {
        let list = top_variants(vec![
            (RankFilter::Iron, page(1, 100)),
            (RankFilter::Gold, page(9, 150)),
            (RankFilter::Silver, page(1, 100)),
        ]);
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].runes.sample.plays, list[0].ranks.len()), (200, 2));
    }
}
