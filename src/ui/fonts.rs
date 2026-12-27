//! Inter covers the interface, but players and their files can use other scripts.
//! Request Windows fallbacks once per script. Reading them on a worker keeps
//! the common path free of large font files and avoids blocking the first frame.
use eframe::egui::{
    Context, FontData, FontFamily, Id,
    epaint::text::{FontInsert, FontPriority, InsertFontFamily},
};
use std::path::PathBuf;

pub(super) fn support(ctx: &Context, value: &str) {
    if value.is_ascii() {
        return;
    }
    let mut previous = "";
    for ch in value.chars() {
        let files: &[&str] = match ch as u32 {
            0x1100..=0x11ff | 0x3130..=0x318f | 0xac00..=0xd7af => &["malgun.ttf"],
            0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef => {
                &["msyh.ttc", "msjh.ttc", "YuGothM.ttc", "simsun.ttc"]
            }
            0x0590..=0x08ff | 0x0e00..=0x0e7f => &["segoeui.ttf"],
            0x0900..=0x0dff => &["Nirmala.ttf"],
            _ => continue,
        };
        let name = files[0];
        if name == previous {
            continue;
        }
        previous = name;
        let id = Id::new(("font-request", name));
        let requested = ctx.data_mut(|data| {
            let flag = data.get_temp_mut_or_default::<bool>(id);
            std::mem::replace(flag, true)
        });
        if requested {
            continue;
        }
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("fallback-font".into())
            .spawn(move || {
                let Some(root) = std::env::var_os("SystemRoot") else {
                    return;
                };
                let path = PathBuf::from(root).join("Fonts");
                let Some(font) = files
                    .iter()
                    .find_map(|file| std::fs::read(path.join(file)).ok())
                else {
                    return;
                };
                let families = [
                    FontFamily::Proportional,
                    FontFamily::Name("medium".into()),
                    FontFamily::Name("semibold".into()),
                    FontFamily::Name("display".into()),
                ]
                .into_iter()
                .map(|family| InsertFontFamily {
                    family,
                    priority: FontPriority::Lowest,
                })
                .collect();
                ctx.add_font(FontInsert::new(name, FontData::from_owned(font), families));
                ctx.request_repaint();
            });
    }
}
