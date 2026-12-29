//! Partida en curso. Solo lo que ya se ve en la pantalla de carga: sin
//! nombres, rangos ni historial de los demás.

#[derive(Debug, Clone)]
pub struct LiveGame {
    pub queue_id: u16,
    /// Milisegundos desde 1970; 0 mientras carga.
    pub started_at: i64,
    pub players: Vec<LivePlayer>,
}

#[derive(Debug, Clone)]
pub struct LivePlayer {
    pub champion_id: u32,
    pub team: u16,
    pub me: bool,
    pub spells: [u32; 2],
    pub keystone: Option<u32>,
    pub secondary_tree: Option<u32>,
}
