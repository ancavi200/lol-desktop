//! Puerta de entrada de la interfaz a los datos. Tiene su propio runtime de
//! tokio, así que sus futuros se pueden esperar desde cualquier ejecutor.

use std::{
    collections::HashMap,
    future::Future,
    path::PathBuf,
    sync::{Arc, Mutex as StdMutex},
    time::{Duration, SystemTime},
};

use anyhow::Context;
use serde::{Serialize, de::DeserializeOwned};
use tokio::{
    runtime::Runtime,
    sync::{Mutex, OnceCell, Semaphore},
    task::{JoinHandle, JoinSet},
};

use crate::cache::{self, Cache};
use crate::champions::{AnalysisData, Position, RankFilter, RankStats, TierEntry};
use crate::ddragon;
use crate::images::{self, ImageRef, Index};
use crate::ladder::{Apex, LadderEntry};
use crate::live::LiveGame;
use crate::matches::Match;
use crate::opgg::{self, OpggClient};
use crate::profile::{Account, Profile};
use crate::queues::QueueGroup;
use crate::riot::{self, RiotClient};
use crate::runes::{self, RuneVariant};
use crate::trends::LpPoint;

pub use crate::cache::Entry;
pub use crate::ddragon::Champions;
pub use crate::images::RuneTree;

const TIMEOUT: Duration = Duration::from_secs(20);
/// Las cifras por rango cambian despacio: valen un día si no cambia el parche.
const RANK_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// Peticiones por rango a la vez.
const RANK_REQUESTS: usize = 32;
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

pub type TierList = Entry<Vec<TierEntry>>;
pub type Analysis = Entry<AnalysisData>;
pub type SpellNames = HashMap<u32, String>;

/// Qué cola tiene datos para la elegida: las normales usan los de SoloQ.
pub fn stats_queue(queue: QueueGroup) -> QueueGroup {
    match queue {
        QueueGroup::Flex => QueueGroup::Flex,
        QueueGroup::SoloQ | QueueGroup::Normal => QueueGroup::SoloQ,
    }
}

struct Downloads(Semaphore);

struct RankSlots(Semaphore);

impl Default for RankSlots {
    fn default() -> Self {
        Self(Semaphore::new(RANK_REQUESTS))
    }
}

impl Default for Downloads {
    fn default() -> Self {
        Self(Semaphore::new(8))
    }
}

#[derive(Default)]
struct Shared {
    opgg: Mutex<Option<Arc<OpggClient>>>,
    version: OnceCell<String>,
    riot: OnceCell<RiotClient>,
    images: OnceCell<(String, Index)>,
    /// Descargas de imágenes a la vez.
    downloads: Downloads,
    rank_slots: RankSlots,
    /// Precarga en curso; al cambiar de rango se cancela.
    prefetch: StdMutex<Option<AbortOnDrop<()>>>,
    /// `None` si no se pudo abrir: la app funciona igual, sin guardar.
    cache: Option<StdMutex<Cache>>,
}

pub struct DataService {
    runtime: Runtime,
    shared: Arc<Shared>,
}

impl DataService {
    pub fn new() -> anyhow::Result<Self> {
        let cache = cache::default_path().and_then(|path| Cache::open(&path));
        if let Err(error) = &cache {
            eprintln!("Sin caché local: {error:#}");
        }
        Ok(Self {
            runtime: Runtime::new().context("no se pudo iniciar tokio")?,
            shared: Arc::new(Shared {
                cache: cache.ok().map(StdMutex::new),
                ..Default::default()
            }),
        })
    }

    /// Lo guardado en disco, aunque esté caducado. No usa la red.
    pub fn cached_tier_list(
        &self,
        position: Position,
    ) -> impl Future<Output = Option<TierList>> + use<> {
        self.cached(tier_key(position))
    }

    /// La lista al día: la guardada si sigue vigente; si no, la descarga.
    pub fn tier_list(
        &self,
        position: Position,
    ) -> impl Future<Output = anyhow::Result<TierList>> + use<> {
        let shared = self.shared.clone();
        join(self.runtime.spawn(async move {
            shared
                .load(tier_key(position), async |client| {
                    client.tier_list(position).await
                })
                .await
        }))
    }

    pub fn cached_analysis(
        &self,
        champion: &str,
        position: Position,
        queue: QueueGroup,
        rank: RankFilter,
    ) -> impl Future<Output = Option<Analysis>> + use<> {
        self.cached(analysis_key(champion, position, queue, rank))
    }

