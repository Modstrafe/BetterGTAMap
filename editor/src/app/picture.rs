//! F12: a picture of the Studio's own window, for a report of a problem.
//!
//! The picture is what this program drew, read back from its own surface. It
//! is never a picture of the desktop, so nothing of another program can be on
//! it.

use super::*;
use std::sync::mpsc::{channel, Receiver};

pub(super) type Saved = Receiver<Result<PathBuf, String>>;

/// The first free `window-N.png` in `dir`.
fn free_name(dir: &Path) -> PathBuf {
    (1..).map(|n| dir.join(format!("window-{n}.png"))).find(|p| !p.exists()).expect("a free number")
}

fn write(dir: &Path, rgba: &[u8], width: u32, height: u32) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = free_name(dir);
    let said = |e: String| format!("{}: {e}", path.display());
    let file = std::fs::File::create_new(&path).map_err(|e| said(e.to_string()))?;
    image::write_buffer_with_format(&mut std::io::BufWriter::new(file), rgba, width, height, image::ColorType::Rgba8, image::ImageFormat::Png)
        .map_err(|e| said(e.to_string()))?;
    Ok(path)
}

impl EditorApp {
    /// Asks for a picture on F12, and says where it is once it is written.
    pub(super) fn window_picture(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F12)) && self.picture_of_window.is_none() {
            let Some(dir) = crate::settings::app_dir() else {
                self.say_error("There is no folder for the picture");
                return;
            };
            let (tell, told) = channel();
            let again = ctx.clone();
            ctx.request_screenshot(move |img| {
                let pixels: Vec<u8> = img.pixels().iter().flat_map(|p| p.to_array()).collect();
                let _ = tell.send(write(&dir.join("pictures"), &pixels, img.width() as u32, img.height() as u32));
                again.request_repaint();
            });
            self.picture_of_window = Some(told);
        }
        match self.picture_of_window.as_ref().map(|r| r.try_recv()) {
            Some(Ok(Ok(path))) => self.say(format!("A picture of this window is in {}", path.display())),
            Some(Ok(Err(why))) => self.say_error(format!("The picture was not saved. {why}")),
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => self.say_error("The picture was not taken"),
            _ => return,
        }
        self.picture_of_window = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_never_takes_the_place_of_another() {
        let dir = std::env::temp_dir().join(format!("mapmaster-picture-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = write(&dir, &[255, 0, 0, 255], 1, 1).unwrap();
        let b = write(&dir, &[0, 255, 0, 255], 1, 1).unwrap();
        assert_ne!(a, b);
        assert_eq!(image::open(&a).unwrap().to_rgba8().get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(image::open(&b).unwrap().to_rgba8().get_pixel(0, 0).0, [0, 255, 0, 255]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
