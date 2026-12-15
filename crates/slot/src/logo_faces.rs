//! Textures for spam's boot logo preview, made when the logo on screen changes.

use slot_gfx::{Compositor, TexId};
use slot_ui::{quick_value_face, UndoFace};

use crate::app::{App, LogoFaces};
use crate::bootlogo::Bmp;
use crate::spam_menu::{LogoView, LOGO_FAVORITE, LOGO_IN_USE, LOGO_LEGEND, LOGO_NO_PREVIEW};

#[derive(Default)]
pub struct LogoSync {
    image: Option<TexId>,
    /// The texture holds the logo on screen. A logo that cannot be shown leaves it stale.
    pictured: bool,
    name: Option<TexId>,
    legend: Vec<(TexId, u32, u32)>,
    shown: Option<LogoView>,
}

/// The name in the bar, with whether the next power-on shows this logo, whether it is
/// starred, and a note when the screen is black because the file cannot be drawn.
pub fn name_of(view: LogoView, pictured: bool) -> String {
    let notes: Vec<&str> = [
        (view.in_use, LOGO_IN_USE),
        (view.favorite, LOGO_FAVORITE),
        (!pictured, LOGO_NO_PREVIEW),
    ]
    .into_iter()
    .filter_map(|(on, note)| on.then_some(note))
    .collect();
    match notes.is_empty() {
        true => view.logo.label().to_string(),
        false => format!("{} ({})", view.logo.label(), notes.join(", ")),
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
        let name: UndoFace = quick_value_face(&name_of(view, self.pictured), true);
        let name_id = put(compositor, &mut self.name, name.w, name.h, &name.rgba);
        if self.legend.is_empty() {
            self.legend = LOGO_LEGEND
                .iter()
                .map(|button| {
                    let face = quick_value_face(button, false);
                    (
                        compositor.create_texture(face.w, face.h, &face.rgba),
                        face.w,
                        face.h,
                    )
                })
                .collect();
        }
        app.set_logo_faces(LogoFaces {
            image,
            name: (name_id, name.w, name.h),
            legend: self.legend.clone(),
        });
        self.shown = Some(view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use spam_settings::BootLogo;

    fn view(in_use: bool, favorite: bool) -> LogoView {
        LogoView {
            logo: BootLogo::Sunset,
            in_use,
            favorite,
            bar: true,
        }
    }

    #[test]
    fn the_bar_names_the_logo_and_what_is_true_of_it() {
        assert_eq!(name_of(view(false, false), true), "Sunset");
        assert_eq!(name_of(view(true, false), true), "Sunset (In Use)");
        assert_eq!(name_of(view(false, true), true), "Sunset (Favorite)");
        assert_eq!(name_of(view(true, true), true), "Sunset (In Use, Favorite)");
        assert_eq!(name_of(view(false, false), false), "Sunset (No Preview)");
    }
}