    pub fn analysis(
        &self,
        champion: &str,
        position: Position,
        queue: QueueGroup,
        rank: RankFilter,
    ) -> impl Future<Output = anyhow::Result<Analysis>> + use<> {
        let shared = self.shared.clone();
        let champion = champion.to_owned();
        join(self.runtime.spawn(async move {
            let key = analysis_key(&champion, position, queue, rank);
            shared
                .load(key, async |client| {
                    let analysis = client
                        .champion_analysis(&champion, position, queue, rank)
                        .await?;
                    Ok(analysis.data)
                })
                .await
        }))
    }

    /// La cuenta configurada en "Mi perfil".
    pub fn saved_account(&self) -> impl Future<Output = Option<Account>> + use<> {
        let entry = self.cached::<Account>("account".into());
        async move { entry.await.map(|entry| entry.value) }
    }

    /// Consulta el perfil, lo guarda como cuenta propia y anota su LP.
    pub fn my_profile(
        &self,
        account: Account,
    ) -> impl Future<Output = anyhow::Result<Profile>> + use<> {
        let shared = self.shared.clone();
        join(self.runtime.spawn(async move {
            let riot = shared.riot().await?;
            let profile = riot.profile(&account).await?;
            shared.write(
                "profile",
                &Entry {
                    value: profile.clone(),
                    fetched_at: SystemTime::now(),
                    patch: None,
                },
            );
            shared.write(
                "account",
                &Entry {
                    value: account,
                    fetched_at: SystemTime::now(),
                    patch: None,
                },
            );
            if let Some(Ok(cache)) = shared.cache.as_ref().map(StdMutex::lock)
                && let Err(error) = cache.record_ranks(&profile)
            {
                eprintln!("No se pudo anotar el LP: {error:#}");
            }
            Ok(profile)
        }))
    }

    /// Las partidas guardadas, sin usar la red.
    pub fn history(
        &self,
        account: Account,
    ) -> impl Future<Output = anyhow::Result<Vec<Match>>> + use<> {
        let shared = self.shared.clone();
        let task = self
            .runtime
            .spawn_blocking(move || shared.cache()?.matches(&account.id()));
        join(task)
    }

    /// Las clasificaciones anotadas hasta ahora.
    pub fn lp_history(
        &self,
        account: Account,
    ) -> impl Future<Output = anyhow::Result<Vec<LpPoint>>> + use<> {
        let shared = self.shared.clone();
        let task = self
            .runtime
            .spawn_blocking(move || shared.cache()?.lp_history(&account.id()));
        join(task)
    }

    /// Descarga solo las partidas nuevas y devuelve cuántas. La primera vez,
    /// las 20 más recientes.
    pub fn sync_history(
        &self,
        account: Account,
    ) -> impl Future<Output = anyhow::Result<usize>> + use<> {
        let shared = self.shared.clone();
        join(
            self.runtime
                .spawn(async move { shared.sync_history(&account).await }),
        )
    }

    /// Descarga las 20 anteriores a las ya guardadas.
    pub fn older_history(
        &self,
        account: Account,
    ) -> impl Future<Output = anyhow::Result<usize>> + use<> {
        let shared = self.shared.clone();
        join(self.runtime.spawn(async move {
            let riot = shared.riot().await?;
            let id = account.id();
            let known = shared.cache()?.match_ids(&id)?;
            let puuid = riot.puuid(&account).await?;
            let page = riot
                .match_ids(&account.platform, &puuid, known.len())
                .await?;
            let mut new = 0;
            for match_id in page.iter().filter(|id| !known.contains(*id)) {
                let game = riot.game(&account.platform, &puuid, match_id).await?;
                shared.cache()?.put_match(&id, &game)?;
                new += 1;
            }
            Ok(new)
        }))
    }

    /// Ruta local de una imagen; se descarga la primera vez.
    pub fn image(&self, image: ImageRef) -> impl Future<Output = anyhow::Result<PathBuf>> + use<> {
        let shared = self.shared.clone();
        join(
            self.runtime
                .spawn(async move { shared.image(&image).await }),
        )
    }

