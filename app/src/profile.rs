//! "Mi perfil": cuenta, rangos, maestrías, historial y estadísticas.

use std::{rc::Rc, time::SystemTime};

use gpui::{
    Context, Div, Entity, FocusHandle, KeyDownEvent, SharedString, Window, div, prelude::*, px, rgb,
};
use lol_core::{
    data::{Champions, DataService},
    images::ImageRef,
    matches::{Match, Player, Totals, filter, totals_by},
    profile::{Account, Profile},
    queues::{self, QueueGroup},
    trends::{LpPoint, lp_changes, recent},
};

use crate::images::{Images, icon};
use crate::theme::{
    ACCENT, ERROR, MUTED, PANEL, SURFACE, WIN, button, card, rank_name, rate_color,
};
use crate::tier_list::percent;

pub const PLATFORMS: [&str; 6] = ["euw1", "eun1", "na1", "br1", "kr", "la1"];
const MODES: [(&str, Option<QueueGroup>); 4] = [
    ("Todos", None),
    ("SoloQ", Some(QueueGroup::SoloQ)),
    ("Flex", Some(QueueGroup::Flex)),
    ("Normales", Some(QueueGroup::Normal)),
];

pub struct ProfileView {
    /// "Mi perfil", o la búsqueda de cualquier jugador.
    own: bool,
    data: Rc<DataService>,
    images: Entity<Images>,
    focus: FocusHandle,
    riot_id: String,
    platform: &'static str,
    profile: Option<Profile>,
    matches: Vec<Match>,
    champions: Champions,
    lp: Vec<LpPoint>,
    mode: Option<QueueGroup>,
    /// Vista de estadísticas en lugar del historial.
    show_stats: bool,
    open_match: Option<String>,
    busy: bool,
    error: Option<SharedString>,
}

impl ProfileView {
    pub fn new(
        own: bool,
        data: Rc<DataService>,
        images: Entity<Images>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        Self::load(own, &data, cx);

        Self {
            own,
            data,
            images,
            focus: cx.focus_handle(),
            riot_id: String::new(),
            platform: "euw1",
            profile: None,
            matches: Vec::new(),
            champions: Champions::default(),
            lp: Vec::new(),
            mode: None,
            show_stats: false,
            open_match: None,
            busy: false,
            error: None,
        }
    }

