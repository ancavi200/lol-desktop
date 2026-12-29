//! Tier list con buscador y columnas ordenables, y acceso a las fichas.

use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gpui::{
    Context, Div, Entity, FocusHandle, KeyDownEvent, MouseButton, NavigationDirection,
    SharedString, Task, Window, div, prelude::*, px, rgb,
};
use lol_core::{
    champions::{Position, RankFilter, RankStats, TierEntry},
    data::{DataService, TierList},
    images::ImageRef,
};

pub use crate::theme::{ACCENT, ERROR, MUTED, PANEL};
use crate::{
    champion::ChampionView,
    images::{Images, icon},
    theme::{button, position_name, rank_title, rate_color, tier_badge},
};

/// Título y anchura. La primera y la tercera van junto a imagen y distintivo.
const COLUMNS: [(&str, f32); 7] = [
    ("Puesto", 70.),
    ("Campeón", 220.),
    ("Nivel", 70.),
    ("Victorias", 100.),
    ("Elección", 90.),
    ("Bloqueo", 90.),
    ("Partidas", 100.),
];

/// Una fila: de la lista general o, con filtro, del rango elegido.
struct Row {
    champion: String,
    rank: Option<u32>,
    tier: Option<u8>,
    win: Option<f64>,
    pick: Option<f64>,
    ban: Option<f64>,
    plays: Option<u32>,
}

type StatsKey = (&'static str, String, &'static str);

#[derive(Default)]
struct State {
    list: Option<TierList>,
    loading: bool,
    error: Option<SharedString>,
}

pub struct TierListView {
    data: Rc<DataService>,
    images: Entity<Images>,
    champion: Option<Entity<ChampionView>>,
    position: Position,
    lists: HashMap<&'static str, State>,
    search: String,
    focus: FocusHandle,
    /// Columna por la que se ordena.
    sort: usize,
    /// `None`: la lista general de OP.GG, que no indica rango.
    filter: Option<RankFilter>,
    stats: HashMap<StatsKey, RankStats>,
    /// Al sustituirla se cancela el cálculo anterior.
    task: Option<Task<()>>,
    progress: Option<(usize, usize)>,
    /// Se ven cifras anteriores mientras llegan las nuevas.
    stale: bool,
    /// Último rango precargado.
    prefetched: Option<RankFilter>,
}

impl TierListView {
    pub fn new(data: Rc<DataService>, images: Entity<Images>, cx: &mut Context<Self>) -> Self {
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        let mut view = Self {
            data,
            images,
            champion: None,
            position: Position::Mid,
            lists: HashMap::new(),
            search: String::new(),
            focus: cx.focus_handle(),
            sort: 0,
            filter: None,
            stats: HashMap::new(),
            task: None,
            progress: None,
            stale: false,
            prefetched: None,
        };
        view.select(Position::Mid, cx);
        let saved = view.data.saved_rank();
        cx.spawn(async move |this, cx| {
            let rank = saved.await;
            this.update(cx, |view, cx| {
                // Si ya se tocó el filtro, manda la elección nueva.
                if view.filter.is_none() && rank.is_some() {
                    view.filter = rank;
                    view.load_ranks(cx);
                }
            })
            .ok();
        })
        .detach();
        view
    }

