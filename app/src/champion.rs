//! Ficha de un campeón: cabecera con la build,
//! objetos tardíos, runas, enfrentamientos y sinergias.

use std::{collections::HashMap, rc::Rc};

use gpui::{Context, Div, Entity, SharedString, Window, div, prelude::*, px, relative, rgb};
use lol_core::{
    champions::{AnalysisData, Build, Matchup, Position, RankFilter, Runes, Sample, Synergies},
    data::{Analysis, DataService, RuneTree, stats_queue},
    images::ImageRef,
    queues::QueueGroup,
    runes::RuneVariant,
};

use crate::{
    images::{Images, icon},
    theme::{
        ACCENT, ERROR, GOLD, MUTED, PANEL, WIN, button, card, position_name, rank_title,
        rate_color, tier_badge,
    },
    tier_list::percent,
};

/// Por debajo de esto se avisa de que el dato es poco fiable.
const SMALL_SAMPLE: u32 = 100;

#[derive(Default)]
struct State {
    analysis: Option<Analysis>,
    loading: bool,
    error: Option<SharedString>,
}

pub struct ChampionView {
    data: Rc<DataService>,
    images: Entity<Images>,
    champion: String,
    position: Position,
    queue: QueueGroup,
    rank: RankFilter,
    /// Una entrada por línea y cola con datos propios.
    states: HashMap<String, State>,
    trees: Vec<RuneTree>,
    /// Páginas distintas por línea y cola, y la que se está viendo.
    variants: HashMap<String, Vec<RuneVariant>>,
    variant: usize,
}

