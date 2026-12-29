//! Overlay: la build habitual de tu campeón, en una ventana siempre encima.
//! Es una ventana normal de Windows; no lee ni toca el juego.

use std::rc::Rc;

use gpui::{
    App, Bounds, Context, Div, Entity, SharedString, Window, WindowBackgroundAppearance,
    WindowBounds, WindowControlArea, WindowKind, WindowOptions, div, point, prelude::*, px, rgb,
    rgba, size,
};
use lol_core::{
    champions::{AnalysisData, Position, RankFilter, Sample},
    data::DataService,
    images::ImageRef,
    queues::{self, QueueGroup},
};

use crate::images::{Images, icon};

struct Overlay {
    data: Rc<DataService>,
    images: Entity<Images>,
    /// Campeón (nombre en inglés), cola y línea de la partida detectada.
    champion: Option<(String, QueueGroup, Position)>,
    build: Option<AnalysisData>,
    status: SharedString,
    busy: bool,
}

pub fn open(data: Rc<DataService>, images: Entity<Images>, cx: &mut App) {
    // La principal ya cuenta como una: no se abren dos overlays.
    if cx.windows().len() > 1 {
        return;
    }
    let bounds = Bounds::new(point(px(20.), px(120.)), size(px(300.), px(440.)));
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            kind: WindowKind::PopUp,
            window_background: WindowBackgroundAppearance::Transparent,
            focus: false,
            is_movable: true,
            is_resizable: false,
            ..Default::default()
        },
        move |window, cx| {
            #[cfg(windows)]
            if let Err(error) = crate::noactivate::apply(window) {
                eprintln!("El overlay quitará el foco: {error:#}");
            }
            #[cfg(not(windows))]
            let _ = window;
            cx.new(|cx| {
                cx.observe(&images, |_, _, cx| cx.notify()).detach();
                let mut overlay = Overlay {
                    data,
                    images,
                    champion: None,
                    build: None,
                    status: SharedString::default(),
                    busy: false,
                };
                overlay.detect(cx);
                overlay
            })
        },
    )
    .detach_and_log_err(cx);
}

