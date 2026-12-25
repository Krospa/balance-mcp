//! The window's state and what happens when something is clicked.

use std::path::{Path, PathBuf};

use anyhow::Result;
use balance_mcp_core::{
    ItemImpacts, PolicyTable, Sensitivity, Settings, Suggestions, Trace, Verdict,
};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use serde::{Deserialize, Serialize};

use crate::builder::{Builder, Finish};
use crate::document::Document;
use crate::jobs::{Done, Jobs, Measured, Outcome, Task};
use crate::king::{King, Mood};
use crate::liquid::Liquid;
use crate::quips::Trip;
use crate::soft::{self, Light};
use crate::text::{Language, Text};

/// What is remembered between sessions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub language: Language,
    pub runs: usize,
    pub animate: bool,
    pub last: Option<PathBuf>,
    /// The colours behind the king.
    pub colours: usize,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            language: Language::of_system(),
            runs: 5_000,
            animate: true,
            last: None,
            colours: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Results,
    Items,
    Policies,
    Sensitivity,
    Suggest,
    Run,
}

/// Something the user asked for. Collected while drawing, done afterwards.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    PickFile,
    /// Open what was dropped on the window, with a splash.
    Drop(PathBuf),
    Sample(&'static str),
    Save,
    SaveAs,
    Set(String, f64),
    Reset,
    Adopt(Vec<(String, f64)>),
    /// Simulate and send the king.
    Run,
    /// Simulate again because a setting changed.
    Refresh,
    Analyse(Task),
    New,
    Edit,
}

impl Action {
    /// Whether it would throw away changes that are not saved.
    fn replaces_document(&self) -> bool {
        matches!(
            self,
            Self::PickFile | Self::Drop(_) | Self::Sample(_) | Self::New
        )
    }
}

/// An analysis and the state of the numbers it was made for.
#[derive(Debug)]
pub struct Finding<T> {
    pub value: T,
    pub revision: u64,
}

#[derive(Debug, Default)]
pub struct Findings {
    pub items: Option<Finding<ItemImpacts>>,
    pub policies: Option<Finding<PolicyTable>>,
    pub sensitivity: Option<Finding<Sensitivity>>,
    pub suggestions: Option<Finding<Suggestions>>,
    pub trace: Option<Finding<Trace>>,
}

#[derive(Debug, Clone, Copy)]
struct Running {
    ticket: u64,
    revision: u64,
}

#[derive(Debug)]
pub enum Notice {
    Good(String),
    Bad(String),
}

pub struct App {
    pub prefs: Prefs,
    pub document: Document,
    pub seed: u64,
    pub policy: Option<String>,
    pub tab: Tab,
    pub king: King,
    pub liquid: Liquid,
    light: Light,
    /// Results for the numbers as they are now, or were a moment ago.
    pub now: Option<Box<Measured>>,
    /// Results for the saved numbers.
    pub baseline: Option<Box<Measured>>,
    pub took: f64,
    pub findings: Findings,
    pub notice: Option<Notice>,
    /// The warning about the closed shop was clicked away.
    pub warning_is_read: bool,
    pub actions: Vec<Action>,
    pub view: crate::views::ViewState,
    /// Grows with every change of a number or setting.
    pub revision: u64,
    jobs: Jobs,
    simulating: Option<Running>,
    /// Numbers changed while a simulation was running.
    simulate_again: bool,
    analysing: Option<Running>,
    king_is_out: bool,
    pub trip: Trip,
    baseline_is_old: bool,
    builder: Option<Builder>,
    waiting_for_consent: Option<Action>,
    next_file_check: f64,
}

