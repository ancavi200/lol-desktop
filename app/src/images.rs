//! Imágenes ya pedidas; las comparten todas las pantallas.

use std::{collections::HashMap, path::PathBuf, rc::Rc};

use gpui::{App, Div, Entity, div, img, prelude::*, px, rgb};
use lol_core::{data::DataService, images::ImageRef};

use crate::tier_list::PANEL;

pub struct Images {
    data: Rc<DataService>,
    /// `None` mientras se descarga o si falló: no se reintenta en la sesión.
    paths: HashMap<ImageRef, Option<PathBuf>>,
}

impl Images {
    pub fn new(data: Rc<DataService>) -> Self {
        Self {
            data,
            paths: HashMap::new(),
        }
    }
}

/// Un cuadro de lado `size` con la imagen; vacío hasta que llegue.
pub fn icon(images: &Entity<Images>, image: ImageRef, size: f32, cx: &mut App) -> Div {
    let path = images.update(cx, |images, cx| {
        if let Some(path) = images.paths.get(&image) {
            return path.clone();
        }
        images.paths.insert(image.clone(), None);
        let request = images.data.image(image.clone());
        cx.spawn(async move |this, cx| match request.await {
            Ok(path) => {
                this.update(cx, |images, cx| {
                    images.paths.insert(image, Some(path));
                    cx.notify();
                })
                .ok();
            }
            Err(error) => eprintln!("Sin imagen: {error:#}"),
        })
        .detach();
        None
    });
    let frame = div().flex_none().w(px(size)).h(px(size)).bg(rgb(PANEL));
    frame.children(path.map(|path| img(path).w(px(size)).h(px(size))))
}
