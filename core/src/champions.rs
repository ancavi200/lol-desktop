//! Datos de campeones tal como los ve la interfaz, sin importar su origen.

use serde::{Deserialize, Deserializer, Serialize};

use crate::queues::QueueGroup;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Top,
    Jungle,
    Mid,
    Adc,
    Support,
}

impl Position {
    pub const ALL: [Position; 5] = [Self::Top, Self::Jungle, Self::Mid, Self::Adc, Self::Support];

    pub fn key(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Jungle => "jungle",
            Self::Mid => "mid",
            Self::Adc => "adc",
            Self::Support => "support",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TierEntry {
    pub champion: String,
    /// 0 es el mejor nivel; 5, el peor.
    pub tier: u8,
    pub rank: u32,
    pub rank_prev: Option<u32>,
    #[serde(rename = "play")]
    pub plays: u32,
    #[serde(rename = "win")]
    pub wins: u32,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub ban_rate: f64,
    pub role_rate: f64,
    pub kda: f64,
}

#[derive(Debug, Clone)]
pub struct ChampionAnalysis {
    /// Cola de la que salen los datos (las normales usan los de SoloQ).
    pub stats_queue: QueueGroup,
    pub data: AnalysisData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisData {
    pub summary: Summary,
    pub starter_items: Option<Build>,
    pub boots: Option<Build>,
    pub core_items: Option<Build>,
    /// Opciones para cada hueco posterior.
    #[serde(default, deserialize_with = "lenient")]
    pub fourth_items: Vec<Build>,
    #[serde(default, deserialize_with = "lenient")]
    pub fifth_items: Vec<Build>,
    #[serde(default, deserialize_with = "lenient")]
    pub sixth_items: Vec<Build>,
    pub summoner_spells: Option<Build>,
    pub runes: Option<Runes>,
    pub skills: Option<SkillOrder>,
    pub skill_masteries: Option<SkillPriority>,
    /// Compañeros con los que mejor funciona, según su línea.
    #[serde(default, deserialize_with = "lenient_default")]
    pub synergies: Synergies,
    /// Enfrentamientos favorables. Solo llegan unos pocos.
    #[serde(default)]
    pub strong_counters: Vec<Matchup>,
    /// Enfrentamientos desfavorables. Solo llegan unos pocos.
    #[serde(default)]
    pub weak_counters: Vec<Matchup>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Summary {
    pub average_stats: AverageStats,
    /// Cuánto se juega en cada línea.
    #[serde(default, deserialize_with = "lenient")]
    pub positions: Vec<PositionShare>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AverageStats {
    #[serde(rename = "play")]
    pub plays: u32,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub ban_rate: f64,
    pub kda: f64,
    pub tier: u8,
    pub rank: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionShare {
    pub name: String,
    pub stats: RoleStats,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleStats {
    pub role_rate: f64,
}

/// Filtro de rango. Valores comprobados con el ejemplo `rangos`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RankFilter {
    Iron,
    Bronze,
    Silver,
    Gold,
    GoldPlus,
    Platinum,
    PlatinumPlus,
    Emerald,
    /// El que usa OP.GG si no se indica ninguno.
    #[default]
    EmeraldPlus,
    DiamondPlus,
    Master,
    Grandmaster,
    Challenger,
}

impl RankFilter {
    pub const ALL: [RankFilter; 13] = [
        Self::Iron,
        Self::Bronze,
        Self::Silver,
        Self::Gold,
        Self::GoldPlus,
        Self::Platinum,
        Self::PlatinumPlus,
        Self::Emerald,
        Self::EmeraldPlus,
        Self::DiamondPlus,
        Self::Master,
        Self::Grandmaster,
        Self::Challenger,
    ];

    /// Valor del parámetro `tier`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Iron => "iron",
            Self::Bronze => "bronze",
            Self::Silver => "silver",
            Self::Gold => "gold",
            Self::GoldPlus => "gold_plus",
            Self::Platinum => "platinum",
            Self::PlatinumPlus => "platinum_plus",
            Self::Emerald => "emerald",
            Self::EmeraldPlus => "emerald_plus",
            Self::DiamondPlus => "diamond_plus",
            Self::Master => "master",
            Self::Grandmaster => "grandmaster",
            Self::Challenger => "challenger",
        }
    }
}

/// Cifras de un campeón en un rango. Con poca muestra pueden faltar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankStats {
    #[serde(rename = "play")]
    pub plays: u32,
    pub win_rate: Option<f64>,
    pub pick_rate: Option<f64>,
    pub ban_rate: Option<f64>,
    pub tier: Option<u8>,
    pub rank: Option<u32>,
}

/// Cuántas partidas respaldan una elección.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Sample {
    #[serde(rename = "play")]
    pub plays: u32,
    #[serde(rename = "win")]
    pub wins: u32,
    pub pick_rate: f64,
}

/// Objetos o hechizos, por identificador de Data Dragon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Build {
    pub ids: Vec<u32>,
    /// Para los hechizos la fuente solo repite el identificador.
    #[serde(rename = "ids_names", default, deserialize_with = "as_text")]
    pub names: Vec<String>,
    #[serde(flatten)]
    pub sample: Sample,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Runes {
    pub primary_page_name: String,
    pub primary_rune_ids: Vec<u32>,
    pub primary_rune_names: Vec<String>,
    pub secondary_page_name: String,
    pub secondary_rune_ids: Vec<u32>,
    pub secondary_rune_names: Vec<String>,
    pub stat_mod_ids: Vec<u32>,
    #[serde(flatten)]
    pub sample: Sample,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillOrder {
    pub order: Vec<String>,
    #[serde(flatten)]
    pub sample: Sample,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPriority {
    pub ids: Vec<String>,
    #[serde(flatten)]
    pub sample: Sample,
}

/// La línea del campeón consultado no llega.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Synergies {
    #[serde(default, deserialize_with = "lenient")]
    pub top: Vec<Synergy>,
    #[serde(default, deserialize_with = "lenient")]
    pub jungle: Vec<Synergy>,
    #[serde(default, deserialize_with = "lenient")]
    pub mid: Vec<Synergy>,
    #[serde(default, deserialize_with = "lenient")]
    pub adc: Vec<Synergy>,
    #[serde(default, deserialize_with = "lenient")]
    pub support: Vec<Synergy>,
}

impl Synergies {
    pub fn by_position(&self) -> [(Position, &[Synergy]); 5] {
        [
            (Position::Top, &self.top),
            (Position::Jungle, &self.jungle),
            (Position::Mid, &self.mid),
            (Position::Adc, &self.adc),
            (Position::Support, &self.support),
        ]
    }
}

/// Un compañero de equipo y cómo le va a la pareja.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Synergy {
    #[serde(rename = "synergy_champion_id")]
    pub champion_id: u32,
    #[serde(rename = "synergy_champion_name")]
    pub champion_name: String,
    #[serde(rename = "play")]
    pub plays: u32,
    #[serde(rename = "win")]
    pub wins: u32,
    pub win_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Matchup {
    #[serde(default)]
    pub champion_id: u32,
    pub champion_name: String,
    #[serde(rename = "play")]
    pub plays: u32,
    /// Victorias del campeón consultado.
    #[serde(rename = "win")]
    pub wins: u32,
    /// Siempre desde el punto de vista del campeón consultado. El campo
    /// `win_rate` de la fuente cambia de bando según la lista: no se usa.
    #[serde(rename = "my_win_rate")]
    pub win_rate: f64,
}

/// Para apartados secundarios: si llegan con otra forma quedan vacíos, sin
/// romper el resto de la ficha.
fn lenient<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_else(|error| {
        eprintln!("Apartado con forma inesperada: {error}");
        Vec::new()
    }))
}

/// Como `lenient`, para un apartado que no es una lista.
fn lenient_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_else(|error| {
        eprintln!("Apartado con forma inesperada: {error}");
        T::default()
    }))
}

fn as_text<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Text {
        Name(String),
        Id(u32),
    }
    let values = Vec::<Text>::deserialize(deserializer)?;
    Ok(values
        .into_iter()
        .map(|value| match value {
            Text::Name(name) => name,
            Text::Id(id) => id.to_string(),
        })
        .collect())
}
