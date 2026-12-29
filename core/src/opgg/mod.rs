//! Fuente de estadísticas de campeones: MCP de OP.GG.

mod compact;

use anyhow::{Context, bail};
use rmcp::{
    RoleClient, ServiceExt, model::CallToolRequestParams, service::RunningService,
    transport::StreamableHttpClientTransport,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::champions::{
    AnalysisData, ChampionAnalysis, Position, RankFilter, RankStats, Runes, TierEntry,
};
use crate::queues::QueueGroup;

pub const URL: &str = "https://mcp-api.op.gg/mcp";
const LANG: &str = "es_ES";

pub struct OpggClient {
    service: RunningService<RoleClient, ()>,
}

impl OpggClient {
    pub async fn connect(url: &str) -> anyhow::Result<Self> {
        let service =
            ().serve(StreamableHttpClientTransport::from_uri(url.to_owned()))
                .await
                .context("no se pudo conectar con OP.GG")?;
        Ok(Self { service })
    }

    /// La fuente no permite elegir cola, rango ni región en la tier list.
    pub async fn tier_list(&self, position: Position) -> anyhow::Result<Vec<TierEntry>> {
        let key = position.key();
        let fields = format!(
            "data.positions.{key}[].{{ban_rate,champion,is_rip,kda,kill,pick_rate,play,rank,\
             rank_prev,rank_prev_patch,role_rate,tier,win,win_rate}}"
        );
        let value = self
            .call(
                "lol_list_lane_meta_champions",
                json!({ "position": key, "lang": "en_US", "desired_output_fields": [fields] }),
            )
            .await?;
        tier_entries(value, position)
    }

    /// `champion` es el nombre en inglés, como aparece en la tier list.
    pub async fn champion_analysis(
        &self,
        champion: &str,
        position: Position,
        queue: QueueGroup,
        rank: RankFilter,
    ) -> anyhow::Result<ChampionAnalysis> {
        let mut last = None;
        for key in champion_keys(champion) {
            match self.analysis_by_key(&key, position, queue, rank).await {
                Ok(analysis) => return Ok(analysis),
                Err(error) => last = Some(error),
            }
        }
        Err(last.context("nombre de campeón vacío")?)
    }

    /// Solo el resumen de un campeón en un rango, para la tier list.
    pub async fn rank_stats(
        &self,
        champion: &str,
        position: Position,
        rank: RankFilter,
    ) -> anyhow::Result<RankStats> {
        let mut last = None;
        for key in champion_keys(champion) {
            let arguments = json!({
                "champion": key,
                "position": position.key(),
                "game_mode": "ranked",
                "tier": rank.key(),
                "desired_output_fields":
                    ["data.summary.average_stats.{ban_rate,pick_rate,play,rank,tier,win_rate}"],
            });
            let result = self.call("lol_get_champion_analysis", arguments).await;
            match result.and_then(|mut value| take(&mut value, "/data/summary/average_stats")) {
                Ok(stats) => return Ok(stats),
                Err(error) => last = Some(error),
            }
        }
        Err(last.context("nombre de campeón vacío")?)
    }

    /// La página de runas favorita en un rango.
    pub async fn rank_runes(
        &self,
        champion: &str,
        position: Position,
        queue: QueueGroup,
        rank: RankFilter,
    ) -> anyhow::Result<Runes> {
        let game_mode = match queue {
            QueueGroup::Flex => "flex",
            QueueGroup::SoloQ | QueueGroup::Normal => "ranked",
        };
        let mut last = None;
        for key in champion_keys(champion) {
            let arguments = json!({
                "champion": key,
                "position": position.key(),
                "game_mode": game_mode,
                "tier": rank.key(),
                "lang": LANG,
                "desired_output_fields": ["data.runes.{id,pick_rate,play,primary_page_id,primary_page_name,primary_rune_ids[],primary_rune_names[],secondary_page_id,secondary_page_name,secondary_rune_ids[],secondary_rune_names[],stat_mod_ids[],stat_mod_names[],win}"],
            });
            let result = self.call("lol_get_champion_analysis", arguments).await;
            match result.and_then(|mut value| take(&mut value, "/data/runes")) {
                Ok(runes) => return Ok(runes),
                Err(error) => last = Some(error),
            }
        }
        Err(last.context("nombre de campeón vacío")?)
    }

    async fn analysis_by_key(
        &self,
        champion: &str,
        position: Position,
        queue: QueueGroup,
        rank: RankFilter,
    ) -> anyhow::Result<ChampionAnalysis> {
        // No hay datos de normales: se usan los de SoloQ y se indica.
        let (game_mode, stats_queue) = match queue {
            QueueGroup::Flex => ("flex", QueueGroup::Flex),
            QueueGroup::SoloQ | QueueGroup::Normal => ("ranked", QueueGroup::SoloQ),
        };
        let build = "{ids[],ids_names[],pick_rate,play,win}";
        let matchup = "{champion_id,champion_name,counter_win_rate,my_win_rate,play,win,win_rate}";
        let synergy = "{play,synergy_champion_id,synergy_champion_name,win,win_rate}";
        let mut fields: Vec<String> = [
            "data.summary.average_stats.{ban_rate,kda,pick_rate,play,rank,tier,win_rate}".into(),
            format!("data.starter_items.{build}"),
            format!("data.boots.{build}"),
            format!("data.core_items.{build}"),
            format!("data.fourth_items[].{build}"),
            format!("data.fifth_items[].{build}"),
            format!("data.sixth_items[].{build}"),
            "data.summary.positions[].name".into(),
            "data.summary.positions[].stats.{ban_rate,kda,pick_rate,play,role_rate,win_rate}".into(),
            format!("data.summoner_spells.{build}"),
            "data.runes.{id,pick_rate,play,primary_page_id,primary_page_name,primary_rune_ids[],primary_rune_names[],secondary_page_id,secondary_page_name,secondary_rune_ids[],secondary_rune_names[],stat_mod_ids[],stat_mod_names[],win}".into(),
            "data.skills.{order[],pick_rate,play,win}".into(),
            "data.skill_masteries.{ids[],pick_rate,play,win}".into(),
            format!("data.strong_counters[].{matchup}"),
            format!("data.weak_counters[].{matchup}"),
        ]
        .into();
        for lane in Position::ALL {
            fields.push(format!("data.synergies.{}[].{synergy}", lane.key()));
        }
        let arguments = json!({
            "champion": champion,
            "position": position.key(),
            "game_mode": game_mode,
            "tier": rank.key(),
            "lang": LANG,
            "desired_output_fields": fields,
        });
        let value = self.call("lol_get_champion_analysis", arguments).await?;
        Ok(ChampionAnalysis {
            stats_queue,
            data: analysis_data(value)?,
        })
    }

    async fn call(&self, tool: &'static str, arguments: Value) -> anyhow::Result<Value> {
        let Value::Object(arguments) = arguments else {
            bail!("argumentos no válidos");
        };
        let request = CallToolRequestParams::new(tool).with_arguments(arguments);
        let result = serde_json::to_value(self.service.call_tool(request).await?)?;
        let text = result["content"][0]["text"]
            .as_str()
            .context("OP.GG no devolvió texto")?;
        if result["isError"] == true {
            bail!("OP.GG devolvió un error: {text}");
        }
        compact::parse(text)
    }
}

/// Formas posibles en MAYÚSCULAS_CON_GUIONES. La fuente no dice cómo trata
/// los signos (`Vel'Koz`), así que se prueba quitándolos y separando por ellos.
fn champion_keys(name: &str) -> Vec<String> {
    let join = |text: String| {
        let words: Vec<_> = text.split_whitespace().collect();
        words.join("_").to_uppercase()
    };
    let removed = join(
        name.chars()
            .filter(|c| c.is_alphanumeric() || *c == ' ')
            .collect(),
    );
    let split = join(
        name.chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect(),
    );
    let mut keys = vec![removed, split];
    keys.retain(|key| !key.is_empty());
    keys.dedup();
    keys
}

fn take<T: DeserializeOwned>(value: &mut Value, pointer: &str) -> anyhow::Result<T> {
    let found = value
        .pointer_mut(pointer)
        .with_context(|| format!("falta {pointer}"))?
        .take();
    serde_json::from_value(found).with_context(|| format!("forma inesperada en {pointer}"))
}

fn tier_entries(mut value: Value, position: Position) -> anyhow::Result<Vec<TierEntry>> {
    take(&mut value, &format!("/data/positions/{}", position.key()))
}

fn analysis_data(mut value: Value) -> anyhow::Result<AnalysisData> {
    take(&mut value, "/data")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Respuestas reales guardadas con el ejemplo `muestra_mcp`.
    fn sample(label: &str) -> Value {
        let all: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/mcp_muestras.json")).unwrap();
        let text = all[label]["response"]["content"][0]["text"]
            .as_str()
            .unwrap();
        compact::parse(text).unwrap()
    }

    #[test]
    fn reads_real_tier_list() {
        let list = tier_entries(sample("tier_list_mid"), Position::Mid).unwrap();
        assert_eq!(list.len(), 53);
        assert_eq!((list[0].champion.as_str(), list[0].tier), ("Ahri", 0));
    }

    #[test]
    fn reads_real_analysis() {
        let soloq = analysis_data(sample("annie_soloq")).unwrap();
        assert_eq!(soloq.summary.average_stats.plays, 108_273);
        assert_eq!(soloq.summoner_spells.unwrap().ids, [4, 14]);
        // En contra de Aurelion Sol, Annie gana menos de la mitad.
        assert!(soloq.weak_counters[0].win_rate < 0.5);

        let flex = analysis_data(sample("annie_flex")).unwrap();
        assert_eq!(flex.core_items.unwrap().sample.plays, 3);
    }

    #[test]
    fn reads_synergies() {
        let data = analysis_data(sample("annie_completa")).unwrap();
        assert_eq!(data.synergies.jungle[0].champion_name, "Jarvan IV");
        assert_eq!(data.synergies.jungle[0].plays, 1033);
        assert!(data.synergies.mid.is_empty());
    }

    #[test]
    fn builds_champion_keys() {
        assert_eq!(champion_keys("Twisted Fate"), ["TWISTED_FATE"]);
        assert_eq!(champion_keys("Vel'Koz"), ["VELKOZ", "VEL_KOZ"]);
    }

    #[test]
    fn rejects_broken_responses() {
        assert!(compact::parse("hola").is_err());
        assert!(compact::parse("class A: x\n\nA(1,2)").is_err());
    }
}