    /// Perfil de otro jugador: no se guarda como propio ni se anota su LP.
    pub fn player_profile(
        &self,
        account: Account,
    ) -> impl Future<Output = anyhow::Result<Profile>> + use<> {
        let shared = self.shared.clone();
        join(
            self.runtime
                .spawn(async move { shared.riot().await?.profile(&account).await }),
        )
    }

    /// La clasificación; se reutiliza durante 10 minutos.
    pub fn ladder(
        &self,
        platform: &str,
        apex: Apex,
        queue: QueueGroup,
    ) -> impl Future<Output = anyhow::Result<Entry<Vec<LadderEntry>>>> + use<> {
        const MAX_AGE: Duration = Duration::from_secs(10 * 60);
        let shared = self.shared.clone();
        let platform = platform.to_owned();
        join(self.runtime.spawn(async move {
            let key = format!("ladder/{platform}/{apex:?}/{queue:?}");
            if let Some(entry) = shared.read::<Vec<LadderEntry>>(&key)
                && entry.fetched_at.elapsed().is_ok_and(|age| age < MAX_AGE)
            {
                return Ok(entry);
            }
            let entry = Entry {
                value: shared.riot().await?.ladder(&platform, apex, queue).await?,
                fetched_at: SystemTime::now(),
                patch: None,
            };
            shared.write(&key, &entry);
            Ok(entry)
        }))
    }

    /// `nombre#tag`; se guarda para no volver a pedirlo.
    pub fn riot_id(
        &self,
        platform: &str,
        puuid: &str,
    ) -> impl Future<Output = anyhow::Result<String>> + use<> {
        let shared = self.shared.clone();
        let (platform, puuid) = (platform.to_owned(), puuid.to_owned());
        join(self.runtime.spawn(async move {
            let key = format!("riot_id/{puuid}");
            if let Some(entry) = shared.read::<String>(&key) {
                return Ok(entry.value);
            }
            let value = shared.riot().await?.riot_id(&platform, &puuid).await?;
            let entry = Entry {
                value,
                fetched_at: SystemTime::now(),
                patch: None,
            };
            shared.write(&key, &entry);
            Ok(entry.value)
        }))
    }

    /// La partida en curso de la cuenta, si la hay.
    pub fn live_game(
        &self,
        account: Account,
    ) -> impl Future<Output = anyhow::Result<Option<LiveGame>>> + use<> {
        let shared = self.shared.clone();
        join(self.runtime.spawn(async move {
            let riot = shared.riot().await?;
            let puuid = riot.puuid(&account).await?;
            riot.live_game(&account.platform, &puuid).await
        }))
    }

    /// Estadísticas generales de cada campeón en su línea más habitual.
    pub fn champion_stats(
        &self,
    ) -> impl Future<Output = anyhow::Result<HashMap<u32, (Position, TierEntry)>>> + use<> {
        let shared = self.shared.clone();
        join(self.runtime.spawn(async move {
            // La tier list usa los nombres en inglés.
            let version = shared.version().await.context("sin Data Dragon")?;
            let numbers = ddragon::champion_numbers(&version).await?;
            let mut stats: HashMap<u32, (Position, TierEntry)> = HashMap::new();
            for position in Position::ALL {
                let list = shared
                    .load(tier_key(position), async |client| {
                        client.tier_list(position).await
                    })
                    .await?;
                for entry in list.value {
                    let Some(&id) = numbers.get(&entry.champion) else {
                        continue;
                    };
                    let usual = stats
                        .get(&id)
                        .is_none_or(|(_, other)| entry.role_rate > other.role_rate);
                    if usual {
                        stats.insert(id, (position, entry));
                    }
                }
            }
            Ok(stats)
        }))
    }

    /// Las cifras de un rango. Si se descarta el futuro, se cancela.
    pub fn rank_stats(
        &self,
        champion: &str,
        position: Position,
        rank: RankFilter,
    ) -> impl Future<Output = anyhow::Result<RankStats>> + use<> {
        let shared = self.shared.clone();
        let champion = champion.to_owned();
        let mut task = AbortOnDrop(
            self.runtime
                .spawn(async move { shared.rank_stats(&champion, position, rank).await }),
        );
        async move { (&mut task.0).await.context("la tarea se interrumpió")? }
    }

