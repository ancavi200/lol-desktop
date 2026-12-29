//! Clasificación de Challenger, Grandmaster y Master.

use std::{collections::HashMap, rc::Rc};

use gpui::{Context, Div, EventEmitter, SharedString, Task, Window, div, prelude::*, px, rgb};
use lol_core::{
    data::DataService,
    ladder::{Apex, LadderEntry},
    queues::QueueGroup,
};

use crate::{
    profile::PLATFORMS,
    theme::button,
    tier_list::{ERROR, MUTED, PANEL, percent},
};

const PAGE: usize = 50;

#[derive(Clone)]
pub struct OpenPlayer {
    pub riot_id: String,
    pub platform: &'static str,
}

pub struct LadderView {
    data: Rc<DataService>,
    platform: &'static str,
    apex: Apex,
    queue: QueueGroup,
    start: usize,
    entries: Vec<LadderEntry>,
    names: HashMap<String, String>,
    status: SharedString,
    error: Option<SharedString>,
    /// Al sustituirla se cancela la carga anterior.
    task: Option<Task<()>>,
}

impl EventEmitter<OpenPlayer> for LadderView {}

impl LadderView {
    pub fn new(data: Rc<DataService>) -> Self {
        Self {
            data,
            platform: "euw1",
            apex: Apex::Challenger,
            queue: QueueGroup::SoloQ,
            start: 0,
            entries: Vec::new(),
            names: HashMap::new(),
            status: SharedString::default(),
            error: None,
            task: None,
        }
    }

    /// Carga la lista y después los nombres de la página visible, uno a uno.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.status = "Cargando…".into();
        self.error = None;
        cx.notify();
        let request = self.data.ladder(self.platform, self.apex, self.queue);
        self.task = Some(cx.spawn(async move |this, cx| {
            let result = request.await;
            let Ok(visible) = this.update(cx, |view, cx| {
                match result {
                    Ok(entry) => view.entries = entry.value,
                    Err(error) => view.error = Some(format!("{error:#}").into()),
                }
                view.status = SharedString::default();
                cx.notify();
                view.entries
                    .iter()
                    .skip(view.start)
                    .take(PAGE)
                    .map(|entry| entry.puuid.clone())
                    .collect::<Vec<_>>()
            }) else {
                return;
            };
            for puuid in visible {
                let Ok(request) = this.update(cx, |view, _| {
                    let missing = !view.names.contains_key(&puuid);
                    missing.then(|| view.data.riot_id(view.platform, &puuid))
                }) else {
                    return;
                };
                let Some(request) = request else { continue };
                let name = request.await;
                let stop = this.update(cx, |view, cx| {
                    let failed = name.is_err();
                    match name {
                        Ok(name) => {
                            view.names.insert(puuid, name);
                        }
                        Err(error) => view.error = Some(format!("{error:#}").into()),
                    }
                    cx.notify();
                    failed
                });
                if stop.unwrap_or(true) {
                    return;
                }
            }
        }));
    }

    /// Cambia un filtro y vuelve al principio de la lista.
    fn change(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Self)) {
        edit(self);
        self.start = 0;
        self.entries.clear();
        self.load(cx);
    }

    fn filters(&self, cx: &mut Context<Self>) -> Div {
        let apex = [
            ("Aspirante", Apex::Challenger),
            ("Gran Maestro", Apex::Grandmaster),
            ("Maestro", Apex::Master),
        ]
        .map(|(title, apex)| {
            button(title, title, apex == self.apex).on_click(cx.listener(move |view, _, _, cx| {
                view.change(cx, |view| view.apex = apex);
            }))
        });
        let queues =
            [("SoloQ", QueueGroup::SoloQ), ("Flex", QueueGroup::Flex)].map(|(title, queue)| {
                button(title, title, queue == self.queue).on_click(
                    cx.listener(move |view, _, _, cx| view.change(cx, |view| view.queue = queue)),
                )
            });
        let server =
            button("server", self.platform, false).on_click(cx.listener(|view, _, _, cx| {
                view.change(cx, |view| {
                    let next = PLATFORMS.iter().position(|p| *p == view.platform);
                    view.platform = PLATFORMS[next.map_or(0, |i| (i + 1) % PLATFORMS.len())];
                });
            }));
        div()
            .flex()
            .gap_2()
            .children(apex)
            .child(div().w(px(16.)))
            .children(queues)
            .child(div().w(px(16.)))
            .child(server)
    }
}

fn line(cells: [String; 5]) -> Div {
    let widths = [60., 300., 100., 120., 100.];
    div().flex().py_1().children(
        cells
            .into_iter()
            .zip(widths)
            .map(|(cell, width)| div().w(px(width)).child(cell)),
    )
}

impl Render for LadderView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut rows = Vec::new();
        for (index, entry) in self.entries.iter().enumerate().skip(self.start).take(PAGE) {
            let name = self.names.get(&entry.puuid).cloned();
            let games = entry.wins + entry.losses;
            let row = line([
                (index + 1).to_string(),
                name.clone().unwrap_or_else(|| "…".into()),
                entry.lp.to_string(),
                percent(f64::from(entry.wins) / f64::from(games.max(1))),
                games.to_string(),
            ])
            .id(index)
            .cursor_pointer()
            .hover(|style| style.bg(rgb(PANEL)))
            .on_click(cx.listener(move |view, _, _, cx| {
                if let Some(riot_id) = name.clone() {
                    cx.emit(OpenPlayer {
                        riot_id,
                        platform: view.platform,
                    });
                }
            }));
            rows.push(row);
        }
        let header = ["#", "Jugador", "LP", "Victorias", "Partidas"].map(String::from);
        let pages = div()
            .flex()
            .gap_2()
            .child(
                button("previous", "← Anteriores", false).on_click(cx.listener(
                    |view, _, _, cx| {
                        view.start = view.start.saturating_sub(PAGE);
                        view.load(cx);
                    },
                )),
            )
            .child(button("next", "Siguientes →", false).on_click(cx.listener(
                |view, _, _, cx| {
                    if view.start + PAGE < view.entries.len() {
                        view.start += PAGE;
                        view.load(cx);
                    }
                },
            )));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .p_4()
            .child(self.filters(cx))
            .child(div().text_color(rgb(MUTED)).child(self.status.clone()))
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(rgb(ERROR)).child(error)),
            )
            .child(line(header).text_color(rgb(MUTED)))
            .child(
                // Un id por página: cada una empieza arriba.
                div()
                    .id(("ladder", self.start))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(pages)
    }
}
