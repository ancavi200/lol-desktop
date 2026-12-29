//! Barra lateral y navegación entre apartados.

use std::rc::Rc;

use gpui::{Context, Entity, Window, div, prelude::*, px, rgb};
use lol_core::data::DataService;

use crate::{
    APP_NAME,
    images::Images,
    ladder::{LadderView, OpenPlayer},
    live::LiveView,
    profile::ProfileView,
    theme::{ACCENT, BACKGROUND, GOLD, MUTED, PANEL, SURFACE, TEXT},
    tier_list::TierListView,
};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Champions,
    Profile,
    Search,
    Ladder,
    Live,
}

pub struct RootView {
    champions: Entity<TierListView>,
    profile: Entity<ProfileView>,
    search: Entity<ProfileView>,
    ladder: Entity<LadderView>,
    live: Entity<LiveView>,
    tab: Tab,
}

impl RootView {
    pub fn new(data: DataService, cx: &mut Context<Self>) -> Self {
        let data = Rc::new(data);
        let images = cx.new(|_| Images::new(data.clone()));
        let champions = cx.new(|cx| TierListView::new(data.clone(), images.clone(), cx));
        let profile = cx.new(|cx| ProfileView::new(true, data.clone(), images.clone(), cx));
        let search = cx.new(|cx| ProfileView::new(false, data.clone(), images.clone(), cx));
        let ladder = cx.new(|_| LadderView::new(data.clone()));
        let live = cx.new(|cx| LiveView::new(data, images, cx));
        // Al pulsar un jugador de la clasificación se abre su perfil.
        cx.subscribe(&ladder, |view, _, player: &OpenPlayer, cx| {
            view.tab = Tab::Search;
            let OpenPlayer { riot_id, platform } = player.clone();
            view.search
                .update(cx, |search, cx| search.search(riot_id, platform, cx));
            cx.notify();
        })
        .detach();
        Self {
            champions,
            profile,
            search,
            ladder,
            live,
            tab: Tab::Champions,
        }
    }

    fn open(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        match tab {
            Tab::Ladder => self.ladder.update(cx, |ladder, cx| ladder.load(cx)),
            Tab::Live => self.live.update(cx, |live, cx| live.load(cx)),
            _ => {}
        }
        cx.notify();
    }
}

impl Render for RootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = [
            ("Campeones", Tab::Champions),
            ("Mi perfil", Tab::Profile),
            ("Buscar jugador", Tab::Search),
            ("En partida", Tab::Live),
            ("Clasificación", Tab::Ladder),
        ]
        .map(|(title, tab)| {
            let active = tab == self.tab;
            div()
                .id(title)
                .px_3()
                .py_2()
                .rounded_md()
                .border_l_2()
                .border_color(rgb(if active { GOLD } else { SURFACE }))
                .when(active, |this| this.bg(rgb(PANEL)))
                .text_color(rgb(if active { TEXT } else { MUTED }))
                .cursor_pointer()
                .hover(|style| style.bg(rgb(PANEL)))
                .child(title)
                .on_click(cx.listener(move |view, _, _, cx| view.open(tab, cx)))
        });
        let sidebar = div()
            .flex_none()
            .w(px(180.))
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .bg(rgb(SURFACE))
            .child(
                div()
                    .pb_3()
                    .text_xl()
                    .text_color(rgb(ACCENT))
                    .child(APP_NAME),
            )
            .children(tabs)
            .child(div().flex_1())
            // Aviso legal que exige la política de Riot.
            .child(div().text_xs().text_color(rgb(MUTED)).child(format!(
                "{APP_NAME} is not endorsed by Riot Games and does not reflect the views or \
                 opinions of Riot Games or anyone officially involved in producing or managing \
                 Riot Games properties. Riot Games and all associated properties are trademarks \
                 or registered trademarks of Riot Games, Inc."
            )));
        let page = div().flex().flex_col().flex_1().min_w_0().min_h_0();

        div()
            .size_full()
            .flex()
            .bg(rgb(BACKGROUND))
            .text_color(rgb(TEXT))
            .child(sidebar)
            .child(match self.tab {
                Tab::Champions => page.child(self.champions.clone()),
                Tab::Profile => page.child(self.profile.clone()),
                Tab::Search => page.child(self.search.clone()),
                Tab::Ladder => page.child(self.ladder.clone()),
                Tab::Live => page.child(self.live.clone()),
            })
    }
}