    /// Todo lo guardado de golpe, sin descargar. El último valor indica si
    /// sigue vigente.
    pub fn cached_rank_stats(
        &self,
        champions: Vec<String>,
        position: Position,
        rank: RankFilter,
    ) -> impl Future<Output = Vec<(String, RankStats, bool)>> + use<> {
        let shared = self.shared.clone();
        let task = self.runtime.spawn(async move {
            let patch = shared.version().await.as_deref().map(ddragon::patch_of);
            champions
                .into_iter()
                .filter_map(|champion| {
                    let key = rank_key(&champion, position, rank);
                    let entry = shared.read::<RankStats>(&key)?;
                    let fresh = entry.is_fresh_for(RANK_MAX_AGE, patch.as_deref());
                    Some((champion, entry.value, fresh))
                })
                .collect::<Vec<_>>()
        });
        async move { task.await.unwrap_or_default() }
    }

    /// Deja guardadas en segundo plano las otras líneas del rango.
    pub fn prefetch_ranks(&self, rank: RankFilter, visible: Position) {
        let shared = self.shared.clone();
        let task = self.runtime.spawn(async move {
            for position in Position::ALL.into_iter().filter(|p| *p != visible) {
                let list = shared
                    .load(tier_key(position), async |client| {
                        client.tier_list(position).await
                    })
                    .await;
                // Sin conexión no se insiste.
                let Ok(list) = list else { return };
                // Al cancelar la precarga, el conjunto cancela sus peticiones.
                let mut group = JoinSet::new();
                // De cuatro en cuatro, para dejar sitio a lo que se ve.
                for entries in list.value.chunks(4) {
                    for entry in entries {
                        let shared = shared.clone();
                        let champion = entry.champion.clone();
                        group.spawn(async move {
                            shared.rank_stats(&champion, position, rank).await.is_ok()
                        });
                    }
                    let mut any = false;
                    while let Some(done) = group.join_next().await {
                        any |= done.unwrap_or(false);
                    }
                    if !any {
                        return;
                    }
                }
            }
        });
        if let Ok(mut slot) = self.shared.prefetch.lock() {
            *slot = Some(AbortOnDrop(task));
        }
    }

    /// El rango elegido la última vez.
    pub fn saved_rank(&self) -> impl Future<Output = Option<RankFilter>> + use<> {
        let entry = self.cached::<Option<String>>("rank_filter".into());
        async move {
            let key = entry.await?.value?;
            RankFilter::ALL.into_iter().find(|rank| rank.key() == key)
        }
    }

    pub fn save_rank(&self, rank: Option<RankFilter>) {
        let shared = self.shared.clone();
        self.runtime.spawn_blocking(move || {
            let entry = Entry {
                value: rank.map(|rank| rank.key().to_owned()),
                fetched_at: SystemTime::now(),
                patch: None,
            };
            shared.write("rank_filter", &entry);
        });
    }

    /// Hasta tres páginas de runas distintas, de más a menos usada.
    pub fn rune_variants(
        &self,
        champion: &str,
        position: Position,
        queue: QueueGroup,
    ) -> impl Future<Output = anyhow::Result<Vec<RuneVariant>>> + use<> {
        let shared = self.shared.clone();
        let champion = champion.to_owned();
        let queue = stats_queue(queue);
        join(self.runtime.spawn(async move {
            let mut group = JoinSet::new();
            for (order, rank) in runes::BRACKETS.into_iter().enumerate() {
                let (shared, champion) = (shared.clone(), champion.clone());
                group.spawn(async move {
                    let _permit = shared.rank_slots.0.acquire().await?;
                    let key = format!("runes/{champion}/{}/{queue:?}/{rank:?}", position.key());
                    let entry = shared
                        .load_for(key, RANK_MAX_AGE, async |client| {
                            client.rank_runes(&champion, position, queue, rank).await
                        })
                        .await?;
                    anyhow::Ok((order, rank, entry.value))
                });
            }
            // Un tramo sin datos no impide comparar los demás.
            let mut pages: Vec<_> = group
                .join_all()
                .await
                .into_iter()
                .filter_map(Result::ok)
                .collect();
            anyhow::ensure!(!pages.is_empty(), "sin páginas de runas");
            pages.sort_by_key(|(order, ..)| *order);
            let pages = pages.into_iter().map(|(_, rank, page)| (rank, page));
            Ok(runes::top_variants(pages.collect()))
        }))
    }