impl Overlay {
    /// Busca tu partida en curso y carga la build de tu campeón.
    fn detect(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.champion = None;
        self.build = None;
        self.status = "Buscando partida…".into();
        cx.notify();
        let account = self.data.saved_account();
        let stats = self.data.champion_stats();
        cx.spawn(async move |this, cx| {
            let found = async {
                let account = account.await;
                let request = this.update(cx, |view, _| {
                    account.map(|account| view.data.live_game(account))
                })?;
                let Some(request) = request else {
                    anyhow::bail!("configura antes tu cuenta en Mi perfil");
                };
                let Some(game) = request.await? else {
                    anyhow::bail!("No estás en partida.");
                };
                let Some(queue) = queues::find(game.queue_id) else {
                    anyhow::bail!("La partida no es SoloQ, Flex ni normal.");
                };
                let Some(me) = game.players.iter().find(|player| player.me) else {
                    anyhow::bail!("No apareces en la partida.");
                };
                let mut stats = stats.await?;
                let Some((position, entry)) = stats.remove(&me.champion_id) else {
                    anyhow::bail!("No hay datos de tu campeón.");
                };
                anyhow::Ok((entry.champion, queue.group, position))
            }
            .await;
            // Falla solo si se cerró el overlay.
            this.update(cx, |view, cx| {
                view.busy = false;
                match found {
                    Ok(champion) => {
                        view.champion = Some(champion);
                        view.load_build(cx);
                    }
                    Err(error) => view.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_build(&mut self, cx: &mut Context<Self>) {
        let Some((champion, queue, position)) = self.champion.clone() else {
            return;
        };
        self.build = None;
        self.status = "Cargando build…".into();
        cx.notify();
        let request = self
            .data
            .analysis(&champion, position, queue, RankFilter::default());
        cx.spawn(async move |this, cx| {
            let result = request.await;
            this.update(cx, |view, cx| {
                // Si ya se cambió de línea, esta respuesta no sirve.
                if view.champion.as_ref().map(|(_, _, p)| *p) != Some(position) {
                    return;
                }
                match result {
                    Ok(entry) => {
                        view.build = Some(entry.value);
                        view.status = SharedString::default();
                    }
                    Err(error) => view.status = format!("{error:#}").into(),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn next_position(&mut self, cx: &mut Context<Self>) {
        if let Some((_, _, position)) = &mut self.champion {
            let index = Position::ALL.iter().position(|p| p == position);
            *position = Position::ALL[index.map_or(0, |i| (i + 1) % Position::ALL.len())];
            self.load_build(cx);
        }
    }

    /// Un apartado: título con su muestra y una fila de iconos.
    fn row(&self, title: &str, sample: Sample, list: Vec<ImageRef>, cx: &mut Context<Self>) -> Div {
        let icons: Vec<_> = list
            .into_iter()
            .map(|image| icon(&self.images, image, 28., cx))
            .collect();
        div()
            .child(label(title, sample))
            .child(div().flex().gap_1().children(icons))
    }

    fn sections(&self, build: &AnalysisData, cx: &mut Context<Self>) -> Vec<Div> {
        let mut sections = Vec::new();
        if let Some(runes) = &build.runes {
            let ids = runes
                .primary_rune_ids
                .iter()
                .chain(&runes.secondary_rune_ids);
            let list = ids.map(|id| ImageRef::Rune(*id)).collect();
            sections.push(self.row("Runas", runes.sample, list, cx));
        }
        if let Some(spells) = &build.summoner_spells {
            let list = spells.ids.iter().map(|id| ImageRef::Spell(*id)).collect();
            sections.push(self.row("Hechizos", spells.sample, list, cx));
        }
        for (title, items) in [
            ("Iniciales", &build.starter_items),
            ("Botas", &build.boots),
            ("Principales", &build.core_items),
        ] {
            if let Some(items) = items {
                let list = items.ids.iter().map(|id| ImageRef::Item(*id)).collect();
                sections.push(self.row(title, items.sample, list, cx));
            }
        }
        if let Some(priority) = &build.skill_masteries {
            sections.push(
                div()
                    .child(label("Prioridad", priority.sample))
                    .child(priority.ids.join(" > ")),
            );
        }
        if let Some(order) = &build.skills {
            sections.push(
                div()
                    .child(label("Por nivel", order.sample))
                    .child(div().text_xs().child(order.order.join(" "))),
            );
        }
        sections
    }
}

fn label(title: &str, sample: Sample) -> Div {
    let warning = if sample.plays < 100 {
        " (poca muestra)"
    } else {
        ""
    };
    div()
        .text_xs()
        .text_color(rgb(0x8b90a0))
        .child(format!("{title} · {} partidas{warning}", sample.plays))
}

fn button(id: &'static str, title: String) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .px_2()
        .rounded_md()
        .bg(rgb(0x262a35))
        .cursor_pointer()
        .child(title)
}

impl Render for Overlay {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match &self.champion {
            Some((champion, queue, _)) => format!("{champion} · {queue:?}"),
            None => "Overlay".into(),
        };
        let position = self.champion.as_ref().map(|(_, queue, position)| {
            // Las normales usan los datos de SoloQ.
            let source = if *queue == QueueGroup::Normal {
                " (datos SoloQ)"
            } else {
                ""
            };
            button(
                "position",
                format!("Línea: {}{source}", crate::theme::position_name(*position)),
            )
            .on_click(cx.listener(|view, _, _, cx| view.next_position(cx)))
        });
        let sections = self.build.as_ref().map(|build| self.sections(build, cx));

        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            // Los dos últimos dígitos son la opacidad.
            .bg(rgba(0x14161cd0))
            .text_sm()
            .text_color(rgb(0xe6e8ee))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .window_control_area(WindowControlArea::Drag)
                            .child(title),
                    )
                    .child(
                        button("detect", "↻".into())
                            .on_click(cx.listener(|view, _, _, cx| view.detect(cx))),
                    )
                    .child(
                        button("close", "✕".into()).on_click(|_, window, _| window.remove_window()),
                    ),
            )
            .children(position)
            .child(div().text_color(rgb(0x8b90a0)).child(self.status.clone()))
            .children(sections.into_iter().flatten())
    }
}
