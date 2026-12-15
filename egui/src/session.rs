use crate::{
    analysis::{Analysis, Report},
    catalog::Catalog,
    preferences::Preferences,
    query::{Filter, Order},
};
use eframe::egui;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread,
};

pub struct Results {
    pub data: Arc<Catalog>,
    pub rows: Vec<usize>,
    pub years: Option<(u16, u16)>,
    pub error: Option<String>,
    pub report: Report,
    pub account: Option<usize>,
    unavailable: Option<String>,
}

type Request = (u64, Filter, Analysis, bool);
type Reply = (u64, Result<Results, String>);

struct Worker {
    input: Sender<Request>,
    output: Receiver<Reply>,
}

impl Worker {
    fn start(
        path: PathBuf,
        ctx: egui::Context,
        active: Option<String>,
        initial: u64,
    ) -> Result<Self, String> {
        let (input, requests) = mpsc::channel::<Request>();
        let (replies, output) = mpsc::channel();
        thread::Builder::new()
            .name("score browser".into())
            .spawn(move || {
                let data = Catalog::open(&path).map(Arc::new);
                let mut order = Order::default();
                while let Ok(mut request) = requests.recv() {
                    // A burst of keystrokes should cost at most one additional search.
                    for newer in requests.try_iter() {
                        request = newer;
                    }
                    let (version, mut filter, analysis, restoring) = request;
                    let result = match &data {
                        Err(error) => Err(error.clone()),
                        Ok(data) => {
                            let mut unavailable = None;
                            if restoring && initial == 1 && active.is_none() {
                                filter.account = data.default_player;
                            } else if let Some(key) = active.as_ref()
                                && filter.account.is_none()
                                && restoring
                            {
                                filter.account = data.account_for(key);
                                if filter.account.is_none() && !key.is_empty() {
                                    unavailable = Some(key.clone());
                                }
                            }
                            let (rows, report, error) =
                                match analysis.run(data, &filter, &mut order) {
                                    Ok((rows, report)) => (rows, report, None),
                                    Err(message) => (vec![], Report::default(), Some(message)),
                                };
                            let years = rows
                                .iter()
                                .filter_map(|&i| data.plays[i].date.get(..4)?.parse::<u16>().ok())
                                .map(|year| (year, year))
                                .reduce(|(lo, hi), (year, _)| (lo.min(year), hi.max(year)));
                            Ok(Results {
                                years,
                                data: Arc::clone(data),
                                rows,
                                report,
                                error,
                                account: filter.account,
                                unavailable,
                            })
                        }
                    };
                    if replies.send((version, result)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .map_err(|e| format!("Could not start the library reader. {e}"))?;
        Ok(Self { input, output })
    }
}

pub struct Explorer {
    pub path: PathBuf,
    pub custom: bool,
    pub smoke_test: bool,
    pub startup_retry: Option<bool>,
    pub prefs: Preferences,
    pub analysis: Analysis,
    pub tools: crate::library_tools::LibraryTools,
    pub media: crate::media::Media,
    pub retries: crate::retry::Retries,
    pub desk: crate::ui::Desk,
    initial_player: Option<String>,
    pub filter: Filter,
    pub player_search: String,
    pub romanized: bool,
    pub results: Option<Results>,
    pub failure: Option<String>,
    pub pending: bool,
    pub selection: Option<usize>,
    pub scroll_to: Option<usize>,
    worker: Option<Worker>,
    version: u64,
}

impl Explorer {
    #[cfg(test)]
    pub fn new(path: PathBuf, ctx: &egui::Context) -> Self {
        Self::start(path, ctx, Preferences::default(), true, false)
    }

    pub fn start(
        path: PathBuf,
        ctx: &egui::Context,
        prefs: Preferences,
        custom: bool,
        retry: bool,
    ) -> Self {
        let mut tools = crate::library_tools::LibraryTools::default();
        let home = prefs.path.as_deref().and_then(|p| p.parent());
        let media = if custom {
            crate::media::Media::isolated()
        } else {
            crate::media::Media::from_home(home.map(|p| p.to_owned()))
        };
        tools.set_recovery_folder(&prefs.recovery_folder);
        tools.set_service(media.service());
        let retries = if !custom && let Some(home) = home {
            crate::retry::Retries::load(home.join("retries.json"))
        } else {
            Default::default()
        };
        let mut app = Self {
            initial_player: prefs
                .current
                .as_ref()
                .filter(|s| !s.default_player)
                .map(|s| s.account.clone().unwrap_or_default()),
            analysis: Analysis {
                metric: prefs.metric,
                ..Default::default()
            },
            tools,
            media,
            retries,
            custom,
            smoke_test: false,
            startup_retry: (!custom && prefs.native).then_some(retry),
            desk: crate::ui::Desk::restore(
                !custom && prefs.migration.is_some(),
                prefs.current.as_ref(),
            ),
            player_search: String::new(),
            filter: prefs
                .current
                .as_ref()
                .map(|s| s.filter.clone())
                .unwrap_or_default(),
            romanized: prefs.romanized,
            prefs,
            results: None,
            failure: None,
            pending: false,
            selection: None,
            scroll_to: None,
            version: 0,
            path,
            worker: None,
        };
        if retry {
            app.analysis.page = crate::analysis::Page::Retry;
            app.filter.mode = Some(0);
            app.initial_player = None;
        }
        app.reload(ctx);
        app
    }

    pub fn version_reset(&mut self) {
        self.version = 0;
        self.initial_player = None;
    }

    pub fn reload(&mut self, ctx: &egui::Context) {
        let active = self
            .results
            .as_ref()
            .and_then(|r| {
                self.filter
                    .account
                    .and_then(|i| r.data.players.get(i))
                    .map(|p| p.key.clone())
            })
            .or_else(|| self.initial_player.take());
        self.retries.reset();
        self.analysis.opponent = None;
        self.analysis.drill = None;
        self.desk.reset_catalog(ctx);
        self.media.clear_cards();
        self.worker = None;
        self.results = None;
        self.failure = None;
        self.selection = None;
        // Account indices are scoped to the current import.
        self.filter.account = None;
        match Worker::start(self.path.clone(), ctx.clone(), active, self.version + 1) {
            Ok(worker) => {
                self.worker = Some(worker);
                self.submit();
            }
            Err(err) => self.failure = Some(err),
        }
    }

    pub fn submit(&mut self) {
        self.version += 1;
        self.selection = None;
        if let Some(worker) = &self.worker {
            self.pending = worker
                .input
                .send((
                    self.version,
                    self.filter.clone(),
                    self.analysis.clone(),
                    self.results.is_none(),
                ))
                .is_ok();
            if !self.pending {
                self.failed();
            }
        }
    }

    fn failed(&mut self) {
        self.worker = None;
        self.pending = false;
        self.failure = Some("The library reader stopped. Reload to try again.".into());
    }

    pub fn poll(&mut self) {
        let Some(worker) = &self.worker else {
            return;
        };
        loop {
            match worker.output.try_recv() {
                Ok((version, result)) if version == self.version => {
                    self.pending = false;
                    match result {
                        Ok(r) => {
                            // The previous list can still be clicked while this search is running.
                            self.selection = None;
                            if let Some(missing) = &r.unavailable {
                                let mut saved =
                                    crate::preferences::Search::capture(&self.filter, &r.data);
                                saved.account = Some(missing.clone());
                                let name = self.prefs.keep_unavailable(saved);
                                self.desk.message = Some(format!(
                                    "Player missing or ambiguous. Showing all players. Find “{name}” in Saved searches."
                                ));
                            }
                            self.filter.account = r.account;
                            self.results = Some(r);
                            self.scroll_to = Some(0);
                        }
                        Err(message) => self.failure = Some(message),
                    }
                    return;
                }
                Ok(_) => continue,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.failed();
                    return;
                }
            }
        }
    }
}

impl eframe::App for Explorer {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
        if self.smoke_test {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_preferences();
    }
}