impl ChampionView {
    pub fn new(
        data: Rc<DataService>,
        images: Entity<Images>,
        champion: String,
        position: Position,
        rank: RankFilter,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        let trees = data.rune_trees();
        cx.spawn(async move |this, cx| {
            // Sin árboles se muestran solo las runas elegidas.
            if let Ok(trees) = trees.await {
                this.update(cx, |view, cx| {
                    view.trees = trees;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        let mut view = Self {
            data,
            images,
            champion,
            position,
            queue: QueueGroup::SoloQ,
            rank,
            states: HashMap::new(),
            trees: Vec::new(),
            variants: HashMap::new(),
            variant: 0,
        };
        view.load(cx);
        view
    }

    fn key(&self) -> String {
        format!(
            "{}/{:?}/{:?}",
            self.position.key(),
            stats_queue(self.queue),
            self.rank
        )
    }

    fn variants_key(&self) -> String {
        format!("{}/{:?}", self.position.key(), stats_queue(self.queue))
    }

    fn load_variants(&mut self, cx: &mut Context<Self>) {
        let key = self.variants_key();
        self.variant = 0;
        if self.variants.contains_key(&key) {
            return;
        }
        let request = self
            .data
            .rune_variants(&self.champion, self.position, self.queue);
        cx.spawn(async move |this, cx| {
            // Si falla, queda la página del rango elegido.
            if let Ok(list) = request.await {
                this.update(cx, |view, cx| {
                    view.variants.insert(key, list);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.load_variants(cx);
        let (key, position, queue, rank) = (self.key(), self.position, self.queue, self.rank);
        let state = self.states.entry(key.clone()).or_default();
        if state.loading || (state.error.is_none() && state.analysis.is_some()) {
            return;
        }
        state.loading = true;
        state.error = None;
        let cached = self
            .data
            .cached_analysis(&self.champion, position, queue, rank);
        cx.spawn(async move |this, cx| {
            let cached = cached.await;
            let Ok(request) = this.update(cx, |view, cx| {
                if cached.is_some() {
                    view.states.entry(key.clone()).or_default().analysis = cached;
                    cx.notify();
                }
                view.data.analysis(&view.champion, position, queue, rank)
            }) else {
                return;
            };
            let result = request.await;
            this.update(cx, |view, cx| {
                let state = view.states.entry(key).or_default();
                state.loading = false;
                match result {
                    Ok(analysis) => state.analysis = Some(analysis),
                    Err(error) => state.error = Some(format!("{error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Cola, rango y las otras líneas en las que se juega este campeón.
    fn filters(&self, data: Option<&AnalysisData>, cx: &mut Context<Self>) -> Div {
        let label = |text: &'static str| div().w(px(60.)).text_color(rgb(MUTED)).child(text);
        let row = || div().flex().flex_wrap().items_center().gap_1();
        let queues = [
            ("SoloQ", QueueGroup::SoloQ),
            ("Flex", QueueGroup::Flex),
            ("Normales", QueueGroup::Normal),
        ]
        .map(|(title, queue)| {
            button(title, title, queue == self.queue).on_click(cx.listener(
                move |view, _, _, cx| {
                    view.queue = queue;
                    view.load(cx);
                },
            ))
        });
        let lines: Vec<_> = Position::ALL
            .into_iter()
            .filter_map(|position| {
                let share = data.and_then(|data| {
                    let mut found = data.summary.positions.iter();
                    found.find(|share| share.name.eq_ignore_ascii_case(position.key()))
                });
                // La actual siempre; las demás, solo si hay reparto.
                if position != self.position && share.is_none() {
                    return None;
                }
                let share = share.map(|share| format!(" {}", percent(share.stats.role_rate)));
                let title = format!("{}{}", position_name(position), share.unwrap_or_default());
                let id = SharedString::from(format!("own-{}", position.key()));
                Some(
                    button(id, title, position == self.position).on_click(cx.listener(
                        move |view, _, _, cx| {
                            view.position = position;
                            view.load(cx);
                        },
                    )),
                )
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(row().child(label("Cola")).children(queues))
            .child(row().child(label("Juega")).children(lines))
    }

    fn icons(&self, list: Vec<ImageRef>, size: f32, cx: &mut Context<Self>) -> Div {
        let icons: Vec<_> = list
            .into_iter()
            .map(|image| icon(&self.images, image, size, cx))
            .collect();
        div().flex().gap_1().children(icons)
    }

    /// Un grupo de la cabecera: título, iconos y muestra.
    fn group(&self, title: &'static str, build: &Build, cx: &mut Context<Self>) -> Div {
        let list = build.ids.iter().map(|id| ImageRef::Item(*id)).collect();
        labelled(title, self.icons(list, 34., cx), build.sample)
    }

    fn header(&self, data: &AnalysisData, cx: &mut Context<Self>) -> Div {
        let stats = &data.summary.average_stats;
        let portrait = ImageRef::Champion(self.champion.clone());
        let left = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .w(px(150.))
            .child(icon(&self.images, portrait, 110., cx))
            .child(div().text_xl().child(self.champion.clone()))
            .child(tier_badge(stats.tier))
            .child(bar("Victorias", stats.win_rate, rate_color(stats.win_rate)))
            .child(bar("Elección", stats.pick_rate, ACCENT))
            .child(bar("Bloqueo", stats.ban_rate, ERROR))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(games(stats.plays)),
            );

        let mut top = div().flex().flex_wrap().gap_4();
        if let Some(spells) = &data.summoner_spells {
            let list = spells.ids.iter().map(|id| ImageRef::Spell(*id)).collect();
            top = top.child(labelled(
                "Hechizos",
                self.icons(list, 34., cx),
                spells.sample,
            ));
        }
        if let Some(priority) = &data.skill_masteries {
            let order = div().flex().items_center().gap_2().children(
                priority.ids.iter().enumerate().flat_map(|(i, key)| {
                    let arrow = (i > 0).then(|| div().text_color(rgb(MUTED)).child("›"));
                    arrow.into_iter().chain([skill(key, 34.)])
                }),
            );
            top = top.child(labelled("Prioridad de habilidades", order, priority.sample));
        }
        let levels = data.skills.as_ref().map(|skills| {
            let boxes = skills.order.iter().enumerate().map(|(level, key)| {
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(skill(key, 28.))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child((level + 1).to_string()),
                    )
            });
            labelled(
                "Orden por nivel",
                div().flex().gap_1().children(boxes),
                skills.sample,
            )
        });
        let mut items = div().flex().flex_wrap().gap_4();
        for (title, build) in [
            ("Objetos iniciales", &data.starter_items),
            ("Botas", &data.boots),
            ("Objetos principales", &data.core_items),
        ] {
            if let Some(build) = build {
                items = items.child(self.group(title, build, cx));
            }
        }
        let right = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_3()
            .child(top)
            .children(levels)
            .child(items);
        div()
            .flex()
            .gap_4()
            .p_3()
            .mb_3()
            .rounded_lg()
            .bg(rgb(crate::theme::SURFACE))
            .child(left)
            .child(right)
    }

    /// Opciones para el 4.º, 5.º y 6.º objeto.
    fn late_items(&self, data: &AnalysisData, cx: &mut Context<Self>) -> Div {
        let columns = [
            ("Objeto 4", &data.fourth_items),
            ("Objeto 5", &data.fifth_items),
            ("Objeto 6", &data.sixth_items),
        ]
        .map(|(title, options)| {
            let mut column = card(title).flex_1().gap_1();
            for build in options.iter().take(5) {
                let list = build.ids.iter().map(|id| ImageRef::Item(*id)).collect();
                let win = win_rate(build.sample);
                column = column.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.icons(list, 30., cx))
                        .child(
                            div()
                                .text_xs()
                                .child(
                                    div()
                                        .text_color(rgb(rate_color(win)))
                                        .child(format!("{} victorias", percent(win))),
                                )
                                .child(
                                    div()
                                        .text_color(rgb(MUTED))
                                        .child(games(build.sample.plays)),
                                ),
                        ),
                );
            }
            if options.is_empty() {
                column = column.child(div().text_color(rgb(MUTED)).child("Sin datos"));
            }
            column
        });
        div().flex().gap_3().children(columns)
    }

    /// Los mejores compañeros de cada línea.
    fn synergies(&self, synergies: &Synergies, cx: &mut Context<Self>) -> Div {
        let mut columns = Vec::new();
        for (position, list) in synergies.by_position() {
            if list.is_empty() {
                continue;
            }
            let mut column = div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_color(rgb(MUTED)).child(position_name(position)));
            for mate in list {
                let face = ImageRef::ChampionNumber(mate.champion_id);
                column = column.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(icon(&self.images, face, 36., cx))
                        .child(
                            div()
                                .text_xs()
                                .child(div().child(mate.champion_name.clone()))
                                .child(
                                    div()
                                        .text_color(rgb(rate_color(mate.win_rate)))
                                        .child(format!("{} victorias", percent(mate.win_rate))),
                                )
                                .child(div().text_color(rgb(MUTED)).child(games(mate.plays))),
                        ),
                );
            }
            columns.push(column.flex_1());
        }
        let empty = columns
            .is_empty()
            .then(|| div().text_color(rgb(MUTED)).child("Sin datos"));
        card("Sinergias")
            .child(div().flex().flex_wrap().gap_3().children(columns))
            .children(empty)
    }

    /// La página entera de cada árbol, con lo elegido resaltado.
    fn runes(&self, current: &Runes, cx: &mut Context<Self>) -> Div {
        let variants = self.variants.get(&self.variants_key());
        let chosen = variants.and_then(|list| list.get(self.variant));
        let runes = chosen.map_or(current, |variant| &variant.runes);
        let tabs: Vec<_> = variants
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(index, variant)| {
                let first = variant.runes.primary_rune_names.first();
                let title = format!(
                    "{}. {} · {}",
                    index + 1,
                    first.map_or("Runas", String::as_str),
                    percent(win_rate(variant.runes.sample))
                );
                let id = SharedString::from(format!("runes-{index}"));
                button(id, title, index == self.variant).on_click(cx.listener(
                    move |view, _, _, cx| {
                        view.variant = index;
                        cx.notify();
                    },
                ))
            })
            .collect();
        let note = match chosen {
            Some(variant) => {
                let ranks: Vec<_> = variant.ranks.iter().map(|r| rank_title(*r)).collect();
                format!(
                    "Favorita en: {}. {} victorias, {}.",
                    ranks.join(", "),
                    percent(win_rate(variant.runes.sample)),
                    games(variant.runes.sample.plays)
                )
            }
            None => "Comparando las páginas de otros rangos…".to_string(),
        };
        let pages = [
            (&runes.primary_page_name, &runes.primary_rune_ids, true),
            (&runes.secondary_page_name, &runes.secondary_rune_ids, false),
        ]
        .map(|(name, chosen, primary)| {
            let mut page = div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().child(name.clone()));
            let tree = self
                .trees
                .iter()
                .find(|tree| tree.slots.iter().flatten().any(|id| chosen.contains(id)));
            // El árbol secundario no usa la fila de runas principales.
            let rows: Vec<Vec<u32>> = match tree {
                Some(tree) => tree
                    .slots
                    .iter()
                    .skip(usize::from(!primary))
                    .cloned()
                    .collect(),
                None => vec![chosen.clone()],
            };
            for row in rows {
                let cells: Vec<_> = row
                    .into_iter()
                    .map(|id| {
                        let selected = chosen.contains(&id);
                        div()
                            .rounded_full()
                            .border_2()
                            .border_color(rgb(if selected { GOLD } else { PANEL }))
                            .when(!selected, |this| this.opacity(0.3))
                            .child(icon(&self.images, ImageRef::Rune(id), 30., cx))
                    })
                    .collect();
                page = page.child(div().flex().justify_center().gap_2().children(cells));
            }
            page
        });
        card("Runas")
            .child(div().flex().gap_2().pb_2().children(tabs))
            .child(div().flex().justify_center().gap_8().children(pages))
            .child(div().pt_2().text_xs().text_color(rgb(MUTED)).child(note))
            .child(div().text_xs().text_color(rgb(MUTED)).child(
                "OP.GG solo da la página favorita de cada rango: se ordenan las \
                 distintas por partidas.",
            ))
    }

    /// Una tarjeta por rival.
    fn matchups(&self, title: &'static str, list: &[Matchup], cx: &mut Context<Self>) -> Div {
        let tiles: Vec<_> = list
            .iter()
            .map(|matchup| {
                let face = ImageRef::ChampionNumber(matchup.champion_id);
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .w(px(110.))
                    .p_2()
                    .rounded_md()
                    .bg(rgb(PANEL))
                    .child(icon(&self.images, face, 44., cx))
                    .child(div().text_xs().child(matchup.champion_name.clone()))
                    .child(
                        div()
                            .text_color(rgb(rate_color(matchup.win_rate)))
                            .child(percent(matchup.win_rate)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(games(matchup.plays)),
                    )
            })
            .collect();
        let empty = list.is_empty().then(|| {
            div()
                .text_color(rgb(MUTED))
                .child("Sin muestra suficiente con este filtro")
        });
        card(title)
            .flex_1()
            .child(div().flex().flex_wrap().gap_2().children(tiles))
            .children(empty)
    }
}

fn games(plays: u32) -> String {
    let warning = if plays < SMALL_SAMPLE {
        " (poca muestra)"
    } else {
        ""
    };
    format!("{plays} partidas{warning}")
}

fn win_rate(sample: Sample) -> f64 {
    f64::from(sample.wins) / f64::from(sample.plays.max(1))
}

fn summary(sample: Sample) -> Div {
    div().text_xs().text_color(rgb(MUTED)).child(format!(
        "{} victorias, {} elección, {}",
        percent(win_rate(sample)),
        percent(sample.pick_rate),
        games(sample.plays)
    ))
}

fn labelled(title: &'static str, content: Div, sample: Sample) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_color(rgb(MUTED)).child(title))
        .child(content)
        .child(summary(sample))
}

/// Cuadro con la letra de la habilidad, cada una de un color.
fn skill(key: &str, size: f32) -> Div {
    let color = match key {
        "Q" => ACCENT,
        "W" => WIN,
        "E" => GOLD,
        _ => ERROR,
    };
    div()
        .w(px(size))
        .h(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .bg(rgb(PANEL))
        .text_color(rgb(color))
        .child(key.to_string())
}

fn bar(title: &'static str, rate: f64, color: u32) -> Div {
    div()
        .w_full()
        .text_xs()
        .child(
            div()
                .flex()
                .justify_between()
                .child(title)
                .child(percent(rate)),
        )
        .child(
            div()
                .h(px(5.))
                .w_full()
                .rounded_full()
                .bg(rgb(PANEL))
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(rgb(color))
                        .w(relative(rate.clamp(0.0, 1.0) as f32)),
                ),
        )
}

impl Render for ChampionView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let key = self.key();
        let state = self.states.get(&key);
        let analysis = state.and_then(|state| state.analysis.as_ref());
        let data = analysis.map(|analysis| analysis.value.clone());
        let mut status = format!("Rango: {}. ", rank_title(self.rank));
        if self.queue == QueueGroup::Normal {
            status.push_str("No hay datos de normales: se muestran los de SoloQ. ");
        }
        if let Some(patch) = analysis.and_then(|analysis| analysis.patch.as_ref()) {
            status.push_str(&format!("Parche {patch}. "));
        }
        if state.is_some_and(|state| state.loading) {
            status.push_str("Cargando…");
        }
        let error = state.and_then(|state| state.error.as_ref()).map(|error| {
            div().text_color(rgb(ERROR)).child(format!(
                "No se pudo actualizar: {error}. Pulsa la línea para reintentar."
            ))
        });
        let mut content = div()
            .id(SharedString::from(key))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll();
        if let Some(data) = &data {
            content = content
                .child(self.header(data, cx))
                .child(self.late_items(data, cx));
            if let Some(runes) = &data.runes {
                content = content.child(self.runes(runes, cx));
            }
            content = content.child(
                div()
                    .flex()
                    .gap_3()
                    .child(self.matchups("Fuerte contra", &data.strong_counters, cx))
                    .child(self.matchups("Débil contra", &data.weak_counters, cx)),
            );
            content = content.child(self.synergies(&data.synergies, cx));
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(self.filters(data.as_ref(), cx))
            .child(div().text_xs().text_color(rgb(MUTED)).child(status))
            .children(error)
            .child(content)
    }
}
