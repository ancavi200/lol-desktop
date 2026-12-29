//! Partida en curso de "mi" cuenta.

use std::{collections::HashMap, rc::Rc, time::SystemTime};

use gpui::{Context, Div, Entity, SharedString, Window, div, prelude::*, px, rgb};
use lol_core::{
    champions::{Position, TierEntry},
    data::{Champions, DataService},
    images::ImageRef,
    live::{LiveGame, LivePlayer},
    queues,
};

use crate::{
    images::{Images, icon},
    overlay,
    tier_list::{ACCENT, ERROR, MUTED, PANEL, percent},
};

pub struct LiveView {
    data: Rc<DataService>,
    images: Entity<Images>,
    game: Option<LiveGame>,
    champions: Champions,
    stats: HashMap<u32, (Position, TierEntry)>,
    status: SharedString,
    error: Option<SharedString>,
    busy: bool,
}

impl LiveView {
    pub fn new(data: Rc<DataService>, images: Entity<Images>, cx: &mut Context<Self>) -> Self {
        cx.observe(&images, |_, _, cx| cx.notify()).detach();
        Self {
            data,
            images,
            game: None,
            champions: Champions::default(),
            stats: HashMap::new(),
            status: SharedString::default(),
            error: None,
            busy: false,
        }
    }

    /// Consulta una vez: al abrir la pestaña o al pulsar el botón.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        self.status = "Buscando partida…".into();
        cx.notify();
        let account = self.data.saved_account();
        cx.spawn(async move |this, cx| {
            let account = account.await;
            let Ok(request) = this.update(cx, |view, _| {
                account.map(|account| view.data.live_game(account))
            }) else {
                return;
            };
            let result = match request {
                Some(request) => request.await,
                None => Err(anyhow::anyhow!("configura antes tu cuenta en Mi perfil")),
            };
            let Ok(extra) = this.update(cx, |view, cx| {
                view.busy = false;
                view.status = SharedString::default();
                view.game = None;
                match result {
                    Ok(None) => view.status = "No estás en partida.".into(),
                    Ok(Some(game)) if queues::find(game.queue_id).is_none() => {
                        view.status = "La partida no es SoloQ, Flex ni normal.".into();
                    }
                    Ok(Some(game)) => view.game = Some(game),
                    Err(error) => view.error = Some(format!("{error:#}").into()),
                }
                cx.notify();
                let found = view.game.is_some();
                found.then(|| (view.data.champions(), view.data.champion_stats()))
            }) else {
                return;
            };
            let Some((champions, stats)) = extra else {
                return;
            };
            let champions = champions.await;
            let stats = stats.await;
            this.update(cx, |view, cx| {
                if let Ok(champions) = champions {
                    view.champions = champions;
                }
                match stats {
                    Ok(stats) => view.stats = stats,
                    Err(error) => view.error = Some(format!("{error:#}").into()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn player(&self, player: &LivePlayer, cx: &mut Context<Self>) -> Div {
        let mut pictures = vec![icon(
            &self.images,
            ImageRef::ChampionNumber(player.champion_id),
            32.,
            cx,
        )];
        for spell in player.spells {
            pictures.push(icon(&self.images, ImageRef::Spell(spell), 20., cx));
        }
        for rune in [player.keystone, player.secondary_tree]
            .into_iter()
            .flatten()
        {
            pictures.push(icon(&self.images, ImageRef::Rune(rune), 20., cx));
        }
        let name = self
            .champions
            .by_number
            .get(&player.champion_id)
            .map_or("…", String::as_str);
        let stats = self
            .stats
            .get(&player.champion_id)
            .map(|(position, entry)| {
                format!(
                    "{}: nivel {} · {} victorias · {} bloqueo · {} partidas",
                    crate::theme::position_name(*position),
                    entry.tier,
                    percent(entry.win_rate),
                    percent(entry.ban_rate),
                    entry.plays
                )
            });
        let mine = if player.me { " (tú)" } else { "" };
        div()
            .flex()
            .items_center()
            .gap_2()
            .py_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .w(px(140.))
                    .children(pictures),
            )
            .child(
                div()
                    .w(px(180.))
                    .when(player.me, |this| this.text_color(rgb(ACCENT)))
                    .child(format!("{name}{mine}")),
            )
            .children(stats.map(|text| div().text_color(rgb(MUTED)).child(text)))
    }
}

impl Render for LiveView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut content = div().id("live").flex_1().min_h_0().overflow_y_scroll();
        if let Some(game) = self.game.clone() {
            let queue = queues::find(game.queue_id).map_or("", |queue| queue.name);
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as i64);
            let time = match game.started_at {
                0 => "cargando".to_string(),
                start => format!("minuto {} al consultar", (now - start).max(0) / 60_000),
            };
            content = content.child(div().child(format!("{queue} · {time}")));
            for (team, title) in [(100, "Equipo azul"), (200, "Equipo rojo")] {
                let rows: Vec<_> = game
                    .players
                    .iter()
                    .filter(|player| player.team == team)
                    .map(|player| self.player(player, cx))
                    .collect();
                content = content
                    .child(div().pt_3().text_color(rgb(MUTED)).child(title))
                    .children(rows);
            }
            content = content.child(div().pt_3().text_xs().text_color(rgb(MUTED)).child(
                "Cifras generales de cada campeón en su línea más habitual (OP.GG), \
                 no del jugador ni de su línea en esta partida.",
            ));
        }
        let button = div()
            .id("check")
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .bg(rgb(ACCENT))
            .child("Comprobar")
            .on_click(cx.listener(|view, _, _, cx| view.load(cx)));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .p_4()
            .child(
                div().flex().gap_2().child(button).child(
                    div()
                        .id("overlay")
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(rgb(PANEL))
                        .child("Abrir overlay")
                        .on_click(cx.listener(|view, _, _, cx| {
                            overlay::open(view.data.clone(), view.images.clone(), cx);
                        })),
                ),
            )
            .child(div().text_color(rgb(MUTED)).child(self.status.clone()))
            .children(
                self.error
                    .clone()
                    .map(|error| div().text_color(rgb(ERROR)).child(error)),
            )
            .child(content)
    }
}
