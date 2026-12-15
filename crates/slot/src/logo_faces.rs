//! Textures for spam's boot logo preview, made when the logo on screen changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::{quick_value_face, UndoFace};

use crate::app::{App, LogoFaces};
use crate::bootlogo::Bmp;
use crate::spam_menu::{LogoView, LOGO_IN_USE, LOGO_LEGEND};

#[derive(Default)]
pub struct LogoSync {
    image: Option<TexId>,
    /// The texture holds the logo on screen. A logo that cannot be shown leaves it stale.
    pictured: bool,
    name: Option<TexId>,
    legend: Option<(TexId, u32, u32)>,
    shown: Option<LogoView>,
}

/// The name in the bar, which also says which logo the next power-on shows.
pub fn name_of(view: LogoView) -> String {
    match view.in_use {
        true => format!("{} ({LOGO_IN_USE})", view.logo.label()),
        false => view.logo.label().to_string(),
    }
}

pub fn rgba_of(image: &Bmp) -> Vec<u8> {
    image
        .rgb
        .iter()
        .flat_map(|[r, g, b]| [*r, *g, *b, 255])
        .collect()
}

fn put(compositor: &mut Compositor, at: &mut Option<TexId>, w: u32, h: u32, rgba: &[u8]) -> TexId {
    match *at {
        Some(id) => {
            compositor.update_texture(id, w, h, rgba);
            id
        }
        None => *at.insert(compositor.create_texture(w, h, rgba)),
    }
}

impl LogoSync {
    pub fn sync(&mut self, app: &mut App, compositor: &mut Compositor) {
        let Some(view) = app.logo_view() else {
            self.shown = None;
            return;
        };
        if self.shown == Some(view) {
            return;
        }
        // Hiding the bar or using a logo changes the view but not the picture.
        let same_picture = self.shown.is_some_and(|shown| shown.logo == view.logo);
        if !same_picture {
            self.pictured = match app.logo_image() {
                Some(image) => {
                    let (w, h) = (image.width as u32, image.height as u32);
                    put(compositor, &mut self.image, w, h, &rgba_of(&image));
                    true
                }
                None => false,
            };
        }
        let image = self.image.filter(|_| self.pictured);
        let name: UndoFace = quick_value_face(&name_of(view), true);
        let name_id = put(compositor, &mut self.name, name.w, name.h, &name.rgba);
        let legend = *self.legend.get_or_insert_with(|| {
            let face = quick_value_face(LOGO_LEGEND, false);
            (
                compositor.create_texture(face.w, face.h, &face.rgba),
                face.w,
                face.h,
            )
        });
        app.set_logo_faces(LogoFaces {
            image,
            name: (name_id, name.w, name.h),
            legend,
        });
        self.shown = Some(view);
    }
}
