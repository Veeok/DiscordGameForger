//! One bounded CDN worker; decoded textures are retained by a bounded LRU.
use eframe::egui::{self, ColorImage, Id, TextureHandle};
use forger_core::net::{Fetcher, HttpFetcher};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};

const CAPACITY: usize = 128;
const QUEUE: usize = 16;
const IDLE: Duration = Duration::from_millis(90);
const MAX_PNG: usize = 2 * 1024 * 1024;
const KEY: &str = "native-thumbnails";

struct Job {
    id: String,
    hash: String,
    epoch: u64,
}
struct Loaded {
    id: String,
    hash: String,
    image: Option<ColorImage>,
}
struct Entry {
    hash: String,
    texture: Option<TextureHandle>,
    used: u64,
    /// When it arrived (`ctx` time), for the 180 ms fade-in.
    loaded_at: f64,
}

/// `.art.fade { animation: fadein .18s ease-out }`: 0–1 opacity `elapsed` seconds
/// after a slot swaps for its content; instant when motion is reduced.
pub(crate) fn fade_in(elapsed: f64, animate: bool) -> f32 {
    if !animate {
        return 1.0;
    }
    super::tokens::ease_out((elapsed / 0.18).clamp(0.0, 1.0) as f32)
}
struct Cache {
    tx: SyncSender<Job>,
    rx: Receiver<Loaded>,
    entries: HashMap<String, Entry>,
    pending: HashSet<String>,
    epoch: Arc<AtomicU64>,
    scroll_at: Instant,
    scroll_offset: f32,
    clock: u64,
}

pub fn install(ctx: &egui::Context, root: PathBuf) {
    let (tx, jobs) = mpsc::sync_channel::<Job>(QUEUE);
    let (results, rx) = mpsc::sync_channel(QUEUE);
    let epoch = Arc::new(AtomicU64::new(0));
    let generation = epoch.clone();
    let wake = ctx.clone();
    let spawn = std::thread::Builder::new()
        .name("game-icons".into())
        .spawn(move || {
            let fetcher = HttpFetcher::new();
            while let Ok(job) = jobs.recv() {
                let image = if job.epoch == generation.load(Ordering::Relaxed) {
                    load(&fetcher, &root, &job.id, &job.hash)
                } else {
                    None
                };
                // Stale jobs are acknowledged but not cached as failures.
                let hash = if job.epoch == generation.load(Ordering::Relaxed) {
                    job.hash
                } else {
                    String::new()
                };
                if results
                    .send(Loaded {
                        id: job.id,
                        hash,
                        image,
                    })
                    .is_err()
                {
                    break;
                }
                wake.request_repaint();
            }
        });
    if let Err(error) = spawn {
        log::warn!("Game icons unavailable: {error}");
        return;
    }
    ctx.data_mut(|d| {
        d.insert_temp(
            Id::new(KEY),
            Arc::new(Mutex::new(Cache {
                tx,
                rx,
                entries: HashMap::new(),
                pending: HashSet::new(),
                epoch,
                scroll_at: Instant::now(),
                scroll_offset: 0.0,
                clock: 0,
            })),
        )
    });
    ctx.request_repaint_after(IDLE);
}

fn cache(ctx: &egui::Context) -> Option<Arc<Mutex<Cache>>> {
    ctx.data(|d| d.get_temp(Id::new(KEY)))
}

pub fn shutdown(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove::<Arc<Mutex<Cache>>>(Id::new(KEY)));
}

pub fn begin_frame(ctx: &egui::Context) {
    let Some(cache) = cache(ctx) else { return };
    let Ok(mut cache) = cache.lock() else { return };

    while let Ok(loaded) = cache.rx.try_recv() {
        cache.pending.remove(&loaded.id);
        if loaded.hash.is_empty() {
            // A stale job was dropped; its row is still waiting, so look again once scrolling settles.
            ctx.request_repaint_after(IDLE);
            continue;
        }
        if cache.entries.len() >= CAPACITY
            && !cache.entries.contains_key(&loaded.id)
            && let Some(oldest) = cache
                .entries
                .iter()
                .min_by_key(|(_, e)| e.used)
                .map(|(id, _)| id.clone())
        {
            cache.entries.remove(&oldest);
        }
        let texture = loaded
            .image
            .map(|image| ctx.load_texture(&loaded.id, image, egui::TextureOptions::LINEAR));
        let used = cache.clock;
        cache.entries.insert(
            loaded.id,
            Entry {
                hash: loaded.hash,
                texture,
                used,
                loaded_at: ctx.input(|i| i.time),
            },
        );
    }
}

