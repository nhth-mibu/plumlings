//! Turns what is on screen during a comic replay into a clip.
//!
//! In a browser the page does the work (`plumlingsReel` in web/index.html): it copies each finished
//! frame to a small canvas, records that with the game's sound, and offers the clip for sharing.
//! On a computer the frames are read back and written to an MP4 file, without sound.

pub use imp::Reel;

#[cfg(target_arch = "wasm32")]
mod imp {
    use crate::lang::tr;
    use bevy::prelude::*;
    use bevy::render::{Render, RenderApp, RenderSet};
    use js_sys::{Array, Function, Reflect};
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use wasm_bindgen::{JsCast, JsValue};

    /// The part of the canvas to copy: left, top, side. No side: not recording.
    static FRAME: [AtomicU32; 3] = [const { AtomicU32::new(0) }; 3];

    #[derive(Resource, Default)]
    pub struct Reel {
        works: bool,
    }

    pub fn plug(app: &mut App) {
        // Right after the frame is drawn: a browser wipes the canvas once the page has been shown.
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(Render, copy.in_set(RenderSet::Cleanup));
        }
    }

    fn copy() {
        let f = [0, 1, 2].map(|i| FRAME[i].load(Relaxed));
        if f[2] > 0 {
            call("frame", &f.map(JsValue::from));
        }
    }

    /// Calls the page's recorder. Pages without one answer nothing.
    fn call(name: &str, args: &[JsValue]) -> Option<JsValue> {
        let reel = Reflect::get(&web_sys::window()?.into(), &"plumlingsReel".into()).ok()?;
        let f: Function = Reflect::get(&reel, &name.into()).ok()?.dyn_into().ok()?;
        f.apply(&reel, &args.iter().collect::<Array>()).ok()
    }

    impl Reel {
        pub fn start(&mut self, _: &mut Commands, _: UVec3) {
            self.works = call("start", &[]).is_some_and(|v| v.is_truthy());
        }
        pub fn shoot(&mut self, _: &mut Commands, f: UVec3, _: f32) {
            for (to, v) in FRAME.iter().zip([f.x, f.y, if self.works { f.z } else { 0 }]) {
                to.store(v, Relaxed);
            }
        }
        pub fn cancel(&mut self) {
            FRAME[2].store(0, Relaxed);
            call("cancel", &[]);
        }
        pub fn finish(&mut self, name: &str, text: &str) -> Result<(), &'static str> {
            FRAME[2].store(0, Relaxed);
            if !self.works {
                return Err(tr("This browser cannot record clips."));
            }
            if !call("finish", &[name.into(), text.into()]).is_some_and(|v| v.is_truthy()) {
                return Err(tr("The clip could not be recorded."));
            }
            Ok(())
        }
        /// The browser brings its own encoder.
        pub fn ready(&mut self) -> Result<bool, String> {
            Ok(true)
        }
        /// The page shows the finished clip itself.
        pub fn news(&mut self) -> Option<String> {
            None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use crate::codec::{self, Codec};
    use crate::lang::{say, tr};
    use bevy::prelude::*;
    use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
    use image::{imageops, RgbImage};
    use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate};
    use openh264::formats::{RgbSliceU8, YUVBuffer};
    use openh264::Timestamp;
    use std::error::Error;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::mpsc::{channel, sync_channel, Receiver, SyncSender};
    use std::sync::{Arc, Mutex};

    /// Width and height of the clip, and its pictures per second.
    const SIDE: u32 = 720;
    const FPS: f32 = 30.0;

    /// How many pictures may wait for the encoder. When it cannot keep up, pictures are left out and
    /// the one before stays up longer, instead of filling the memory.
    const WAITING: usize = 6;

    /// A picture and its number.
    type Page = (u32, RgbImage);

    /// What becomes of the clip.
    #[derive(Default)]
    struct Fate {
        cancelled: AtomicBool,
        /// Where a finished clip goes, and the picture until which its last one stays up.
        save: Mutex<Option<(PathBuf, u32)>>,
    }

    #[derive(Resource, Default)]
    pub struct Reel {
        to: Option<SyncSender<Page>>,
        fate: Arc<Fate>,
        done: Option<Mutex<Receiver<Result<PathBuf, String>>>>,
        last: Option<u32>,
        codec: Codec,
    }

    pub fn plug(_: &mut App) {}

    impl Reel {
        /// True once clips can be made, false while the encoder is being fetched.
        pub fn ready(&mut self) -> Result<bool, String> {
            self.codec.ready()
        }

        pub fn start(&mut self, _: &mut Commands, _: UVec3) {
            self.cancel();
            let (to, pages) = sync_channel(WAITING);
            let (tell, done) = channel();
            let fate = Arc::new(Fate::default());
            let mine = fate.clone();
            std::thread::spawn(move || {
                // Nothing to tell when the player cancelled.
                if let Some(r) = record(pages, &mine).transpose() {
                    let _ = tell.send(r.map_err(|e| e.to_string()));
                }
            });
            *self = Reel { to: Some(to), fate, done: Some(Mutex::new(done)), last: None, codec: std::mem::take(&mut self.codec) };
        }

        pub fn shoot(&mut self, commands: &mut Commands, f: UVec3, secs: f32) {
            let Some(to) = self.to.clone() else { return };
            let n = (secs * FPS).round() as u32;
            if self.last.is_some_and(|l| l >= n) {
                return;
            }
            self.last = Some(n);
            commands.spawn(Screenshot::primary_window()).observe(move |shot: Trigger<ScreenshotCaptured>| {
                let Ok(img) = shot.event().0.clone().try_into_dynamic() else { return };
                let mut img = img.into_rgb8();
                if f.x + f.z <= img.width() && f.y + f.z <= img.height() {
                    let _ = to.try_send((n, imageops::crop(&mut img, f.x, f.y, f.z, f.z).to_image()));
                }
            });
        }

        pub fn cancel(&mut self) {
            self.fate.cancelled.store(true, Relaxed);
            *self = Reel { codec: std::mem::take(&mut self.codec), ..default() };
        }

        pub fn finish(&mut self, name: &str, _: &str) -> Result<(), &'static str> {
            let to = self.to.take().ok_or(tr("The clip could not be recorded."))?;
            let dir = dirs::video_dir().or_else(dirs::home_dir);
            let Some(dir) = dir else {
                self.cancel();
                return Err(tr("The clip could not be recorded."));
            };
            let dir = dir.join("Plumlings");
            let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
            let file = dir.join(format!("plumlings-{name}-{}.mp4", chrono::Local::now().format("%Y%m%d-%H%M%S")));
            if let Ok(mut save) = self.fate.save.lock() {
                *save = Some((file, self.last.map_or(0, |l| l + 1)));
            }
            // The clip is written once the last picture on its way has let go of its end, too.
            drop(to);
            Ok(())
        }

        /// Where the clip was saved, once it is.
        pub fn news(&mut self) -> Option<String> {
            let r = self.done.as_ref()?.lock().ok()?.try_recv().ok()?;
            self.done = None;
            Some(match r {
                Ok(p) => say("Your clip is ready: {0}", &[&p.display()]),
                Err(e) => say("The clip could not be saved: {0}", &[&e]),
            })
        }
    }

    /// Writes the clip as its pictures come in. None if it was cancelled.
    fn record(pages: Receiver<Page>, fate: &Fate) -> Result<Option<PathBuf>, Box<dyn Error>> {
        let config = EncoderConfig::new().bitrate(BitRate::from_bps(3_500_000)).max_frame_rate(FrameRate::from_hz(FPS));
        let mut encoder = None;
        let mut film = crate::mp4::Film::new(SIDE, FPS as u32);
        let mut last = None;
        // Ends when the game and every picture still on its way have let go of the other end.
        for (n, img) in pages {
            if fate.cancelled.load(Relaxed) {
                return Ok(None);
            }
            if last.is_some_and(|l| l >= n) {
                continue;
            }
            last = Some(n);
            let encoder = match &mut encoder {
                Some(e) => e,
                none => none.insert(Encoder::with_api_config(codec::load()?, config)?),
            };
            let img = imageops::resize(&img, SIDE, SIDE, imageops::FilterType::Triangle);
            let yuv = YUVBuffer::from_rgb8_source(RgbSliceU8::new(img.as_raw(), (SIDE as usize, SIDE as usize)));
            let bits = encoder.encode_at(&yuv, Timestamp::from_millis((n as f32 * 1000.0 / FPS) as u64))?.to_vec();
            film.add(n, &bits);
        }
        let save = fate.save.lock().ok().and_then(|mut s| s.take());
        let Some((to, end)) = save else { return Ok(None) };
        let bytes = film.finish(end).ok_or("no pictures arrived")?;
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Some(keep(&to, &bytes)?))
    }

    /// Writes a new file, and never over one that is there already.
    fn keep(to: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
        let stem = to.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let mut at = to.to_path_buf();
        for n in 2.. {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&at) {
                Ok(mut file) => {
                    return file.write_all(bytes).map(|_| at.clone()).inspect_err(|_| {
                        // Half a clip is of no use to anybody.
                        let _ = std::fs::remove_file(&at);
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => at = to.with_file_name(format!("{stem}-{n}.mp4")),
                Err(e) => return Err(e),
            }
        }
        unreachable!()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn clips_never_replace_each_other() {
            let dir = std::env::temp_dir().join(format!("plumlings-test-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let to = dir.join("clip.mp4");
            let (a, b) = (keep(&to, b"one").unwrap(), keep(&to, b"two").unwrap());
            assert_eq!((std::fs::read(a).unwrap(), std::fs::read(b).unwrap()), (b"one".to_vec(), b"two".to_vec()));
            std::fs::remove_dir_all(dir).unwrap();
        }

        /// A cancelled recording stops at once, even with pictures still waiting.
        #[test]
        fn a_cancelled_clip_is_not_encoded() {
            let (to, pages) = sync_channel(WAITING);
            for n in 0..WAITING as u32 {
                to.send((n, RgbImage::new(64, 64))).unwrap();
            }
            assert!(to.try_send((99, RgbImage::new(64, 64))).is_err(), "no more than that wait");
            drop(to);
            let fate = Fate::default();
            fate.cancelled.store(true, Relaxed);
            assert!(record(pages, &fate).unwrap().is_none());
        }

        /// The whole way from Cisco's server to a clip. Set PLUMLINGS_CLIP to keep it.
        #[test]
        #[ignore = "needs the internet"]
        fn ciscos_encoder_makes_a_clip() {
            crate::codec::tests::fetch();
            let dir = std::env::temp_dir().join(format!("plumlings-clip-{}", std::process::id()));
            let fate = Fate { save: Mutex::new(Some((dir.join("clip.mp4"), 30))), ..default() };
            let (to, pages) = sync_channel(30);
            for n in 0..30 {
                to.send((n, RgbImage::from_fn(360, 360, |x, y| image::Rgb([x as u8, y as u8, n as u8 * 8])))).unwrap();
            }
            drop(to);
            let clip = record(pages, &fate).unwrap().unwrap();
            let bytes = std::fs::read(&clip).unwrap();
            assert!(bytes.len() > 2000 && &bytes[4..8] == b"ftyp", "{} bytes", bytes.len());
            if let Ok(keep) = std::env::var("PLUMLINGS_CLIP") {
                std::fs::copy(&clip, keep).unwrap();
            }
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}

pub use imp::plug;
