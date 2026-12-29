//! Imágenes de Data Dragon, descargadas bajo demanda y guardadas en disco.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use anyhow::Context;
use serde_json::Value;

use crate::ddragon::BASE;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ImageRef {
    ProfileIcon(u32),
    /// Nombre interno o en inglés.
    Champion(String),
    ChampionNumber(u32),
    Item(u32),
    Spell(u32),
    /// Runa o árbol de runas.
    Rune(u32),
}

/// Qué archivo corresponde a cada identificador que no sirve como nombre.
#[derive(Default)]
pub struct Index {
    champions: HashMap<String, String>,
    spells: HashMap<u32, String>,
    runes: HashMap<u32, String>,
}

/// Un árbol de runas: en cada fila, las que se pueden elegir.
#[derive(Debug, Clone)]
pub struct RuneTree {
    pub slots: Vec<Vec<u32>>,
}

pub async fn rune_trees(version: &str, folder: &Path) -> anyhow::Result<Vec<RuneTree>> {
    let file = json(version, folder, "en_US", "runesReforged.json").await?;
    Ok(trees_from(&file))
}

fn trees_from(file: &Value) -> Vec<RuneTree> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    list(file)
        .iter()
        .map(|tree| RuneTree {
            slots: list(&tree["slots"])
                .iter()
                .map(|slot| {
                    let runes = list(&slot["runes"]);
                    let ids = runes.iter().filter_map(|rune| rune["id"].as_u64());
                    ids.map(|id| id as u32).collect()
                })
                .collect(),
        })
        .collect()
}

/// Deja `url` en `path`, si no estaba ya.
async fn download(url: String, path: &Path) -> anyhow::Result<()> {
    if path.exists() {
        return Ok(());
    }
    let bytes = reqwest::get(url).await?.error_for_status()?.bytes().await?;
    if let Some(folder) = path.parent() {
        tokio::fs::create_dir_all(folder).await?;
    }
    // Primero a un temporal, para no dejar archivos a medias.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let temporary = path.with_extension(format!("{number}.tmp"));
    tokio::fs::write(&temporary, &bytes).await?;
    tokio::fs::rename(&temporary, path).await?;
    Ok(())
}

async fn json(version: &str, folder: &Path, lang: &str, file: &str) -> anyhow::Result<Value> {
    let path = folder.join(format!("{lang}-{file}"));
    download(format!("{BASE}/cdn/{version}/data/{lang}/{file}"), &path).await?;
    Ok(serde_json::from_slice(&tokio::fs::read(path).await?)?)
}

impl Index {
    pub async fn load(version: &str, folder: &Path) -> anyhow::Result<Self> {
        let mut index = Self::default();
        // En los dos idiomas: un nombre puede llegar como "Master Yi" o
        // "Maestro Yi".
        for lang in ["en_US", "es_ES"] {
            index.add_champions(&json(version, folder, lang, "champion.json").await?);
        }
        index.add_spells(&json(version, folder, "en_US", "summoner.json").await?);
        index.add_runes(&json(version, folder, "en_US", "runesReforged.json").await?);
        Ok(index)
    }

    fn add_champions(&mut self, file: &Value) {
        for (internal, item) in file["data"].as_object().into_iter().flatten() {
            let mut names = vec![internal.to_lowercase()];
            names.extend(item["name"].as_str().map(str::to_lowercase));
            names.extend(item["key"].as_str().map(str::to_owned));
            for name in names {
                self.champions.insert(name, internal.clone());
            }
        }
    }

    fn add_spells(&mut self, file: &Value) {
        for (internal, item) in file["data"].as_object().into_iter().flatten() {
            if let Some(Ok(number)) = item["key"].as_str().map(str::parse) {
                self.spells.insert(number, internal.clone());
            }
        }
    }

    fn add_runes(&mut self, file: &Value) {
        let trees = file.as_array().into_iter().flatten();
        for tree in trees {
            let slots = tree["slots"].as_array().into_iter().flatten();
            let runes = slots.flat_map(|slot| slot["runes"].as_array().into_iter().flatten());
            for rune in std::iter::once(tree).chain(runes) {
                if let (Some(id), Some(icon)) = (rune["id"].as_u64(), rune["icon"].as_str()) {
                    self.runes.insert(id as u32, icon.to_owned());
                }
            }
        }
    }

    /// Dirección y nombre del archivo local de una imagen.
    fn source(&self, image: &ImageRef, version: &str) -> Option<(String, String)> {
        let versioned = |kind: &str, name: &str| {
            let url = format!("{BASE}/cdn/{version}/img/{kind}/{name}.png");
            (url, format!("{kind}-{name}.png"))
        };
        Some(match image {
            ImageRef::ProfileIcon(id) => versioned("profileicon", &id.to_string()),
            ImageRef::Champion(name) => {
                versioned("champion", self.champions.get(&name.to_lowercase())?)
            }
            ImageRef::ChampionNumber(id) => {
                versioned("champion", self.champions.get(&id.to_string())?)
            }
            ImageRef::Item(id) => versioned("item", &id.to_string()),
            ImageRef::Spell(id) => versioned("spell", self.spells.get(id)?),
            // Las runas no llevan versión en la dirección.
            ImageRef::Rune(id) => {
                let icon = self.runes.get(id)?;
                (format!("{BASE}/cdn/img/{icon}"), format!("rune-{id}.png"))
            }
        })
    }

    pub async fn fetch(
        &self,
        image: &ImageRef,
        version: &str,
        folder: &Path,
    ) -> anyhow::Result<PathBuf> {
        let (url, name) = self
            .source(image, version)
            .with_context(|| format!("imagen desconocida: {image:?}"))?;
        let path = folder.join(name);
        download(url, &path).await?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_spanish_names() {
        let mut index = Index::default();
        for name in ["Master Yi", "Maestro Yi"] {
            index.add_champions(&serde_json::json!(
                {"data": {"MasterYi": {"key": "11", "name": name}}}
            ));
        }
        for name in ["Master Yi", "maestro yi"] {
            let image = ImageRef::Champion(name.into());
            let (_, file) = index.source(&image, "1.2.3").unwrap();
            assert_eq!(file, "champion-MasterYi.png");
        }
    }

    #[test]
    fn resolves_file_names() {
        let mut index = Index::default();
        index.add_champions(&serde_json::json!(
            {"data": {"MonkeyKing": {"key": "62", "name": "Wukong"}}}
        ));
        for image in [
            ImageRef::Champion("Wukong".into()),
            ImageRef::ChampionNumber(62),
        ] {
            let (_, file) = index.source(&image, "1.2.3").unwrap();
            assert_eq!(file, "champion-MonkeyKing.png");
        }
    }
}