    /// Nombres de campeones y, en "Mi perfil", lo último guardado.
    fn load(own: bool, data: &DataService, cx: &mut Context<Self>) {
        let cached = own.then(|| data.cached_profile());
        let champions = data.champions();
        cx.spawn(async move |this, cx| {
            // Primero lo guardado; después se actualiza.
            let cached = match cached {
                Some(cached) => cached.await,
                None => None,
            };
            let history = this.update(cx, |view, cx| {
                let profile = cached?;
                let account = profile.account.clone();
                view.riot_id = format!("{}#{}", account.name, account.tag);
                view.platform = PLATFORMS
                    .into_iter()
                    .find(|p| *p == account.platform)
                    .unwrap_or("euw1");
                view.profile = Some(profile);
                cx.notify();
                Some(view.data.history(account))
            });
            let Ok(history) = history else { return };
            if own && history.is_none() {
                // Cuenta guardada sin perfil (p. ej. desde la terminal).
                let Ok(saved) = this.update(cx, |view, _| view.data.saved_account()) else {
                    return;
                };
                if let Some(account) = saved.await {
                    this.update(cx, |view, cx| {
                        view.riot_id = format!("{}#{}", account.name, account.tag);
                        view.platform = PLATFORMS
                            .into_iter()
                            .find(|p| *p == account.platform)
                            .unwrap_or("euw1");
                        view.refresh(false, cx);
                    })
                    .ok();
                }
            }
            if let Some(history) = history {
                let matches = history.await.unwrap_or_default();
                this.update(cx, |view, cx| {
                    view.matches = matches;
                    view.refresh(false, cx);
                })
                .ok();
            }
            if let Ok(champions) = champions.await {
                this.update(cx, |view, cx| {
                    view.champions = champions;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    /// Busca un jugador elegido en otra pantalla.
    pub fn search(&mut self, riot_id: String, platform: &'static str, cx: &mut Context<Self>) {
        if !self.busy {
            self.riot_id = riot_id;
            self.platform = platform;
            self.refresh(false, cx);
        }
    }

    /// Actualiza perfil e historial. Con `older`, pide partidas anteriores.
    fn refresh(&mut self, older: bool, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let account = match Account::parse(&self.riot_id, self.platform) {
            Ok(account) => account,
            Err(error) => {
                self.error = Some(error.to_string().into());
                cx.notify();
                return;
            }
        };
        self.busy = true;
        self.error = None;
        cx.notify();
        let mine = self.own.then(|| self.data.my_profile(account.clone()));
        let other = (!self.own).then(|| self.data.player_profile(account.clone()));
        cx.spawn(async move |this, cx| {
            let result = async {
                let profile = match (mine, other) {
                    (Some(mine), _) => mine.await?,
                    (_, Some(other)) => other.await?,
                    _ => anyhow::bail!("sin consulta"),
                };
                let request = this.update(cx, |view, cx| {
                    // Al cambiar de cuenta no se mezclan historiales.
                    if view.profile.as_ref().map(|p| &p.account) != Some(&profile.account) {
                        view.matches.clear();
                        view.lp.clear();
                    }
                    view.profile = Some(profile);
                    cx.notify();
                    let data = view.data.clone();
                    let sync = (!older).then(|| data.sync_history(account.clone()));
                    let previous = older.then(|| data.older_history(account.clone()));
                    (sync, previous)
                })?;
                match request {
                    (Some(sync), _) => sync.await?,
                    (_, Some(previous)) => previous.await?,
                    _ => 0,
                };
                anyhow::Ok(())
            }
            .await;
            // Aunque falle a medias, se enseña lo que se llegó a guardar.
            let Ok((history, lp)) = this.update(cx, |view, _| {
                (
                    view.data.history(account.clone()),
                    view.data.lp_history(account),
                )
            }) else {
                return;
            };
            let (matches, lp) = (history.await, lp.await);
            this.update(cx, |view, cx| {
                view.busy = false;
                view.error = result.err().map(|error| format!("{error:#}").into());
                if let Ok(matches) = matches {
                    view.matches = matches;
                }
                if let Ok(lp) = lp {
                    view.lp = lp;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn type_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        let shortcut = (key.modifiers.control && !key.modifiers.alt) || key.modifiers.platform;
        match key.key.as_str() {
            "backspace" => {
                self.riot_id.pop();
            }
            "enter" => self.refresh(false, cx),
            "v" if shortcut => {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.riot_id.push_str(text.trim());
                }
            }
            _ if !shortcut => {
                if let Some(text) = &key.key_char {
                    self.riot_id
                        .extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn form(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let focused = self.focus.is_focused(window);
        let text = match (self.riot_id.is_empty(), focused) {
            (true, false) => "Escribe nombre#tag".to_string(),
            (_, true) => format!("{}|", self.riot_id),
            _ => self.riot_id.clone(),
        };
        let input = div()
            .id("riot-id")
            .track_focus(&self.focus)
            .w(px(280.))
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(if focused { ACCENT } else { PANEL }))
            .child(text)
            .on_click(cx.listener(|view, _, window, cx| {
                window.focus(&view.focus, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(Self::type_key));
        div()
            .flex()
            .gap_2()
            .items_center()
            .child(input)
            .children(PLATFORMS.map(|platform| {
                button(platform, platform, platform == self.platform).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.platform = platform;
                        cx.notify();
                    },
                ))
            }))
            .child(
                button(
                    "update",
                    if self.own { "Actualizar" } else { "Buscar" },
                    true,
                )
                .on_click(cx.listener(|view, _, _, cx| view.refresh(false, cx))),
            )
    }

    fn summary(&self, profile: &Profile, cx: &mut Context<Self>) -> Div {
        let face = ImageRef::ProfileIcon(profile.icon_id);
        let face = icon(&self.images, face, 64., cx);
        let name = format!("{}#{}", profile.account.name, profile.account.tag);
        let level = format!("Nivel {}", profile.level);
        let header = div()
            .flex()
            .items_center()
            .gap_3()
            .pb_3()
            .child(face)
            .child(
                div()
                    .child(div().text_xl().child(name))
                    .child(div().text_color(rgb(MUTED)).child(level)),
            );
        let queues = [("SoloQ", QueueGroup::SoloQ), ("Flex", QueueGroup::Flex)];
        let ranks = queues.map(|(title, queue)| {
            let card = card(title).flex_1();
            let Some(rank) = profile.ranks.iter().find(|r| r.queue == queue) else {
                return card.child("Sin clasificación");
            };
            let games = rank.wins + rank.losses;
            let rate = f64::from(rank.wins) / f64::from(games.max(1));
            let division = format!("{} {}", rank_name(&rank.tier), rank.division);
            card.child(div().text_xl().child(division))
                .child(format!("{} LP", rank.lp))
                .child(div().text_color(rgb(rate_color(rate))).child(format!(
                    "{} de victorias en {games} partidas",
                    percent(rate)
                )))
        });
        let mut masteries = Vec::new();
        for mastery in &profile.masteries {
            let champion = ImageRef::ChampionNumber(mastery.champion_id);
            let small = |text: String| div().text_xs().child(text);
            masteries.push(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .w(px(64.))
                    .child(icon(&self.images, champion, 40., cx))
                    .child(small(format!("Nivel {}", mastery.level)))
                    .child(small(format!("{} mil", mastery.points / 1000)).text_color(rgb(MUTED))),
            );
        }
        let list = div().flex().flex_wrap().gap_2().children(masteries);
        div()
            .child(header)
            .child(div().flex().gap_3().children(ranks))
            .child(card("Maestrías").child(list))
    }

    fn champion_name(&self, internal: &str) -> String {
        let name = self.champions.by_internal.get(&internal.to_lowercase());
        name.cloned().unwrap_or_else(|| internal.to_owned())
    }

    fn stats(&self) -> Div {
        let table = |title: &'static str, key: fn(&Player) -> &str, champions: bool| {
            let rows = totals_by(&self.matches, self.mode, key)
                .into_iter()
                .take(10)
                .map(|(name, t)| {
                    let name = if champions {
                        self.champion_name(&name)
                    } else {
                        position(&name).to_owned()
                    };
                    line([
                        name,
                        t.games.to_string(),
                        percent(t.win_rate()),
                        format!("{:.2}", t.kda()),
                        format!("{:.1}", t.minions_per_minute()),
                        format!("{:.0}", t.gold_per_game()),
                        format!("{:.0}", t.damage_per_game()),
                        format!("{:.0}", t.vision_per_game()),
                    ])
                });
            let header = [
                title,
                "Partidas",
                "Victorias",
                "KDA",
                "Súb/min",
                "Oro",
                "Daño",
                "Visión",
            ];
            div()
                .pt_3()
                .child(line(header.map(String::from)).text_color(rgb(MUTED)))
                .children(rows)
        };
        div()
            .child(table("Campeón", |player| &player.champion, true))
            .child(table("Posición", |player| &player.position, false))
    }

    fn trend(&self) -> Option<Div> {
        const SIZE: usize = 10;
        let recent = recent(&self.matches, self.mode, SIZE)?;
        let describe = |t: &Totals| {
            format!(
                "{} partidas · {} victorias · KDA {:.2} · {:.1} súb/min",
                t.games,
                percent(t.win_rate()),
                t.kda(),
                t.minions_per_minute()
            )
        };
        let (win, length) = recent.streak;
        let kind = match (win, length) {
            (true, 1) => "victoria",
            (true, _) => "victorias",
            (false, 1) => "derrota",
            (false, _) => "derrotas",
        };
        Some(
            div()
                .pt_3()
                .child(div().text_color(rgb(MUTED)).child("Tendencia reciente"))
                .child(div().child(format!("Racha actual: {length} {kind}")))
                .child(div().child(format!("Últimas: {}", describe(&recent.last))))
                .children(
                    recent
                        .previous
                        .map(|t| div().child(format!("Anteriores: {}", describe(&t)))),
                ),
        )
    }

    /// El LP solo se anota para la cuenta propia.
    fn lp_evolution_if_own(&self) -> Div {
        if self.own { self.lp_evolution() } else { div() }
    }

    /// Los últimos cambios de LP de las colas visibles.
    fn lp_evolution(&self) -> Div {
        let queues = [("SoloQ", QueueGroup::SoloQ), ("Flex", QueueGroup::Flex)];
        let sections = queues
            .into_iter()
            .filter(|(_, queue)| self.mode.is_none_or(|mode| mode == *queue))
            .map(|(name, queue)| {
                let points = lp_changes(&self.lp, queue);
                let first = points.len().saturating_sub(10);
                let min = points[first..].iter().map(|p| p.score()).min();
                let max = points[first..].iter().map(|p| p.score()).max();
                let (min, max) = (min.unwrap_or(0), max.unwrap_or(0));
                let rows = (first..points.len()).map(|i| {
                    let point = points[i];
                    let change = i.checked_sub(1).map_or(String::new(), |previous| {
                        format!("{:+} LP", point.score() - points[previous].score())
                    });
                    let share = (point.score() - min) as f32 / (max - min).max(1) as f32;
                    div()
                        .flex()
                        .gap_3()
                        .items_center()
                        .child(div().w(px(90.)).child(ago(point.taken_at * 1000)))
                        .child(div().w(px(160.)).child(format!(
                            "{} {} · {} LP",
                            rank_name(&point.tier),
                            point.division,
                            point.lp
                        )))
                        .child(div().w(px(70.)).child(change))
                        .child(div().h(px(8.)).w(px(20. + 200. * share)).bg(rgb(ACCENT)))
                });
                let note = (points.len() < 2).then(|| {
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child("Hace falta que cambie entre dos consultas para ver la evolución.")
                });
                div()
                    .pt_3()
                    .child(
                        div()
                            .text_color(rgb(MUTED))
                            .child(format!("Evolución del LP en {name}")),
                    )
                    .children(rows)
                    .children(note)
            });
        div().children(sections)
    }

    fn history(&self, cx: &mut Context<Self>) -> Div {
        let mut rows = Vec::new();
        for game in filter(&self.matches, self.mode) {
            let Some(me) = game.players.get(game.me) else {
                continue;
            };
            let queue = queues::find(game.queue_id).map_or("?", |queue| queue.name);
            let result = match (me.remake, me.win) {
                (true, _) => "Remake",
                (false, true) => "Victoria",
                (false, false) => "Derrota",
            };
            let id = game.id.clone();
            let open = self.open_match.as_ref() == Some(&game.id);
            let row = line([
                result.into(),
                queue.into(),
                self.champion_name(&me.champion),
                format!("{}/{}/{}", me.kills, me.deaths, me.assists),
                format!("{} min", game.duration_secs / 60),
                ago(game.started_at),
                String::new(),
                String::new(),
            ])
            .id(SharedString::from(game.id.clone()))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(PANEL)))
            .on_click(cx.listener(move |view, _, _, cx| {
                let same = view.open_match.as_ref() == Some(&id);
                view.open_match = (!same).then(|| id.clone());
                cx.notify();
            }));
            let champion = ImageRef::Champion(me.champion.clone());
            let picture = icon(&self.images, champion, 24., cx);
            let row = div()
                .flex()
                .items_center()
                .gap_2()
                .child(picture)
                .child(row);
            let color = match (me.remake, me.win) {
                (true, _) => MUTED,
                (false, true) => WIN,
                (false, false) => ERROR,
            };
            rows.push(
                div()
                    .mb_1()
                    .px_2()
                    .border_l_4()
                    .border_color(rgb(color))
                    .rounded_md()
                    .bg(rgb(SURFACE))
                    .child(row)
                    .children(open.then(|| self.detail(game, cx))),
            );
        }
        div()
            .pt_3()
            .child(div().text_color(rgb(MUTED)).child("Historial"))
            .children(rows)
    }

    fn detail(&self, game: &Match, cx: &mut Context<Self>) -> Div {
        let header = [
            "Jugador",
            "Campeón",
            "Equipo",
            "KDA",
            "Súbditos",
            "Oro",
            "Daño",
            "Visión",
        ];
        let mut players = Vec::new();
        for player in &game.players {
            let cells = line([
                player.name.clone(),
                self.champion_name(&player.champion),
                if player.win { "Ganador" } else { "Perdedor" }.into(),
                format!("{}/{}/{}", player.kills, player.deaths, player.assists),
                player.minions.to_string(),
                player.gold.to_string(),
                player.damage.to_string(),
                player.vision.to_string(),
            ]);
            let champion = ImageRef::Champion(player.champion.clone());
            let mut row = div()
                .flex()
                .items_center()
                .gap_1()
                .child(icon(&self.images, champion, 20., cx))
                .child(cells);
            for &item in player.items.iter().filter(|&&item| item != 0) {
                row = row.child(icon(&self.images, ImageRef::Item(item), 18., cx));
            }
            players.push(row);
        }
        div()
            .p_2()
            .bg(rgb(PANEL))
            .text_xs()
            .child(line(header.map(String::from)).text_color(rgb(MUTED)))
            .children(players)
    }
}

fn line(cells: [String; 8]) -> Div {
    let widths = [170., 150., 130., 90., 80., 80., 80., 60.];
    div().flex().py_1().children(
        cells
            .into_iter()
            .zip(widths)
            .map(|(cell, width)| div().w(px(width)).child(cell)),
    )
}

fn position(key: &str) -> &'static str {
    match key {
        "TOP" => "Superior",
        "JUNGLE" => "Jungla",
        "MIDDLE" => "Central",
        "BOTTOM" => "Tirador",
        "UTILITY" => "Apoyo",
        _ => "Sin posición",
    }
}

fn ago(started_at_ms: i64) -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let hours = now.saturating_sub(u64::try_from(started_at_ms / 1000).unwrap_or(0)) / 3600;
    match hours {
        0 => "ahora".into(),
        1..24 => format!("hace {hours} h"),
        _ => format!("hace {} d", hours / 24),
    }
}

impl Render for ProfileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let modes = MODES.map(|(title, mode)| {
            button(title, title, mode == self.mode).on_click(cx.listener(move |view, _, _, cx| {
                view.mode = mode;
                cx.notify();
            }))
        });
        let views = [("Historial", false), ("Estadísticas", true)].map(|(title, stats)| {
            button(title, title, stats == self.show_stats).on_click(cx.listener(
                move |view, _, _, cx| {
                    view.show_stats = stats;
                    cx.notify();
                },
            ))
        });
        let count = filter(&self.matches, self.mode).count();
        let mut content = div().id("profile").flex_1().min_h_0().overflow_y_scroll();
        if let Some(profile) = &self.profile {
            let summary = self.summary(profile, cx);
            content = content
                .child(summary)
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .pt_1()
                        .children(views)
                        .child(div().w(px(24.)))
                        .children(modes),
                )
                .child(div().pt_1().text_xs().text_color(rgb(MUTED)).child(format!(
                    "Calculado sobre {count} partidas guardadas, no sobre toda la temporada."
                )));
            content = if self.show_stats {
                content
                    .child(self.lp_evolution_if_own())
                    .child(self.stats())
            } else {
                content
                    .children(self.trend())
                    .child(self.history(cx))
                    .child(
                        div().flex().pt_2().child(
                            button("older", "Cargar 20 anteriores", false)
                                .on_click(cx.listener(|view, _, _, cx| view.refresh(true, cx))),
                        ),
                    )
            };
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .p_4()
            .child(self.form(window, cx))
            .children(self.busy.then(|| {
                div()
                    .text_color(rgb(MUTED))
                    .child("Actualizando… (puede esperar por el límite de Riot)")
            }))
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(rgb(ERROR)).child(error)),
            )
            .child(content)
    }
}