impl App {
    /// Opens `file`, else the last file, else the first sample.
    pub fn new(prefs: Prefs, file: Option<PathBuf>) -> Self {
        let mut notice = None;
        let mut document = None;
        if let Some(path) = &file {
            match Document::open(path) {
                Ok(opened) => document = Some(opened),
                Err(error) => notice = Some(Notice::Bad(format!("{error:#}"))),
            }
        } else if let Some(path) = &prefs.last {
            // It may have been moved since; that is no reason to complain.
            document = Document::open(path).ok();
        }
        #[allow(clippy::expect_used)] // Covered by a test.
        let document = document
            .unwrap_or_else(|| Document::sample("survivor").expect("the sample is a valid model"));
        let liquid = Liquid::new(prefs.colours);
        Self {
            prefs,
            document,
            seed: 42,
            policy: None,
            tab: Tab::Results,
            king: King::new(),
            liquid,
            light: Light::default(),
            now: None,
            baseline: None,
            took: 0.0,
            findings: Findings::default(),
            notice,
            warning_is_read: false,
            actions: vec![Action::Run],
            view: crate::views::ViewState::default(),
            revision: 0,
            jobs: Jobs::new(),
            simulating: None,
            simulate_again: false,
            analysing: None,
            king_is_out: false,
            trip: Trip::start(0.0),
            baseline_is_old: true,
            builder: None,
            waiting_for_consent: None,
            next_file_check: 0.0,
        }
    }