pub fn note_scroll(ctx: &egui::Context, offset: f32) {
    let Some(cache) = cache(ctx) else { return };
    let Ok(mut cache) = cache.lock() else { return };
    if cache.scroll_offset != offset {
        cache.scroll_offset = offset;
        cache.scroll_at = Instant::now();
        cache.epoch.fetch_add(1, Ordering::Relaxed);
        ctx.request_repaint_after(IDLE);
    }
}

/// What a game's art slot shows (prototype `artHTML` and its image probe).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    /// The icon was painted.
    Painted,
    /// The icon is on its way: the caller paints the pulsing `.art-slot`.
    Loading,
    /// No icon, or it failed to load: the caller paints the letter tile.
    Missing,
}

/// Paints the icon over `backdrop` (`.art { background: var(--muted) }`, which
/// shows through transparent icons) once it is loaded.
pub fn paint(
    ui: &egui::Ui,
    rect: egui::Rect,
    id: &str,
    hash: Option<&str>,
    backdrop: egui::Color32,
) -> Art {
    let Some(hash) = hash.filter(|hash| valid_key(id, hash)) else {
        return Art::Missing;
    };
    let Some(cache) = cache(ui.ctx()) else {
        return Art::Missing;
    };
    let Ok(mut cache) = cache.lock() else {
        return Art::Missing;
    };
    cache.clock = cache.clock.wrapping_add(1);
    let used = cache.clock;
    if let Some(entry) = cache.entries.get_mut(id).filter(|entry| entry.hash == hash) {
        entry.used = used;
        if let Some(texture) = &entry.texture {
            // The icon fades in once, when its slot swaps for it.
            let k = fade_in(
                ui.input(|i| i.time) - entry.loaded_at,
                ui.style().animation_time > 0.0,
            );
            if k < 1.0 {
                ui.ctx().request_repaint();
            }
            ui.painter()
                .rect_filled(rect, 4, backdrop.gamma_multiply(k));
            egui::Image::new((texture.id(), rect.size()))
                .corner_radius(4)
                .tint(egui::Color32::WHITE.gamma_multiply(k))
                .paint_at(ui, rect);
            return Art::Painted;
        }
        return Art::Missing;
    }
    // show_rows may include overscan. Never queue a row outside the actual clip.
    if !ui.is_rect_visible(rect) || cache.pending.contains(id) {
        return Art::Loading;
    }
    let elapsed = cache.scroll_at.elapsed();
    if elapsed < IDLE {
        ui.ctx().request_repaint_after(IDLE - elapsed);
        return Art::Loading;
    }
    let job = Job {
        id: id.to_owned(),
        hash: hash.to_owned(),
        epoch: cache.epoch.load(Ordering::Relaxed),
    };
    if cache.tx.try_send(job).is_ok() {
        cache.pending.insert(id.to_owned());
    } else {
        // The queue is full: retry after the worker has drained some of it.
        ui.ctx().request_repaint_after(IDLE);
    }
    Art::Loading
}

fn valid_key(id: &str, hash: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id.bytes().all(|b| b.is_ascii_digit())
        && !hash.is_empty()
        && hash != "a_"
        && hash.len() <= 128
        && hash
            .strip_prefix("a_")
            .unwrap_or(hash)
            .bytes()
            .all(|b| b.is_ascii_hexdigit())
}

fn decode(bytes: &[u8]) -> Option<ColorImage> {
    if bytes.len() > MAX_PNG {
        return None;
    }
    let reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let (w, h) = reader.into_dimensions().ok()?;
    if w == 0 || h == 0 || w > 256 || h > 256 {
        return None;
    }
    let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}

