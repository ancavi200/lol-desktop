//! Único lugar donde se definen las colas admitidas.
//! Fuente: https://static.developer.riotgames.com/docs/lol/queues.json

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum QueueGroup {
    SoloQ,
    Flex,
    Normal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Queue {
    /// `queueId` de la API de Riot.
    pub id: u16,
    pub name: &'static str,
    pub group: QueueGroup,
}

const fn queue(id: u16, name: &'static str, group: QueueGroup) -> Queue {
    Queue { id, name, group }
}

pub const QUEUES: [Queue; 6] = [
    queue(420, "SoloQ", QueueGroup::SoloQ),
    queue(440, "Flex", QueueGroup::Flex),
    queue(400, "Normal reclutamiento", QueueGroup::Normal),
    queue(430, "Normal a ciegas", QueueGroup::Normal),
    queue(480, "Swiftplay", QueueGroup::Normal),
    queue(490, "Partida rápida", QueueGroup::Normal),
];

/// Devuelve `None` para las colas fuera de alcance (ARAM, Arena, etc.).
pub fn find(id: u16) -> Option<Queue> {
    QUEUES.iter().copied().find(|queue| queue.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_only_supported_queues() {
        assert_eq!(find(420).map(|q| q.group), Some(QueueGroup::SoloQ));
        assert_eq!(find(440).map(|q| q.group), Some(QueueGroup::Flex));
        assert_eq!(find(450), None); // ARAM
        assert_eq!(find(1700), None); // Arena
    }
}