    pub fn rune_trees(&self) -> impl Future<Output = anyhow::Result<Vec<RuneTree>>> + use<> {
        let shared = self.shared.clone();
        join(self.runtime.spawn(async move {
            let version = shared.data_version().await?;
            let folder = cache::default_path()?.with_file_name("images");
            images::rune_trees(&version, &folder.join(&version)).await
        }))
    }

    pub fn champions(&self) -> impl Future<Output = anyhow::Result<Champions>> + use<> {
        let shared = self.shared.clone();
        join(self.runtime.spawn(async move {
            let version = shared.version().await.context("sin Data Dragon")?;
            ddragon::champions(&version).await
        }))
    }

    /// El último perfil guardado, sin usar la red.
    pub fn cached_profile(&self) -> impl Future<Output = Option<Profile>> + use<> {
        let entry = self.cached::<Profile>("profile".into());
        async move { entry.await.map(|entry| entry.value) }
    }

    pub fn spell_names(&self) -> impl Future<Output = anyhow::Result<SpellNames>> + use<> {
        let shared = self.shared.clone();
        join(self.runtime.spawn(async move {
            let version = shared.version().await;
            let stored = shared.read::<SpellNames>("spells");
            let patch = version.as_deref().map(ddragon::patch_of);
            match (stored, version) {
                (Some(entry), _) if entry.is_fresh(patch.as_deref()) => Ok(entry.value),
                (_, Some(version)) => {
                    let value =
                        tokio::time::timeout(TIMEOUT, ddragon::spell_names(&version)).await??;
                    let entry = Entry {
                        value,
                        fetched_at: SystemTime::now(),
                        patch,
                    };
                    shared.write("spells", &entry);
                    Ok(entry.value)
                }
                (stored, None) => Ok(stored.context("sin nombres de hechizos")?.value),
            }
        }))
    }

    fn cached<T>(&self, key: String) -> impl Future<Output = Option<Entry<T>>> + use<T>
    where
        T: DeserializeOwned + Send + 'static,
    {
        let shared = self.shared.clone();
        let task = self.runtime.spawn_blocking(move || shared.read(&key));
        async move { task.await.ok().flatten() }
    }
}