fn load(fetcher: &dyn Fetcher, root: &Path, id: &str, hash: &str) -> Option<ColorImage> {
    if !valid_key(id, hash) {
        return None;
    }
    let path = root.join(format!("{id}-{hash}.png"));
    if std::fs::metadata(&path).is_ok_and(|m| m.len() <= MAX_PNG as u64)
        && let Ok(bytes) = std::fs::read(&path)
        && let Some(image) = decode(&bytes)
    {
        return Some(image);
    }
    let bytes = fetcher
        .get(&format!(
            "https://cdn.discordapp.com/app-icons/{id}/{hash}.png?size=64"
        ))
        .ok()?;
    let image = decode(&bytes)?;
    if std::fs::create_dir_all(root).is_ok() {
        let temporary = path.with_extension("png.tmp");
        if std::fs::write(&temporary, &bytes)
            .and_then(|()| std::fs::rename(&temporary, &path))
            .is_err()
        {
            let _ = std::fs::remove_file(temporary);
        }
    }
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoded_texture_lru_is_bounded_and_shutdown_disconnects_the_worker() {
        let ctx = egui::Context::default();
        let (tx, jobs) = mpsc::sync_channel(QUEUE);
        let (results, rx) = mpsc::sync_channel(QUEUE);
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new(KEY),
                Arc::new(Mutex::new(Cache {
                    tx,
                    rx,
                    entries: HashMap::new(),
                    pending: HashSet::new(),
                    epoch: Arc::new(AtomicU64::new(0)),
                    scroll_at: Instant::now(),
                    scroll_offset: 0.0,
                    clock: 0,
                })),
            )
        });
        for n in 0..CAPACITY + 10 {
            results
                .send(Loaded {
                    id: n.to_string(),
                    hash: "abc".into(),
                    image: Some(ColorImage::new([1, 1], vec![egui::Color32::WHITE])),
                })
                .unwrap();
            begin_frame(&ctx);
            cache(&ctx).unwrap().lock().unwrap().clock += 1;
        }
        {
            let shared = cache(&ctx).unwrap();
            let cache = shared.lock().unwrap();
            assert_eq!(cache.entries.len(), CAPACITY);
            assert!(!cache.entries.contains_key("0"));
            assert!(cache.entries.contains_key(&(CAPACITY + 9).to_string()));
        }
        shutdown(&ctx);
        assert!(matches!(
            jobs.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
    }
    #[test]
    fn valid_disk_icons_are_reused_and_corrupt_files_are_refetched() {
        struct Fake {
            calls: AtomicU64,
            bytes: Vec<u8>,
        }
        impl Fetcher for Fake {
            fn get(&self, _: &str) -> Result<Vec<u8>, forger_core::net::NetError> {
                self.calls.fetch_add(1, Ordering::Relaxed);
                Ok(self.bytes.clone())
            }
        }
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(64, 64)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let fetcher = Fake {
            calls: AtomicU64::new(0),
            bytes: png.into_inner(),
        };
        let dir = tempfile::tempdir().unwrap();
        assert!(load(&fetcher, dir.path(), "123", "abc").is_some());
        assert!(load(&fetcher, dir.path(), "123", "abc").is_some());
        assert_eq!(fetcher.calls.load(Ordering::Relaxed), 1);
        std::fs::write(dir.path().join("123-abc.png"), b"broken").unwrap();
        assert!(load(&fetcher, dir.path(), "123", "abc").is_some());
        assert_eq!(fetcher.calls.load(Ordering::Relaxed), 2);
    }
    #[test]
    fn art_is_missing_loading_or_painted_like_the_prototype_slot() {
        let ctx = egui::Context::default();
        let (tx, _jobs) = mpsc::sync_channel(QUEUE);
        let (results, rx) = mpsc::sync_channel(QUEUE);
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new(KEY),
                Arc::new(Mutex::new(Cache {
                    tx,
                    rx,
                    entries: HashMap::new(),
                    pending: HashSet::new(),
                    epoch: Arc::new(AtomicU64::new(0)),
                    scroll_at: Instant::now() - Duration::from_secs(1),
                    scroll_offset: 0.0,
                    clock: 0,
                })),
            )
        });
        let rect = egui::Rect::from_min_size(egui::pos2(8.0, 8.0), egui::vec2(32.0, 32.0));
        let frame = |id: &str, hash: Option<&str>| {
            let mut art = Art::Missing;
            let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
                begin_frame(ui.ctx());
                art = paint(ui, rect, id, hash, egui::Color32::GRAY);
            });
            art
        };

        // `g.icon` is empty: the letter tile, never a skeleton.
        assert_eq!(frame("1", None), Art::Missing);
        // The image is on its way: the pulsing `.art-slot`.
        assert_eq!(frame("1", Some("abc")), Art::Loading);
        assert_eq!(frame("1", Some("abc")), Art::Loading, "queued");
        // `probe.onerror`: the slot becomes the letter tile.
        results
            .send(Loaded {
                id: "1".into(),
                hash: "abc".into(),
                image: None,
            })
            .unwrap();
        assert_eq!(frame("1", Some("abc")), Art::Missing);
        // `probe.onload`: the icon.
        results
            .send(Loaded {
                id: "2".into(),
                hash: "abc".into(),
                image: Some(ColorImage::new([1, 1], vec![egui::Color32::WHITE])),
            })
            .unwrap();
        assert_eq!(frame("2", Some("abc")), Art::Painted);
    }

    fn test_cache(ctx: &egui::Context) -> mpsc::SyncSender<Loaded> {
        let (tx, jobs) = mpsc::sync_channel(QUEUE);
        std::mem::forget(jobs);
        let (results, rx) = mpsc::sync_channel(QUEUE);
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new(KEY),
                Arc::new(Mutex::new(Cache {
                    tx,
                    rx,
                    entries: HashMap::new(),
                    pending: HashSet::new(),
                    epoch: Arc::new(AtomicU64::new(0)),
                    scroll_at: Instant::now() - Duration::from_secs(1),
                    scroll_offset: 0.0,
                    clock: 0,
                })),
            )
        });
        results
    }

    fn epoch(ctx: &egui::Context) -> u64 {
        cache(ctx)
            .unwrap()
            .lock()
            .unwrap()
            .epoch
            .load(Ordering::Relaxed)
    }

    #[test]
    fn scrolling_another_pane_does_not_reset_icon_loading() {
        // Only the games list pauses icon loading (`note_scroll`); a wheel over
        // the activity log or the details must not drop queued icons.
        let ctx = egui::Context::default();
        let _results = test_cache(&ctx);
        let wheel = egui::RawInput {
            events: vec![egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -120.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut scrolled = false;
        for input in [wheel, egui::RawInput::default(), egui::RawInput::default()] {
            let _ = ctx.run_ui(input, |ui| {
                scrolled |= ui.input(|i| i.smooth_scroll_delta != egui::Vec2::ZERO);
                begin_frame(ui.ctx());
            });
        }
        assert!(scrolled, "the wheel reached the frame");
        assert_eq!(epoch(&ctx), 0);

        let _ = ctx.run_ui(egui::RawInput::default(), |ui| note_scroll(ui.ctx(), 48.0));
        assert_eq!(epoch(&ctx), 1, "the list's own scrolling still does");
    }

    #[test]
    fn painted_icons_sit_on_a_muted_square() {
        // `.art { background: var(--muted) }` shows through transparent icons.
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let results = test_cache(&ctx);
        results
            .send(Loaded {
                id: "2".into(),
                hash: "abc".into(),
                image: Some(ColorImage::new([1, 1], vec![egui::Color32::TRANSPARENT])),
            })
            .unwrap();
        let rect = egui::Rect::from_min_size(egui::pos2(8.0, 8.0), egui::vec2(32.0, 32.0));
        let muted = crate::ui::tokens::Tokens::new(true).muted;
        let mut art = Art::Missing;
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            begin_frame(ui.ctx());
            art = paint(ui, rect, "2", Some("abc"), muted);
        });
        assert_eq!(art, Art::Painted);
        let fills: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(shape) if shape.rect == rect => Some(shape.fill),
                _ => None,
            })
            .collect();
        assert_eq!(fills.len(), 2, "the backdrop, then the image: {fills:?}");
        assert_eq!(fills[0], muted);
    }

    #[test]
    fn icon_fades_in_180ms() {
        // `.art.fade { animation: fadein .18s ease-out }` when the slot swaps.
        assert_eq!(fade_in(0.0, true), 0.0);
        let half = fade_in(0.09, true);
        assert!(half > 0.0 && half < 1.0, "{half}");
        assert_eq!(fade_in(0.18, true), 1.0);
        assert_eq!(fade_in(0.0, false), 1.0, "reduce motion shows it at once");
    }

    #[test]
    fn untrusted_icon_keys_cannot_escape_the_cache_or_cdn_path() {
        assert!(valid_key("123", "abc123"));
        assert!(valid_key("123", "a_abc123"));
        for (id, hash) in [
            ("../1", "abc"),
            ("1", "../abc"),
            ("1", ""),
            ("1", "ab?x"),
            ("", "abc"),
        ] {
            assert!(!valid_key(id, hash));
        }
    }
    #[test]
    fn only_bounded_pngs_are_decoded() {
        assert!(decode(b"not png").is_none());
        let image = image::RgbaImage::from_pixel(64, 64, image::Rgba([10, 20, 30, 255]));
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let decoded = decode(bytes.get_ref()).unwrap();
        assert_eq!(decoded.size, [64, 64]);
        let large = image::RgbaImage::new(257, 1);
        let mut bytes = std::io::Cursor::new(Vec::new());
        large.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        assert!(decode(bytes.get_ref()).is_none());
    }
}
