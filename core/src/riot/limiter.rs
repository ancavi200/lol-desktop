//! Límites de una clave de desarrollo o personal: 20 peticiones por segundo
//! y 100 cada 2 minutos.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use tokio::sync::Mutex;

const LIMITS: [(usize, Duration); 2] = [
    (20, Duration::from_secs(1)),
    (100, Duration::from_secs(120)),
];

#[derive(Default)]
pub struct Limiter(Mutex<VecDeque<Instant>>);

impl Limiter {
    /// Espera hasta que se pueda hacer otra petición y la anota.
    pub async fn acquire(&self) {
        let mut history = self.0.lock().await;
        loop {
            let now = Instant::now();
            let wait = wait_time(now, &history);
            if wait.is_zero() {
                history.push_back(now);
                if history.len() > LIMITS[1].0 {
                    history.pop_front();
                }
                return;
            }
            tokio::time::sleep(wait).await;
        }
    }
}

fn wait_time(now: Instant, history: &VecDeque<Instant>) -> Duration {
    LIMITS
        .iter()
        .filter_map(|&(max, window)| {
            // La petición número `max` contando desde la última.
            let oldest = history.iter().rev().nth(max - 1)?;
            Some(window.saturating_sub(now.duration_since(*oldest)))
        })
        .max()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_both_windows() {
        let start = Instant::now();
        let mut history: VecDeque<_> = std::iter::repeat_n(start, 19).collect();
        assert_eq!(wait_time(start, &history), Duration::ZERO);
        history.push_back(start);
        assert_eq!(wait_time(start, &history), Duration::from_secs(1));
        history.extend(std::iter::repeat_n(start, 80));
        assert_eq!(wait_time(start, &history), Duration::from_secs(120));
    }
}
