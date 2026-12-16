//! Things of the installed game to choose from by picture: a list the reader
//! writes and one sheet with a small picture of each, both made in the
//! background the first time they are looked at.

use crate::{gamedetect, photo};
use eframe::egui;
use image::RgbaImage;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use vodka_view3d::{Scene, Style};

pub const COLUMNS: u32 = 16;

/// What makes the sheet once the list is there.
pub type Pictures = Box<dyn FnOnce() -> Result<RgbaImage, String>>;

enum News<L> {
    List(L),
    /// Pictures of them all in one, or why there are none.
    Sheet(Result<RgbaImage, String>),
}

pub struct Catalogue<L> {
    pub list: Option<L>,
    sheet: Option<egui::TextureHandle>,
    pub sheet_error: Option<String>,
    job: Option<Receiver<Result<News<L>, String>>>,
    pub error: Option<String>,
    started: bool,
}

impl<L> Default for Catalogue<L> {
    fn default() -> Self {
        Catalogue { list: None, sheet: None, sheet_error: None, job: None, error: None, started: false }
    }
}

impl<L: Send + 'static> Catalogue<L> {
    /// One that never reads anything.
    pub fn off() -> Self {
        Catalogue { started: true, ..Default::default() }
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Once per frame while it is looked at. `read` runs on a thread of its own,
    /// the first time only.
    pub fn update(&mut self, ctx: &egui::Context, read: impl FnOnce() -> Result<(L, Pictures), String> + Send + 'static) {
        if !self.started {
            self.started = true;
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let send = |n| {
                    let _ = tx.send(n);
                    ctx.request_repaint();
                };
                match read() {
                    Ok((list, pictures)) => {
                        send(Ok(News::List(list)));
                        send(Ok(News::Sheet(pictures())));
                    }
                    Err(e) => send(Err(e)),
                }
            });
            self.job = Some(rx);
        }
        while let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok(Ok(News::List(l))) => {
                    self.list = Some(l);
                    continue;
                }
                Ok(Ok(News::Sheet(Ok(img)))) => self.sheet = Some(to_texture(img, ctx)),
                Ok(Ok(News::Sheet(Err(e)))) => self.sheet_error = Some(e),
                Ok(Err(e)) => self.error = Some(e),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.error.get_or_insert_with(|| "reading from the game stopped unexpectedly".into());
                }
            }
            self.job = None;
        }
    }

    /// The small picture of the `i`-th of `n`: the texture and what part of it.
    pub fn picture(&self, i: usize, n: usize) -> Option<(egui::TextureId, egui::Rect)> {
        let t = self.sheet.as_ref()?;
        let rows = (n as u32).div_ceil(COLUMNS).max(1);
        let i = i as u32;
        let (w, h) = (1.0 / COLUMNS as f32, 1.0 / rows as f32);
        let min = egui::pos2((i % COLUMNS) as f32 * w, (i / COLUMNS) as f32 * h);
        Some((t.id(), egui::Rect::from_min_size(min, egui::vec2(w, h))))
    }
}

/// A list out of `folder`, or of the cache, where one that cannot be read is
/// removed so that it is written anew the next time.
pub fn read_list<L>(
    folder: Option<&Path>,
    file: &str,
    cached: fn() -> Result<PathBuf, String>,
    parse: fn(&[u8]) -> Result<L, String>,
) -> Result<(L, PathBuf), String> {
    let path = match folder {
        Some(d) => d.join(file),
        None => cached()?,
    };
    let list = std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| parse(&b)).map_err(|e| {
        if folder.is_none() {
            let _ = std::fs::remove_file(&path);
        }
        format!("{}: {e}", path.display())
    })?;
    Ok((list, path))
}

/// How the pictures of a sheet are taken.
pub struct Studio<'a> {
    pub cell: [u32; 2],
    pub angle: &'a photo::Angle,
    pub style: Style,
    /// Where the sheet is kept, if it is.
    pub kept: Option<PathBuf>,
}

impl Studio<'_> {
    /// The sheet that is kept, or one taken now of the `<name>.mmscene` in
    /// `folder`, or of what `fetch` writes into an empty one.
    pub fn sheet(
        &self,
        names: &[String],
        folder: Option<&Path>,
        fetch: fn(&[String], &Path) -> Result<(), String>,
        scene: impl Fn(usize, crate::worldscene::WorldScene) -> Scene,
    ) -> Result<RgbaImage, String> {
        let size = (COLUMNS * self.cell[0], (names.len() as u32).div_ceil(COLUMNS) * self.cell[1]);
        if let Some(img) = self.kept.as_ref().filter(|p| p.is_file()).and_then(|p| image::open(p).ok()) {
            if (img.width(), img.height()) == size {
                return Ok(img.to_rgba8());
            }
        }
        let made;
        let dir = match folder {
            Some(d) => d,
            None => {
                made = tempfile::tempdir().map_err(|e| format!("no temporary folder: {e}"))?;
                fetch(names, made.path())?;
                made.path()
            }
        };
        let scenes = names.iter().enumerate().map(|(i, n)| {
            let read = std::fs::read(dir.join(format!("{n}.mmscene"))).map_err(|e| e.to_string()).and_then(|b| crate::worldscene::load_mmscene(&b));
            read.map(|s| scene(i, s)).unwrap_or_else(|e| {
                eprintln!("{n}: {e}");
                Scene::default()
            })
        });
        let sheet = photo::sheet(&photo::portraits(scenes, self.angle, &self.style, self.cell)?, self.cell, COLUMNS);
        if let Some(p) = &self.kept {
            gamedetect::drop_older(p);
            // Without it they are taken again the next time.
            if let Err(e) = sheet.save(p) {
                eprintln!("{}: {e}", p.display());
            }
        }
        Ok(sheet)
    }
}

fn to_texture(img: RgbaImage, ctx: &egui::Context) -> egui::TextureHandle {
    let most = ctx.input(|i| i.max_texture_side) as u32;
    let img = if img.width().max(img.height()) > most { image::imageops::thumbnail(&img, img.width().min(most), img.height().min(most)) } else { img };
    let size = [img.width() as usize, img.height() as usize];
    ctx.load_texture("catalogue", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
}
