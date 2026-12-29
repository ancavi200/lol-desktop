//! Prueba qué valores de rango acepta OP.GG. Si uno da las mismas partidas
//! que "sin filtro", probablemente lo está ignorando.
//!
//! Uso: cargo run -p lol-core --example rangos

use rmcp::{ServiceExt, model::CallToolRequestParams, transport::StreamableHttpClientTransport};
use serde_json::{Value, json};

const RANKS: [&str; 14] = [
    "",
    "iron",
    "bronze",
    "silver",
    "gold",
    "gold_plus",
    "platinum",
    "platinum_plus",
    "emerald",
    "emerald_plus",
    "diamond_plus",
    "master",
    "grandmaster",
    "challenger",
];

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let transport = StreamableHttpClientTransport::from_uri("https://mcp-api.op.gg/mcp");
    let client = ().serve(transport).await?;
    for rank in RANKS {
        let mut arguments = json!({
            "champion": "ANNIE",
            "position": "mid",
            "game_mode": "ranked",
            "desired_output_fields": ["data.summary.average_stats.{play,win_rate}"],
        });
        if !rank.is_empty() {
            arguments["tier"] = rank.into();
        }
        let Value::Object(map) = arguments else {
            continue;
        };
        let request = CallToolRequestParams::new("lol_get_champion_analysis").with_arguments(map);
        let text = match client.call_tool(request).await {
            Ok(result) => serde_json::to_value(result)?["content"][0]["text"]
                .as_str()
                .and_then(|text| text.lines().find(|line| line.starts_with("LolGet")))
                .unwrap_or("respuesta sin datos")
                .to_owned(),
            Err(error) => format!("error: {error}"),
        };
        let name = if rank.is_empty() {
            "(sin filtro)"
        } else {
            rank
        };
        println!("{name:<14} {text}");
    }
    client.cancel().await?;
    Ok(())
}
