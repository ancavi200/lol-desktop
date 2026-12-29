//! Data Dragon: versión actual y nombres de hechizos.

use std::collections::HashMap;

use anyhow::Context;
use serde::Deserialize;

pub const BASE: &str = "https://ddragon.leagueoflegends.com";

async fn get(url: String) -> anyhow::Result<String> {
    let response = reqwest::get(url).await?.error_for_status()?;
    Ok(response.text().await?)
}

/// La versión más reciente, p. ej. "16.24.1".
pub async fn current_version() -> anyhow::Result<String> {
    let body = get(format!("{BASE}/api/versions.json")).await?;
    let versions: Vec<String> = serde_json::from_str(&body)?;
    versions
        .into_iter()
        .next()
        .context("lista de versiones vacía")
}

/// "16.24.1" -> "16.24".
pub fn patch_of(version: &str) -> String {
    version.split('.').take(2).collect::<Vec<_>>().join(".")
}

/// Nombre en español de cada hechizo de invocador, por identificador.
pub async fn spell_names(version: &str) -> anyhow::Result<HashMap<u32, String>> {
    names(version, "summoner").await
}

/// Nombres de campeones, por identificador numérico y por nombre interno
/// (el que usa `match-v5`, en minúsculas).
#[derive(Debug, Clone, Default)]
pub struct Champions {
    pub by_number: HashMap<u32, String>,
    pub by_internal: HashMap<String, String>,
}

pub async fn champions(version: &str) -> anyhow::Result<Champions> {
    let url = format!("{BASE}/cdn/{version}/data/es_ES/champion.json");
    champions_from(&get(url).await?)
}

fn champions_from(body: &str) -> anyhow::Result<Champions> {
    #[derive(Deserialize)]
    struct File {
        data: HashMap<String, Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        key: String,
        name: String,
    }
    let file: File = serde_json::from_str(body)?;
    let mut champions = Champions::default();
    for (internal, item) in file.data {
        champions
            .by_number
            .insert(item.key.parse()?, item.name.clone());
        champions
            .by_internal
            .insert(internal.to_lowercase(), item.name);
    }
    Ok(champions)
}

/// Identificador de cada campeón por su nombre en inglés.
pub async fn champion_numbers(version: &str) -> anyhow::Result<HashMap<String, u32>> {
    let url = format!("{BASE}/cdn/{version}/data/en_US/champion.json");
    let names = names_from(&get(url).await?)?;
    Ok(names.into_iter().map(|(id, name)| (name, id)).collect())
}

async fn names(version: &str, file: &str) -> anyhow::Result<HashMap<u32, String>> {
    let url = format!("{BASE}/cdn/{version}/data/es_ES/{file}.json");
    names_from(&get(url).await?)
}

/// Ambos archivos comparten la forma `data.<id>.{key,name}`.
fn names_from(body: &str) -> anyhow::Result<HashMap<u32, String>> {
    #[derive(Deserialize)]
    struct File {
        data: HashMap<String, Item>,
    }
    #[derive(Deserialize)]
    struct Item {
        key: String,
        name: String,
    }
    let file: File = serde_json::from_str(body)?;
    file.data
        .into_values()
        .map(|item| Ok((item.key.parse()?, item.name)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_patch_and_spells() {
        assert_eq!(patch_of("16.24.1"), "16.24");
        let body = r#"{"data":{"SummonerFlash":{"key":"4","name":"Destello"}}}"#;
        assert_eq!(names_from(body).unwrap()[&4], "Destello");
    }
}
