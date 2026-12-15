use crate::{
    catalog::Catalog,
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
    pub error: Option<String>,
    pub account: Option<usize>,
}

type Request = (u64, Filter);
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
                    let (version, mut filter) = request;
                    let result = match &data {
                        Err(error) => Err(error.clone()),
                        Ok(data) => {
                            if version == 1 {
                                filter.account = data.default_player;
                            } else if let Some(key) = active.as_ref()
                                && filter.account.is_none()
                                && version == initial
                            {
                                filter.account = data.players.iter().position(|p| p.key == *key);
                            }
                            let (rows, error) = match order.matching(data, &filter) {
                                Ok(rows) => (rows, None),
                                Err(message) => (vec![], Some(message)),
                            };
                            Ok(Results {
                                data: Arc::clone(data),
                                rows,
                                error,
                                account: filter.account,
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
    pub fn new(path: PathBuf, ctx: &egui::Context) -> Self {
        let mut app = Self {
            player_search: String::new(),
            filter: Filter::default(),
            romanized: true,
            results: None,
            failure: None,
            pending: false,
            selection: None,
            scroll_to: None,
            version: 0,
            path,
            worker: None,
        };
        app.reload(ctx);
        app
    }

    pub fn reload(&mut self, ctx: &egui::Context) {
        let active = self.results.as_ref().and_then(|r| {
            self.filter
                .account
                .and_then(|i| r.data.players.get(i))
                .map(|p| p.key.clone())
        });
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
                .send((self.version, self.filter.clone()))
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
    }
}