/// Cancela la tarea al descartarse.
struct AbortOnDrop<T>(JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn join<T>(task: JoinHandle<anyhow::Result<T>>) -> anyhow::Result<T> {
    task.await.context("la tarea se interrumpió")?
}

fn tier_key(position: Position) -> String {
    format!("tier_list_en/{}", position.key())
}

fn rank_key(champion: &str, position: Position, rank: RankFilter) -> String {
    format!("rank_stats/{champion}/{}/{rank:?}", position.key())
}

fn analysis_key(champion: &str, position: Position, queue: QueueGroup, rank: RankFilter) -> String {
    let queue = stats_queue(queue);
    format!("analysis3/{champion}/{}/{queue:?}/{rank:?}", position.key())
}

impl Shared {
    // Lecturas y escrituras pequeñas, fuera del hilo de la interfaz.
    fn read<T: DeserializeOwned>(&self, key: &str) -> Option<Entry<T>> {
        let cache = self.cache.as_ref()?.lock().ok()?;
        cache.get(key).unwrap_or_else(|error| {
            eprintln!("No se pudo leer la caché: {error:#}");
            None
        })
    }

    fn write<T: Serialize>(&self, key: &str, entry: &Entry<T>) {
        let Some(Ok(cache)) = self.cache.as_ref().map(StdMutex::lock) else {
            return;
        };
        if let Err(error) = cache.put(key, entry) {
            eprintln!("No se pudo guardar en la caché: {error:#}");
        }
    }

    async fn version(&self) -> Option<String> {
        let request = self.version.get_or_try_init(|| async {
            tokio::time::timeout(VERSION_TIMEOUT, ddragon::current_version()).await?
        });
        request.await.ok().cloned()
    }

    /// La versión actual de Data Dragon; sin conexión, la última usada.
    async fn data_version(&self) -> anyhow::Result<String> {
        let Some(version) = self.version().await else {
            let stored = self.read::<String>("ddragon_version");
            return Ok(stored.context("sin Data Dragon")?.value);
        };
        let entry = Entry {
            value: version.clone(),
            fetched_at: SystemTime::now(),
            patch: None,
        };
        self.write("ddragon_version", &entry);
        Ok(version)
    }

    async fn image(&self, image: &ImageRef) -> anyhow::Result<PathBuf> {
        let _permit = self.downloads.0.acquire().await?;
        let folder = cache::default_path()?.with_file_name("images");
        let (version, index) = self
            .images
            .get_or_try_init(|| async {
                let version = self.data_version().await?;
                let index = Index::load(&version, &folder.join(&version)).await?;
                anyhow::Ok((version, index))
            })
            .await?;
        index.fetch(image, version, &folder.join(version)).await
    }

    async fn riot(&self) -> anyhow::Result<&RiotClient> {
        self.riot
            .get_or_try_init(|| async { RiotClient::from_env() })
            .await
    }

    fn cache(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Cache>> {
        let cache = self.cache.as_ref().context("sin base de datos local")?;
        cache
            .lock()
            .ok()
            .context("la base de datos quedó bloqueada")
    }

    async fn sync_history(&self, account: &Account) -> anyhow::Result<usize> {
        /// Tope por sincronización si hace mucho de la anterior.
        const MAX_NEW: usize = 100;

        let riot = self.riot().await?;
        let id = account.id();
        let known = self.cache()?.match_ids(&id)?;
        let puuid = riot.puuid(account).await?;

        let mut new = Vec::new();
        for start in (0..MAX_NEW).step_by(riot::PAGE) {
            let page = riot.match_ids(&account.platform, &puuid, start).await?;
            let before = new.len();
            new.extend(page.iter().filter(|id| !known.contains(*id)).cloned());
            // Se sigue solo si toda la página era nueva y ya había historial.
            if known.is_empty() || new.len() - before < riot::PAGE {
                break;
            }
        }

        // De la más antigua a la más nueva: si se corta, no quedan huecos
        // entre lo guardado, y lo que falta se pide la próxima vez.
        for match_id in new.iter().rev() {
            let game = riot.game(&account.platform, &puuid, match_id).await?;
            self.cache()?.put_match(&id, &game)?;
        }
        Ok(new.len())
    }

    async fn rank_stats(
        &self,
        champion: &str,
        position: Position,
        rank: RankFilter,
    ) -> anyhow::Result<RankStats> {
        let _permit = self.rank_slots.0.acquire().await?;
        let key = rank_key(champion, position, rank);
        let entry = self
            .load_for(key, RANK_MAX_AGE, async |client| {
                client.rank_stats(champion, position, rank).await
            })
            .await?;
        Ok(entry.value)
    }

    async fn client(&self) -> anyhow::Result<Arc<OpggClient>> {
        let mut slot = self.opgg.lock().await;
        if let Some(client) = slot.as_ref() {
            return Ok(client.clone());
        }
        let client = Arc::new(OpggClient::connect(opgg::URL).await?);
        *slot = Some(client.clone());
        Ok(client)
    }

    /// Devuelve lo guardado si sigue vigente; si no, lo descarga y lo guarda.
    async fn load<T>(
        &self,
        key: String,
        fetch: impl AsyncFnOnce(Arc<OpggClient>) -> anyhow::Result<T>,
    ) -> anyhow::Result<Entry<T>>
    where
        T: Serialize + DeserializeOwned,
    {
        self.load_for(key, cache::TTL, fetch).await
    }

    async fn load_for<T>(
        &self,
        key: String,
        max_age: Duration,
        fetch: impl AsyncFnOnce(Arc<OpggClient>) -> anyhow::Result<T>,
    ) -> anyhow::Result<Entry<T>>
    where
        T: Serialize + DeserializeOwned,
    {
        let patch = self.version().await.as_deref().map(ddragon::patch_of);
        if let Some(entry) = self.read::<T>(&key)
            && entry.is_fresh_for(max_age, patch.as_deref())
        {
            return Ok(entry);
        }

        let result = tokio::time::timeout(TIMEOUT, async { fetch(self.client().await?).await })
            .await
            .context("OP.GG no responde")
            .and_then(|result| result);
        let value = match result {
            Ok(value) => value,
            Err(error) => {
                // Tras un fallo se vuelve a conectar en el siguiente intento.
                *self.opgg.lock().await = None;
                // El detalle va a la terminal; la interfaz recibe algo corto.
                eprintln!("Fallo al descargar {key}: {error:#}");
                anyhow::bail!("sin respuesta de la fuente de datos");
            }
        };
        let entry = Entry {
            value,
            fetched_at: SystemTime::now(),
            patch,
        };
        self.write(&key, &entry);
        Ok(entry)
    }
}
