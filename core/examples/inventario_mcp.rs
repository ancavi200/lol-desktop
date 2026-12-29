//! Guarda en `mcp_lol_tools.json` los esquemas de las herramientas de LoL
//! del MCP de OP.GG.
//!
//! Uso: cargo run -p lol-core --example inventario_mcp

use anyhow::Context;
use rmcp::{ServiceExt, transport::StreamableHttpClientTransport};

const DEFAULT_URL: &str = "https://mcp-api.op.gg/mcp";
const OUTPUT: &str = "mcp_lol_tools.json";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let url = std::env::args()
        .nth(1)
        .unwrap_or_else(|| DEFAULT_URL.to_owned());

    let client =
        ().serve(StreamableHttpClientTransport::from_uri(url))
            .await
            .context("no se pudo conectar con el MCP")?;
    let mut tools = client.list_all_tools().await?;
    let total = tools.len();
    tools.retain(|tool| tool.name.starts_with("lol"));

    std::fs::write(OUTPUT, serde_json::to_string_pretty(&tools)?)?;
    println!("{total} herramientas, {} de LoL -> {OUTPUT}", tools.len());
    for tool in &tools {
        println!(" - {}", tool.name);
    }

    client.cancel().await?;
    Ok(())
}
