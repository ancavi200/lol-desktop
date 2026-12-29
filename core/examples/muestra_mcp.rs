//! Guarda respuestas reales del MCP de OP.GG en `mcp_muestras.json`, para
//! escribir los tipos de datos sobre su forma verdadera.
//!
//! Uso: cargo run -p lol-core --example muestra_mcp

use anyhow::Context;
use rmcp::{ServiceExt, model::CallToolRequestParams, transport::StreamableHttpClientTransport};
use serde_json::{Value, json};

const URL: &str = "https://mcp-api.op.gg/mcp";
const OUTPUT: &str = "mcp_muestras.json";

const TIER_FIELDS: &[&str] = &[
    "data.positions.mid[].{ban_rate,champion,is_rip,kda,kill,pick_rate,play,rank,rank_prev,rank_prev_patch,role_rate,tier,win,win_rate}",
];

const ANALYSIS_FIELDS: &[&str] = &[
    "champion",
    "position",
    "data.summary.average_stats.{ban_rate,kda,pick_rate,play,rank,tier,win_rate}",
    "data.starter_items.{ids[],ids_names[],pick_rate,play,win}",
    "data.boots.{ids[],ids_names[],pick_rate,play,win}",
    "data.core_items.{ids[],ids_names[],pick_rate,play,win}",
    "data.runes.{id,pick_rate,play,primary_page_id,primary_page_name,primary_rune_ids[],primary_rune_names[],secondary_page_id,secondary_page_name,secondary_rune_ids[],secondary_rune_names[],stat_mod_ids[],stat_mod_names[],win}",
    "data.summoner_spells.{ids[],ids_names[],pick_rate,play,win}",
    "data.skills.{order[],pick_rate,play,win}",
    "data.skill_masteries.{ids[],pick_rate,play,win}",
    "data.strong_counters[].{champion_id,champion_name,counter_win_rate,my_win_rate,play,win,win_rate}",
    "data.weak_counters[].{champion_id,champion_name,counter_win_rate,my_win_rate,play,win,win_rate}",
    "data.trends.win.{created_at,rank,rate,version}",
];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let analysis = |game_mode: &str| {
        json!({
            "champion": "ANNIE",
            "position": "mid",
            "game_mode": game_mode,
            "lang": "es_ES",
            "desired_output_fields": ANALYSIS_FIELDS,
        })
    };
    let calls = [
        (
            "tier_list_mid",
            "lol_list_lane_meta_champions",
            json!({
                "position": "mid",
                "lang": "es_ES",
                "desired_output_fields": TIER_FIELDS,
            }),
        ),
        (
            "annie_soloq",
            "lol_get_champion_analysis",
            analysis("ranked"),
        ),
        ("annie_flex", "lol_get_champion_analysis", analysis("flex")),
        // Sin filtro de campos llega la ficha completa, con los apartados que
        // la app aún no usa.
        (
            "annie_completa",
            "lol_get_champion_analysis",
            json!({
                "champion": "ANNIE",
                "position": "mid",
                "game_mode": "ranked",
                "lang": "es_ES",
                "desired_output_fields": [],
            }),
        ),
    ];

    let client =
        ().serve(StreamableHttpClientTransport::from_uri(URL))
            .await
            .context("no se pudo conectar con el MCP")?;

    let mut samples = serde_json::Map::new();
    for (label, tool, arguments) in calls {
        let Value::Object(map) = arguments.clone() else {
            anyhow::bail!("los argumentos de {label} no son un objeto");
        };
        let request = CallToolRequestParams::new(tool).with_arguments(map);
        // Un fallo también es información: se guarda y se sigue.
        let response = match client.call_tool(request).await {
            Ok(result) => serde_json::to_value(result)?,
            Err(error) => json!({ "error": error.to_string() }),
        };
        println!("{label}: recibido");
        samples.insert(
            label.to_owned(),
            json!({ "tool": tool, "arguments": arguments, "response": response }),
        );
    }

    std::fs::write(OUTPUT, serde_json::to_string_pretty(&samples)?)?;
    println!("Guardado en {OUTPUT}");

    client.cancel().await?;
    Ok(())
}