    pub fn text(&self) -> &'static Text {
        self.prefs.language.text()
    }

    pub fn is_analysing(&self) -> bool {
        self.analysing.is_some()
    }

    pub fn is_testing(&self) -> bool {
        self.king_is_out || self.now.is_none()
    }

    /// Overall verdict for the numbers on screen.
    pub fn verdict(&self) -> Option<Verdict> {
        self.now.as_ref().and_then(|m| m.report.verdict)
    }

    fn settings(&self) -> Settings {
        Settings {
            runs: self.prefs.runs,
            seed: self.seed,
            policy: self.policy.clone(),
        }
    }

    /// Draws the window and does what was asked for.
    pub fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let time = ctx.input(|i| i.time);
        let done: Vec<Done> = self.jobs.finished().collect();
        for done in done {
            self.receive(done, &ctx);
        }
        self.watch_file(time);
        self.read_input(&ctx);

        soft::set_enabled(&ctx, self.prefs.animate);
        self.title_bar(ui);
        self.stage(ui);
        self.notice_bar(ui);
        self.numbers_panel(ui);
        self.center(ui);
        self.dialogs(&ctx);
        self.light.shine(&ctx);
        crate::titlebar::resize_edges(&ctx);

        for action in std::mem::take(&mut self.actions) {
            self.perform(action, &ctx);
        }
        // Wakes up to look at the file even if nothing moves.
        ctx.request_repaint_after(std::time::Duration::from_millis(1000));
    }

    fn read_input(&mut self, ctx: &egui::Context) {
        if self.builder.is_some() || self.waiting_for_consent.is_some() {
            return;
        }
        let pressed = |key| {
            let shortcut = KeyboardShortcut::new(Modifiers::COMMAND, key);
            ctx.input_mut(|i| i.consume_shortcut(&shortcut))
        };
        if pressed(Key::O) {
            self.actions.push(Action::PickFile);
        }
        if pressed(Key::S) {
            self.actions.push(Action::Save);
        }
        if pressed(Key::R) || ctx.input(|i| i.key_pressed(Key::F5)) {
            self.actions.push(Action::Run);
        }
        let mut dropped: Vec<PathBuf> = ctx.input(|i| {
            let files = i.raw.dropped_files.iter();
            files.map(|f| f.path().to_path_buf()).collect()
        });
        // A model among other files is what was meant.
        dropped.sort_by_key(|path| !is_model(path));
        if let Some(path) = dropped.into_iter().next() {
            self.actions.push(Action::Drop(path));
        }
    }

    /// Whether a file is held over the window, and if so, whether it can be opened.
    pub fn held_file(&self, ctx: &egui::Context) -> Option<bool> {
        if self.builder.is_some() || self.waiting_for_consent.is_some() {
            return None;
        }
        ctx.input(|i| {
            let files = &i.raw.hovered_files;
            // Without a name there is no reason to doubt it.
            let can_open = |f: &egui::HoveredFile| f.path.as_deref().is_none_or(is_model);
            (!files.is_empty()).then(|| files.iter().any(can_open))
        })
    }

    fn watch_file(&mut self, time: f64) {
        if time < self.next_file_check {
            return;
        }
        self.next_file_check = time + 1.0;
        if self.document.is_outdated() {
            let text = self.text();
            self.notice = Some(match self.document.reload() {
                Ok(()) => {
                    self.changed_file();
                    Notice::Good(text.file_changed.into())
                }
                Err(error) => Notice::Bad(format!("{} {error:#}", text.file_broken)),
            });
        }
    }

    /// The saved version is a different one now.
    fn changed_file(&mut self) {
        let known = |p: &String| self.document.about.policies.contains(p);
        self.policy = self.policy.take().filter(known);
        self.baseline_is_old = true;
        self.actions.push(Action::Refresh);
    }

    fn show(&mut self, document: Document) {
        self.document = document;
        self.prefs.last.clone_from(&self.document.path);
        self.findings = Findings::default();
        self.view = crate::views::ViewState::default();
        self.tab = Tab::Results;
        (self.now, self.baseline, self.policy) = (None, None, None);
        self.notice = None;
        self.warning_is_read = false;
        self.changed_file();
        self.actions.push(Action::Run);
    }

    fn perform(&mut self, action: Action, ctx: &egui::Context) {
        if action.replaces_document() && self.document.is_edited() {
            self.waiting_for_consent = Some(action);
            return;
        }
        if let Err(error) = self.try_to(action, ctx) {
            self.notice = Some(Notice::Bad(format!("{error:#}")));
        }
    }

    fn try_to(&mut self, action: Action, ctx: &egui::Context) -> Result<()> {
        let text = self.text();
        match action {
            Action::PickFile => {
                if let Some(path) = self.file_dialog().pick_file() {
                    self.show(Document::open(&path)?);
                }
            }
            Action::Drop(path) => {
                anyhow::ensure!(is_model(&path), text.only_json);
                self.show(Document::open(&path)?);
                // Only some systems tell where it fell.
                self.liquid.splash(ctx.input(|i| i.pointer.latest_pos()));
                self.prefs.colours = self.liquid.colours();
            }
            Action::Sample(name) => self.show(Document::sample(name)?),
            Action::Save if self.document.path.is_none() => self.save_as()?,
            Action::Save => {
                if self.document.is_edited() {
                    let backup = self.document.save()?;
                    self.notice = Some(Notice::Good(format!("{} {backup}", text.saved_backup)));
                    self.changed_file();
                }
            }
            Action::SaveAs => self.save_as()?,
            Action::Set(path, value) => {
                self.document.set(&path, value);
                self.changed_numbers(ctx)?;
            }
            Action::Reset => {
                self.document.reset();
                self.changed_numbers(ctx)?;
            }
            Action::Adopt(changes) => {
                self.document.adopt(changes);
                self.tab = Tab::Results;
                self.changed_numbers(ctx)?;
            }
            Action::Refresh => {
                self.baseline_is_old = true;
                self.changed_numbers(ctx)?;
            }
            Action::Run => {
                self.send_king(ctx);
                self.simulate(ctx)?;
            }
            Action::Analyse(task) => self.analyse(task, ctx)?,
            Action::New => self.builder = Some(Builder::choose_template()),
            Action::Edit => self.builder = Some(Builder::edit(&self.document.edited()?)?),
        }
        Ok(())
    }

    fn file_dialog(&self) -> rfd::FileDialog {
        let dialog = rfd::FileDialog::new().add_filter(self.text().model_files, &["json"]);
        match self.document.path.as_ref().and_then(|p| p.parent()) {
            Some(folder) => dialog.set_directory(folder),
            None => dialog,
        }
    }

    fn save_as(&mut self) -> Result<()> {
        let dialog = self.file_dialog().set_file_name(&self.document.title);
        if let Some(path) = dialog.save_file() {
            self.document.save_as(&path)?;
            self.prefs.last = Some(path);
            self.notice = Some(Notice::Good(self.text().saved_new.into()));
            self.changed_file();
        }
        Ok(())
    }

    fn changed_numbers(&mut self, ctx: &egui::Context) -> Result<()> {
        self.revision += 1;
        self.simulate(ctx)
    }

    fn send_king(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.king.depart(now);
        self.trip = Trip::start(now);
        self.king_is_out = true;
    }

    /// One simulation at a time. While a slider moves, only the latest value
    /// matters, so the values in between are skipped.
    fn simulate(&mut self, ctx: &egui::Context) -> Result<()> {
        if self.simulating.is_some() {
            self.simulate_again = true;
            return Ok(());
        }
        let baseline = self
            .baseline_is_old
            .then(|| self.document.original().to_string());
        self.baseline_is_old = false;
        self.simulating = Some(self.start(Task::Simulate { baseline }, ctx)?);
        Ok(())
    }

    fn analyse(&mut self, task: Task, ctx: &egui::Context) -> Result<()> {
        if self.analysing.is_none() {
            // A single run is replayed at once, so nobody has to travel for it.
            if !matches!(task, Task::Inspect { .. }) {
                self.send_king(ctx);
            }
            self.analysing = Some(self.start(task, ctx)?);
        }
        Ok(())
    }

    fn start(&mut self, task: Task, ctx: &egui::Context) -> Result<Running> {
        let text = self.document.edited()?;
        let settings = self.settings();
        let ctx = ctx.clone();
        let ticket = self
            .jobs
            .start(task, text, settings, move || ctx.request_repaint());
        let revision = self.revision;
        Ok(Running { ticket, revision })
    }

    fn receive(&mut self, done: Done, ctx: &egui::Context) {
        let is = |running: Option<Running>| running.is_some_and(|r| r.ticket == done.ticket);
        let revision = if is(self.simulating) {
            self.simulating = None;
            if std::mem::take(&mut self.simulate_again)
                && let Err(error) = self.simulate(ctx)
            {
                self.notice = Some(Notice::Bad(format!("{error:#}")));
            }
            self.revision
        } else if is(self.analysing) {
            self.analysing.take().map_or(0, |r| r.revision)
        } else {
            return;
        };
        match done.outcome {
            Ok(outcome) => self.keep(outcome, revision, done.took.as_secs_f64()),
            Err(error) => self.notice = Some(Notice::Bad(error)),
        }
        let at_work = self.analysing.is_some() || self.simulating.is_some();
        if self.king_is_out && !at_work {
            self.king_is_out = false;
            self.king.arrive(match self.verdict() {
                Some(Verdict::Pass) => Mood::Proud,
                Some(Verdict::Fail) => Mood::Weary,
                _ => Mood::Neutral,
            });
        }
    }

    fn keep(&mut self, outcome: Outcome, revision: u64, took: f64) {
        let found = &mut self.findings;
        match outcome {
            Outcome::Simulated { now, baseline } => {
                self.now = Some(now);
                self.took = took;
                if baseline.is_some() {
                    self.baseline = baseline;
                }
                self.view.forget_charts();
            }
            Outcome::Items(value) => found.items = Some(Finding { value, revision }),
            Outcome::Policies(value) => found.policies = Some(Finding { value, revision }),
            Outcome::Sensitivity(value) => found.sensitivity = Some(Finding { value, revision }),
            Outcome::Suggest(value) => {
                found.suggestions = Some(Finding {
                    value: *value,
                    revision,
                });
            }
            Outcome::Inspect(value) => {
                found.trace = Some(Finding {
                    value: *value,
                    revision,
                })
            }
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        let text = self.text();
        if let Some(builder) = &mut self.builder {
            match builder.show(ctx, text) {
                None => {}
                Some(Finish::Cancel) => self.builder = None,
                Some(Finish::New { title, text }) => {
                    self.builder = None;
                    match Document::parse(title, text) {
                        Ok(document) => self.show(document),
                        Err(error) => self.notice = Some(Notice::Bad(format!("{error:#}"))),
                    }
                }
                Some(Finish::Edited(new)) => {
                    self.builder = None;
                    self.notice = Some(match self.document.rewrite(new) {
                        Ok(backup) => {
                            self.changed_file();
                            Notice::Good(match backup {
                                Some(name) => format!("{} {name}", text.saved_backup),
                                None => text.unsaved.into(),
                            })
                        }
                        Err(error) => Notice::Bad(format!("{error:#}")),
                    });
                }
            }
        }
        if let Some(action) = self.waiting_for_consent.clone() {
            let modal = crate::theme::dialog(ctx, "consent").show(ctx, |ui| {
                ui.set_max_width(340.0);
                ui.heading(text.leave_title);
                ui.label(text.leave_body);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(text.discard).clicked() {
                        self.document.reset();
                        self.actions.push(action);
                        ui.close();
                    }
                    if ui.button(text.cancel).clicked() {
                        ui.close();
                    }
                });
            });
            if modal.should_close() {
                self.waiting_for_consent = None;
            }
        }
    }
}

fn is_model(path: &Path) -> bool {
    path.extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("json"))
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, eframe::APP_KEY, &self.prefs);
    }
}

#[cfg(test)]
mod tests;
