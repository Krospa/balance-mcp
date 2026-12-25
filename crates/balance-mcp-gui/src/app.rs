//! The window's state and what happens when something is clicked.

use std::path::PathBuf;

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
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            language: Language::of_system(),
            runs: 5_000,
            animate: true,
            last: None,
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
    Open(PathBuf),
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
            Self::PickFile | Self::Open(_) | Self::Sample(_) | Self::New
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
        Self {
            prefs,
            document,
            seed: 42,
            policy: None,
            tab: Tab::Results,
            king: King::new(),
            liquid: Liquid::new(),
            light: Light::default(),
            now: None,
            baseline: None,
            took: 0.0,
            findings: Findings::default(),
            notice,
            actions: vec![Action::Run],
            view: crate::views::ViewState::default(),
            revision: 0,
            jobs: Jobs::new(),
            simulating: None,
            simulate_again: false,
            analysing: None,
            king_is_out: false,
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
        let dropped = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf()));
        if let Some(path) = dropped {
            self.actions.push(Action::Open(path));
        }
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
            Action::Open(path) => self.show(Document::open(&path)?),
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
        self.king.depart(ctx.input(|i| i.time));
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
