//! The preview keeps credentials and replay cache outside the imported library.
use score_explorer::{
    api_settings::{self, State},
    online_replays::{Credentials, Service, Status},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
};
#[derive(Default)]
pub struct Online {
    pub service: Arc<Service>,
    pub state: State,
    pub cache: Option<PathBuf>,
    pub client: String,
    pub secret: String,
    pub message: String,
    pub checks: HashMap<String, Status>,
    pub pending: bool,
    viewport: Vec<usize>,
    ready_at: Option<std::time::Instant>,
    cooldown: Option<std::time::Instant>,
    job: Option<mpsc::Receiver<Result<Response, String>>>,
}
enum Response {
    Settings(State),
    Replay(Status),
}
pub enum Action {
    Restore,
    Import,
    Connect,
    Disconnect,
    Forget,
}
impl Online {
    pub fn init(&mut self, cache: PathBuf) {
        let restore = cache.is_file();
        self.cache = Some(cache);
        if restore {
            self.change(Action::Restore);
        }
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn clear_checks(&mut self) {
        self.checks.clear();
        self.viewport.clear();
        self.pending = false;
        self.cooldown = None;
    }
    fn start(
        &mut self,
        work: impl FnOnce(PathBuf, &Service) -> Result<Response, String> + Send + 'static,
    ) {
        let Some(cache) = self.cache.clone() else {
            return;
        };
        let service = self.service.clone();
        let (send, rx) = mpsc::sync_channel(1);
        self.job = Some(rx);
        self.message.clear();
        thread::spawn(move || {
            let _ = send.send((|| {
                if let Some(root) = cache.parent() {
                    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
                }
                work(cache, &service)
            })());
        });
    }
    pub fn change(&mut self, action: Action) {
        if self.busy() || self.cache.is_none() {
            return;
        }
        let id = self.client.trim().to_string();
        let secret = std::mem::take(&mut self.secret);
        self.start(move |cache, service| {
            let state = match action {
                Action::Restore => api_settings::restore(&cache, service),
                Action::Import => api_settings::import_connection(
                    &crate::tools::installed_path().ok_or("Installed library not found.")?,
                    &cache,
                ),
                Action::Connect => {
                    let credentials = Credentials {
                        client_id: id.clone(),
                        client_secret: secret,
                    };
                    if cfg!(windows) {
                        api_settings::connect(&cache, service, credentials)
                    } else {
                        service.connect(credentials).map(|_| State {
                            connected: true,
                            client_id: id,
                            ..State::default()
                        })
                    }
                }
                Action::Disconnect => api_settings::disconnect(&cache, service),
                Action::Forget => api_settings::forget(&cache, service),
            }?;
            Ok(Response::Settings(state))
        });
    }
    pub fn check(&mut self, path: &Path, id: &str) {
        if !self.state.connected || self.busy() {
            return;
        }
        let path = path.to_owned();
        let id = id.to_string();
        self.start(move |cache, service| {
            service
                .check_read_only(&path, &cache, &id)
                .map(Response::Replay)
        });
    }
    pub fn visible(
        &mut self,
        path: &Path,
        d: &crate::catalog::Catalog,
        art: &crate::media::Artwork,
        visible: &[usize],
    ) {
        use std::time::{Duration, Instant};
        self.pending = false;
        if !self.state.connected || visible.is_empty() {
            return;
        }
        let now = Instant::now();
        if self.viewport != visible {
            self.viewport.clear();
            self.viewport.extend_from_slice(visible);
            self.ready_at = Some(now + Duration::from_millis(375));
        }
        if self.busy() || self.cooldown.is_some_and(|t| t > now) {
            return;
        }
        let next = visible.iter().copied().find(|i| {
            art.cache.get(i).is_some_and(|tile| !tile.replay)
                && !self.checks.contains_key(d.plays[*i].id.as_ref())
        });
        if let Some(i) = next {
            if self.ready_at.is_some_and(|t| t > now) {
                self.pending = true;
                return;
            }
            self.check(path, &d.plays[i].id);
        }
    }
    pub fn poll(&mut self) {
        let Some(job) = &self.job else {
            return;
        };
        let result = match job.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Err("Online worker stopped.".into()),
            Ok(result) => result,
        };
        self.job = None;
        match result {
            Err(e) => {
                self.message = e;
                self.cooldown =
                    Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
            }
            Ok(Response::Settings(state)) => {
                self.clear_checks();
                self.client.clone_from(&state.client_id);
                self.message.clone_from(&state.message);
                self.state = state;
            }
            Ok(Response::Replay(status)) => {
                if self.checks.len() >= 512 {
                    self.checks.clear();
                }
                if let Some(wait) = status.retry_after {
                    self.cooldown = Some(
                        std::time::Instant::now()
                            + std::time::Duration::from_secs(wait.clamp(1, 3600)),
                    );
                    self.message = status.message;
                } else {
                    self.checks.insert(status.id.clone(), status);
                }
            }
        }
    }
}
