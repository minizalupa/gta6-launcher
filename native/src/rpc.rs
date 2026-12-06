use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const APPLICATION_ID: &str = "1541019339187163237";
const IMAGE_KEY: &str = "vi";
const BUTTON_LABEL: &str = "Open in Discord";
const BUTTON_URL: &str = "https://discord.com/games/1445160676522856458";

pub struct DiscordRpcManager {
    stop_flag: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
    handle: Mutex<Option<JoinHandle<()>>>,
}

impl DiscordRpcManager {
    pub fn new() -> Self {
        Self {
            stop_flag: Arc::new(AtomicBool::new(false)),
            connected: Arc::new(AtomicBool::new(false)),
            handle: Mutex::new(None),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn start(&self) {
        let mut guard = self.handle.lock().unwrap();
        if let Some(h) = guard.as_ref() {
            if !h.is_finished() {
                return;
            }
        }
        self.stop_flag.store(false, Ordering::SeqCst);
        let stop = Arc::clone(&self.stop_flag);
        let conn = Arc::clone(&self.connected);

        let h = thread::spawn(move || {
            let start_ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);

            let mut client: Option<DiscordIpcClient> = None;

            while !stop.load(Ordering::Relaxed) {
                if client.is_none() {
                    if let Ok(mut c) = DiscordIpcClient::new(APPLICATION_ID) {
                        if c.connect().is_ok() {
                            let assets = activity::Assets::new().large_image(IMAGE_KEY);
                            let ts = activity::Timestamps::new().start(start_ts);
                            let btns = vec![activity::Button::new(BUTTON_LABEL, BUTTON_URL)];
                            let payload = activity::Activity::new()
                                .assets(assets)
                                .timestamps(ts)
                                .buttons(btns);
                            if c.set_activity(payload).is_ok() {
                                conn.store(true, Ordering::Relaxed);
                                client = Some(c);
                                continue;
                            }
                        }
                    }
                    conn.store(false, Ordering::Relaxed);
                    for _ in 0..10 {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(500));
                    }
                } else {
                    thread::sleep(Duration::from_millis(500));
                }
            }

            conn.store(false, Ordering::Relaxed);
            if let Some(mut c) = client {
                let _ = c.clear_activity();
                let _ = c.close();
            }
        });

        *guard = Some(h);
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        let h = self.handle.lock().unwrap().take();
        if let Some(handle) = h {
            let _ = handle.join();
        }
        self.connected.store(false, Ordering::Relaxed);
    }
}
