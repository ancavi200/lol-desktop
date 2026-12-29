//! Guarda la respuesta completa de una ficha (lista de campos vacía) para ver
//! si trae más páginas de runas en algún apartado.
//!
//! Uso: cargo run -p lol-core --example sondeo_runas

use rmcp::{ServiceExt, model::CallToolRequestParams, transport::StreamableHttpClientTransport};
use serde_json::{Value, json};

const OUTPUT: &str = "ficha_completa.txt";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let transport = StreamableHttpClientTransport::from_uri("https://mcp-api.op.gg/mcp");
    let client = ().serve(transport).await?;
    let arguments = json!({
        "champion": "ANNIE",
        "position": "mid",
        "game_mode": "ranked",
        "desired_output_fields": [],
    });
    let Value::Object(map) = arguments else {
        anyhow::bail!("argumentos no válidos");
    };
    let request = CallToolRequestParams::new("lol_get_champion_analysis").with_arguments(map);
    let result = serde_json::to_value(client.call_tool(request).await?)?;
    let text = result["content"][0]["text"]
        .as_str()
        .unwrap_or("respuesta sin texto");
    std::fs::write(OUTPUT, text)?;
    println!("Guardado en {OUTPUT} ({} caracteres)", text.len());
    client.cancel().await?;
    Ok(())
}
