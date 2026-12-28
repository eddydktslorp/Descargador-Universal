use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

pub enum ThumbState {
    Loading,
    Ready(egui::TextureHandle),
    Failed,
}

struct ThumbMessage {
    url: String,
    result: Result<egui::ColorImage, String>,
}

pub struct ImageStore {
    states: HashMap<String, ThumbState>,
    queue: VecDeque<String>,
    in_flight: usize,
    tx: Sender<ThumbMessage>,
    rx: Receiver<ThumbMessage>,
}

impl ImageStore {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            states: HashMap::new(),
            queue: VecDeque::new(),
            in_flight: 0,
            tx,
            rx,
        }
    }

    pub fn request(&mut self, url: &str) {
        if self.states.contains_key(url) {
            return;
        }
        self.states.insert(url.to_string(), ThumbState::Loading);
        self.queue.push_back(url.to_string());
        self.start_next();
    }

    fn start_next(&mut self) {
        const MAX_IN_FLIGHT: usize = 4;
        while self.in_flight < MAX_IN_FLIGHT {
            let Some(url) = self.queue.pop_front() else {
                break;
            };
            if url.starts_with("data:") || url.starts_with("file:") {
                self.states.insert(url, ThumbState::Failed);
                continue;
            }
            self.in_flight += 1;
            let tx = self.tx.clone();
            thread::spawn(move || {
                let result = crate::net::fetch_image_bytes(&url).and_then(|image| {
                    let image = image.thumbnail(420, 420);
                    let rgba = image.to_rgba8();
                    let (width, height) = rgba.dimensions();
                    Ok(egui::ColorImage::from_rgba_unmultiplied(
                        [width as usize, height as usize],
                        rgba.as_raw(),
                    ))
                });
                let _ = tx.send(ThumbMessage { url, result });
            });
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut received = false;
        while let Ok(message) = self.rx.try_recv() {
            received = true;
            self.in_flight = self.in_flight.saturating_sub(1);
            match message.result {
                Ok(image) => {
                    let texture = ctx.load_texture(
                        format!("thumb:{}", message.url),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    self.states
                        .insert(message.url, ThumbState::Ready(texture));
                }
                Err(_) => {
                    self.states.insert(message.url, ThumbState::Failed);
                }
            }
        }
        if received {
            self.start_next();
        }
        if self.in_flight > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    pub fn state(&self, url: &str) -> Option<&ThumbState> {
        self.states.get(url)
    }

    pub fn has_pending(&self) -> bool {
        self.in_flight > 0 || !self.queue.is_empty()
    }
}