    fn select(&mut self, position: Position, cx: &mut Context<Self>) {
        self.position = position;
        self.champion = None;
        cx.notify();
        let key = position.key();
        let state = self.lists.entry(key).or_default();
        let current =
            state.error.is_none() && state.list.as_ref().is_some_and(|list| list.is_fresh(None));
        if state.loading || current {
            self.load_ranks(cx);
            return;
        }
        state.loading = true;
        state.error = None;
        let cached = self.data.cached_tier_list(position);
        cx.spawn(async move |this, cx| {
            // Primero lo guardado; después, la actualización.
            let cached = cached.await;
            let Ok(request) = this.update(cx, |view, cx| {
                if let Some(list) = cached {
                    view.lists.entry(key).or_default().list = Some(list);
                    cx.notify();
                }
                view.data.tier_list(position)
            }) else {
                return;
            };
            let result = request.await;
            this.update(cx, |view, cx| {
                let state = view.lists.entry(key).or_default();
                state.loading = false;
                match result {
                    Ok(list) => state.list = Some(list),
                    Err(error) => state.error = Some(format!("{error:#}").into()),
                }
                view.load_ranks(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Muestra lo guardado y después pide lo que falte o esté caducado.
    fn load_ranks(&mut self, cx: &mut Context<Self>) {
        self.task = None;
        self.progress = None;
        self.stale = false;
        cx.notify();
        let Some(rank) = self.filter else { return };
        let position = self.position;
        let list = self.lists.get(position.key()).and_then(|s| s.list.as_ref());
        let Some(list) = list else { return };
        let names: Vec<String> = list.value.iter().map(|e| e.champion.clone()).collect();
        let cached = self.data.cached_rank_stats(names.clone(), position, rank);
        self.task = Some(cx.spawn(async move |this, cx| {
            let cached = cached.await;
            let Ok(requests) = this.update(cx, |view, cx| {
                let mut fresh = HashSet::new();
                for (name, stats, is_fresh) in cached {
                    if is_fresh {
                        fresh.insert(name.clone());
                    } else {
                        view.stale = true;
                    }
                    view.stats.insert((position.key(), name, rank.key()), stats);
                }
                cx.notify();
                // Se lanzan todas; el núcleo limita cuántas van a la vez.
                names
                    .into_iter()
                    .filter(|name| !fresh.contains(name))
                    .map(|name| {
                        let request = view.data.rank_stats(&name, position, rank);
                        (name, request)
                    })
                    .collect::<Vec<_>>()
            }) else {
                return;
            };
            let total = requests.len();
            let mut failures = 0;
            for (done, (name, request)) in requests.into_iter().enumerate() {
                let result = request.await;
                let updated = this.update(cx, |view, cx| {
                    match result {
                        Ok(stats) => {
                            failures = 0;
                            let key = (position.key(), name, rank.key());
                            view.stats.insert(key, stats);
                        }
                        Err(_) => failures += 1,
                    }
                    view.progress = Some((done + 1, total));
                    cx.notify();
                });
                // Muchos fallos seguidos: se cancela el resto.
                if updated.is_err() || failures >= 8 {
                    break;
                }
            }
            this.update(cx, |view, cx| {
                view.progress = None;
                if failures == 0 {
                    view.stale = false;
                    if view.prefetched != Some(rank) {
                        view.prefetched = Some(rank);
                        view.data.prefetch_ranks(rank, position);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn row(&self, entry: &TierEntry) -> Row {
        let champion = entry.champion.clone();
        let Some(rank) = self.filter else {
            return Row {
                champion,
                rank: Some(entry.rank),
                tier: Some(entry.tier),
                win: Some(entry.win_rate),
                pick: Some(entry.pick_rate),
                ban: Some(entry.ban_rate),
                plays: Some(entry.plays),
            };
        };
        let key = (self.position.key(), champion.clone(), rank.key());
        let stats = self.stats.get(&key);
        Row {
            champion,
            rank: stats.and_then(|s| s.rank),
            tier: stats.and_then(|s| s.tier),
            win: stats.and_then(|s| s.win_rate),
            pick: stats.and_then(|s| s.pick_rate),
            ban: stats.and_then(|s| s.ban_rate),
            plays: stats.map(|s| s.plays),
        }
    }

    fn type_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        match key.key.as_str() {
            "backspace" => {
                self.search.pop();
            }
            "escape" => self.search.clear(),
            _ if !key.modifiers.control => {
                if let Some(text) = &key.key_char {
                    self.search.extend(text.chars().filter(|c| !c.is_control()));
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// Las que coinciden con la búsqueda, en el orden elegido.
    fn visible(&self, entries: &[TierEntry]) -> Vec<Row> {
        let search = self.search.to_lowercase();
        let mut list: Vec<Row> = entries
            .iter()
            .filter(|entry| entry.champion.to_lowercase().contains(&search))
            .map(|entry| self.row(entry))
            .collect();
        // Lo que aún no tiene dato queda al final.
        let high = |v: Option<f64>| std::cmp::Reverse((v.unwrap_or(-1.0) * 1e6) as i64);
        match self.sort {
            1 => list.sort_by(|a, b| a.champion.cmp(&b.champion)),
            3 => list.sort_by_key(|row| high(row.win)),
            4 => list.sort_by_key(|row| high(row.pick)),
            5 => list.sort_by_key(|row| high(row.ban)),
            6 => list.sort_by_key(|row| std::cmp::Reverse(row.plays)),
            _ => list.sort_by_key(|row| row.rank.unwrap_or(u32::MAX)),
        }
        list
    }

    fn entry(&self, row: Row, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let champion = row.champion;
        let picture = icon(&self.images, ImageRef::Champion(champion.clone()), 28., cx);
        let cell = |column: usize| div().w(px(COLUMNS[column].1));
        let text = |v: Option<f64>| v.map_or("—".to_string(), percent);
        div()
            .id(SharedString::from(champion.clone()))
            .flex()
            .items_center()
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(PANEL)))
            .child(
                cell(0)
                    .text_color(rgb(MUTED))
                    .child(row.rank.map_or("—".into(), |r| r.to_string())),
            )
            .child(
                cell(1)
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(picture)
                    .child(champion.clone()),
            )
            .child(cell(2).child(div().flex().children(row.tier.map(tier_badge))))
            .child(
                cell(3)
                    .when_some(row.win, |this, win| this.text_color(rgb(rate_color(win))))
                    .child(text(row.win)),
            )
            .child(cell(4).child(text(row.pick)))
            .child(cell(5).child(text(row.ban)))
            .child(cell(6).child(row.plays.map_or("—".into(), |p| p.to_string())))
            .on_click(cx.listener(move |view, _, _, cx| view.open(champion.clone(), cx)))
    }

    fn ranks(&self, cx: &mut Context<Self>) -> Div {
        let options = std::iter::once(None).chain(RankFilter::ALL.map(Some));
        let chips: Vec<_> = options
            .map(|filter| {
                let id = filter.map_or("general", RankFilter::key);
                let title = filter.map_or("General", rank_title);
                button(id, title, filter == self.filter).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.filter = filter;
                        view.data.save_rank(filter);
                        view.load_ranks(cx);
                    },
                ))
            })
            .collect();
        div().flex().flex_wrap().gap_1().text_xs().children(chips)
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.champion = None;
        cx.notify();
    }

    fn open(&mut self, champion: String, cx: &mut Context<Self>) {
        let data = self.data.clone();
        let images = self.images.clone();
        let position = self.position;
        let rank = self.filter.unwrap_or_default();
        self.champion =
            Some(cx.new(|cx| ChampionView::new(data, images, champion, position, rank, cx)));
        cx.notify();
    }

    fn selector(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let focused = self.focus.is_focused(window);
        let text = match (self.search.is_empty(), focused) {
            (true, false) => "Buscar campeón".to_string(),
            (_, true) => format!("{}|", self.search),
            _ => self.search.clone(),
        };
        let search = div()
            .id("search")
            .track_focus(&self.focus)
            .w(px(220.))
            .px_3()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(if focused { ACCENT } else { PANEL }))
            .text_color(rgb(if self.search.is_empty() {
                MUTED
            } else {
                0xe9e4d6
            }))
            .child(text)
            .on_click(cx.listener(|view, _, window, cx| {
                window.focus(&view.focus, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(Self::type_key));
        div()
            .flex()
            .gap_2()
            .children(Position::ALL.map(|position| {
                button(
                    position.key(),
                    position_name(position),
                    position == self.position,
                )
                .on_click(cx.listener(move |view, _, _, cx| view.select(position, cx)))
            }))
            .child(div().flex_1())
            .child(search)
    }

    fn header(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .px_3()
            .children(
                COLUMNS
                    .into_iter()
                    .enumerate()
                    .map(|(column, (title, width))| {
                        let color = if column == self.sort { ACCENT } else { MUTED };
                        // El nivel sigue el orden del puesto.
                        let sort = if column == 2 { 0 } else { column };
                        div()
                            .id(title)
                            .w(px(width))
                            .cursor_pointer()
                            .text_color(rgb(color))
                            .child(title)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.sort = sort;
                                cx.notify();
                            }))
                    }),
            )
    }
}

fn age(list: &TierList) -> String {
    let minutes = list
        .fetched_at
        .elapsed()
        .map_or(0, |age| age.as_secs() / 60);
    let when = match minutes {
        0 => "ahora mismo".to_string(),
        1..60 => format!("hace {minutes} min"),
        60..1440 => format!("hace {} h", minutes / 60),
        1440..2880 => "hace 1 día".to_string(),
        _ => format!("hace {} días", minutes / 1440),
    };
    match &list.patch {
        Some(patch) => format!("Parche {patch}, actualizado {when}"),
        None => format!("Actualizado {when}"),
    }
}

pub fn percent(value: f64) -> String {
    format!("{:.0} %", value * 100.0)
}

impl Render for TierListView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let key = self.position.key();
        let page = div().flex().flex_col().flex_1().min_h_0().gap_3().p_4();
        if let Some(champion) = &self.champion {
            return page
                // El botón lateral "atrás" del ratón también vuelve.
                .on_mouse_down(
                    MouseButton::Navigate(NavigationDirection::Back),
                    cx.listener(|view, _, _, cx| view.close(cx)),
                )
                .child(self.selector(window, cx))
                .child(
                    div().flex().child(
                        button("back", "‹  Atrás", true)
                            .on_click(cx.listener(|view, _, _, cx| view.close(cx))),
                    ),
                )
                .child(champion.clone());
        }
        let state = self.lists.get(key);
        let list = state.and_then(|state| state.list.as_ref());
        let mut status = list.map(age).unwrap_or_default();
        if state.is_some_and(|state| state.loading) {
            status.push_str(if list.is_some() {
                " (actualizando…)"
            } else {
                "Cargando…"
            });
        }
        let error = state.and_then(|state| state.error.as_ref()).map(|error| {
            div().text_color(rgb(ERROR)).child(format!(
                "No se pudo actualizar: {error}. Pulsa la línea para reintentar."
            ))
        });
        let rows: Vec<_> = list
            .map(|list| self.visible(&list.value))
            .unwrap_or_default()
            .into_iter()
            .map(|row| self.entry(row, cx))
            .collect();
        let empty = (rows.is_empty() && !self.search.is_empty()).then(|| {
            div()
                .p_3()
                .text_color(rgb(MUTED))
                .child("Ningún campeón de esta línea coincide. Pulsa Esc para borrar.")
        });

        page.child(self.selector(window, cx))
            .child(self.ranks(cx))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(match self.filter {
                        None => {
                            format!("{status}. Datos de OP.GG, sin indicar rango, región ni cola.")
                        }
                        Some(rank) => {
                            let progress = self.progress.map_or(String::new(), |(done, total)| {
                                format!(" Calculando: {done} de {total}.")
                            });
                            let old = if self.stale {
                                " Algunas cifras son de una descarga anterior."
                            } else {
                                ""
                            };
                            format!(
                                "{}, SoloQ. Datos de OP.GG.{progress}{old}",
                                rank_title(rank)
                            )
                        }
                    }),
            )
            .children(error)
            .child(self.header(cx))
            .child(
                div()
                    .id(key)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .children(empty),
            )
    }
}
