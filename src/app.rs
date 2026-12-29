//! Application orchestration: tabs, shortcuts, file drops, auto-reload, and dialogs.

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use egui::{Key, Margin, Stroke, ViewportCommand};

use crate::browser;
use crate::document::{self, TabDocument};
use crate::frame;
use crate::instance::{self, Request};
use crate::settings::Settings;
use crate::ui::settings_dialog::{SettingsDialog, SettingsResult};
use crate::ui::sidebar::{self, SidebarAction};
use crate::ui::tabbar::{self, TabAction, TabBarState, TabEntry};
use crate::ui::viewer::{self, SearchState, ViewerAction};
use crate::ui::{chrome, fonts, theme, widgets};
use crate::update::{self, Check, StagedUpdate};

const AUTO_RELOAD_INTERVAL: Duration = Duration::from_millis(800);

pub struct App {
    settings: Settings,
    tabs: Vec<TabDocument>,
    active: usize,
    next_id: u64,
    sidebar_open: bool,
    siblings: Vec<PathBuf>,
    siblings_for: Option<PathBuf>,
    search_open: bool,
    search_query: String,
    search_focus_input: bool,
    search_matches: Vec<usize>,
    search_active: usize,
    search_cache_key: (u64, String, usize),
    settings_dialog: Option<SettingsDialog>,
    notice: Option<(String, Instant)>,
    incoming: Receiver<Request>,
    last_reload_check: Instant,
    update_rx: Receiver<StagedUpdate>,
    update_check: Option<Receiver<Check>>,
    update: Option<StagedUpdate>,
    update_dismissed: bool,
    update_launched: bool,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_files: Vec<PathBuf>,
        initial_notice: Option<String>,
        incoming: Receiver<Request>,
    ) -> Self {
        let settings = Settings::load();
        theme::apply(&cc.egui_ctx, settings.dark_mode);
        fonts::install(&cc.egui_ctx, &settings);
        frame::install(cc);

        let wake_ctx = cc.egui_ctx.clone();
        instance::bind_wake(move || wake_ctx.request_repaint());

        let update_wake = cc.egui_ctx.clone();
        let update_rx = update::start(move || update_wake.request_repaint());

        let mut app = Self {
            settings,
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            sidebar_open: true,
            siblings: Vec::new(),
            siblings_for: None,
            search_open: false,
            search_query: String::new(),
            search_focus_input: false,
            search_matches: Vec::new(),
            search_active: 0,
            search_cache_key: (0, String::new(), 0),
            settings_dialog: None,
            notice: initial_notice.map(|m| (m, Instant::now())),
            incoming,
            last_reload_check: Instant::now(),
            update_rx,
            update_check: None,
            update: None,
            update_dismissed: false,
            update_launched: false,
        };

        for path in initial_files {
            app.open_path(path);
        }
        app
    }

    fn open_path(&mut self, path: PathBuf) {
        let normalized = crate::launch::strip_verbatim(path.canonicalize().unwrap_or(path));
        if let Some(idx) = self.tabs.iter().position(|t| t.path == normalized) {
            self.active = idx;
            self.tabs[idx].reload();
            self.refresh_siblings();
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let doc = TabDocument::open(id, normalized);
        self.tabs.push(doc);
        self.active = self.tabs.len() - 1;
        self.refresh_siblings();
    }

    fn pick_and_open_files(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Markdown", &["md", "markdown", "mkd", "mdown"])
            .add_filter("All files", &["*"]);
        if let Some(dir) = self.active_tab().and_then(|t| t.path.parent()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(paths) = dialog.pick_files() {
            for path in paths {
                self.open_path(path);
            }
        }
    }

    fn active_tab(&self) -> Option<&TabDocument> {
        self.tabs.get(self.active)
    }

    fn active_tab_mut(&mut self) -> Option<&mut TabDocument> {
        self.tabs.get_mut(self.active)
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active = 0;
            self.siblings.clear();
            self.siblings_for = None;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
            self.refresh_siblings();
        } else if index <= self.active && self.active > 0 {
            self.active -= 1;
            self.refresh_siblings();
        }
    }

    fn refresh_siblings(&mut self) {
        let parent = self
            .active_tab()
            .and_then(|t| t.path.parent().map(PathBuf::from));
        if parent != self.siblings_for {
            self.siblings = self
                .active_tab()
                .map(|t| document::sibling_markdown_files(&t.path))
                .unwrap_or_default();
            self.siblings_for = parent;
        }
    }

    fn set_notice(&mut self, message: String) {
        self.notice = Some((message, Instant::now()));
    }

    fn drain_incoming(&mut self, ctx: &egui::Context) {
        let mut received = false;
        while let Ok(req) = self.incoming.try_recv() {
            received = true;
            match req {
                Request::Focus => {}
                Request::Open(path) => self.open_path(path),
                Request::Notice(msg) => self.set_notice(msg),
            }
        }
        if received {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
    }

    fn handle_file_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .filter(|p| p.is_file())
                .collect()
        });
        for path in dropped {
            self.open_path(path);
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let (ctrl, shift, wheel_y) = ctx.input(|i| {
            (
                i.modifiers.ctrl || i.modifiers.command,
                i.modifiers.shift,
                i.smooth_scroll_delta.y,
            )
        });

        // Ctrl + Wheel zoom
        if ctrl && wheel_y.abs() > 0.1 {
            let delta = if wheel_y > 0.0 { 1.0 } else { -1.0 };
            self.adjust_font_size(delta);
        }

        if ctrl && ctx.input(|i| i.key_pressed(Key::O)) {
            self.pick_and_open_files();
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::W)) && !self.tabs.is_empty() {
            self.close_tab(self.active);
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::B)) {
            self.sidebar_open = !self.sidebar_open;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::F)) && !self.tabs.is_empty() {
            self.search_open = true;
            self.search_focus_input = true;
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::U))
            && let Some(tab) = self.active_tab_mut()
        {
            tab.show_source = !tab.show_source;
        }
        if (ctx.input(|i| i.key_pressed(Key::F5))
            || (ctrl && ctx.input(|i| i.key_pressed(Key::R))))
            && let Some(tab) = self.active_tab_mut()
        {
            tab.reload();
            self.set_notice("再読込しました".to_owned());
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Tab)) && self.tabs.len() > 1 {
            if shift {
                self.active = if self.active == 0 {
                    self.tabs.len() - 1
                } else {
                    self.active - 1
                };
            } else {
                self.active = (self.active + 1) % self.tabs.len();
            }
            self.refresh_siblings();
        }
        if ctrl && (ctx.input(|i| i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals))) {
            self.adjust_font_size(1.0);
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Minus)) {
            self.adjust_font_size(-1.0);
        }
        if ctrl && ctx.input(|i| i.key_pressed(Key::Num0)) {
            self.settings.font_size = Settings::default().font_size;
            let _ = self.settings.save();
        }
        if self.search_open && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.search_open = false;
            self.search_query.clear();
            self.search_matches.clear();
        }
    }

    fn adjust_font_size(&mut self, delta: f32) {
        let next = (self.settings.font_size + delta).clamp(
            *Settings::FONT_SIZE_RANGE.start(),
            *Settings::FONT_SIZE_RANGE.end(),
        );
        if (next - self.settings.font_size).abs() > f32::EPSILON {
            self.settings.font_size = next;
            let _ = self.settings.save();
        }
    }

    fn check_auto_reload(&mut self, ctx: &egui::Context) {
        if !self.settings.auto_reload || self.tabs.is_empty() {
            return;
        }
        ctx.request_repaint_after(AUTO_RELOAD_INTERVAL);
        if self.last_reload_check.elapsed() < AUTO_RELOAD_INTERVAL {
            return;
        }
        self.last_reload_check = Instant::now();
        if let Some(tab) = self.active_tab_mut()
            && tab.reload_if_changed()
        {
            self.search_cache_key.0 = 0;
        }
    }

    fn update_search_matches(&mut self) {
        let Some(tab) = self.active_tab() else {
            self.search_matches.clear();
            return;
        };
        let key = (tab.id, self.search_query.clone(), tab.source.len());
        if key != self.search_cache_key {
            self.search_matches = tab.parsed.matching_blocks(&self.search_query);
            self.search_active = 0;
            self.search_cache_key = key;
            if let Some(&first) = self.search_matches.first()
                && let Some(tab_mut) = self.active_tab_mut()
            {
                tab_mut.scroll_to_block = Some(first);
            }
        }
    }

    fn step_search(&mut self, forward: bool) {
        if self.search_matches.is_empty() {
            return;
        }
        if forward {
            self.search_active = (self.search_active + 1) % self.search_matches.len();
        } else if self.search_active == 0 {
            self.search_active = self.search_matches.len() - 1;
        } else {
            self.search_active -= 1;
        }
        let target = self.search_matches[self.search_active];
        if let Some(tab) = self.active_tab_mut() {
            tab.scroll_to_block = Some(target);
        }
    }

    fn handle_link(&mut self, url: &str) {
        if let Some(anchor) = url.strip_prefix('#') {
            if let Some(tab) = self.active_tab_mut()
                && let Some(block_idx) = tab.parsed.find_anchor(anchor)
            {
                tab.scroll_to_block = Some(block_idx);
            }
            return;
        }
        if browser::is_http(url) {
            if let Err(err) = browser::open(url) {
                self.set_notice(err);
            }
            return;
        }
        if let Some(path) = self.active_tab().and_then(|t| t.resolve_relative(url)) {
            if document::is_markdown_path(&path) {
                self.open_path(path);
                if let Some((_, frag)) = url.split_once('#')
                    && let Some(tab) = self.active_tab_mut()
                    && let Some(block_idx) = tab.parsed.find_anchor(frag)
                {
                    tab.scroll_to_block = Some(block_idx);
                }
            } else {
                self.set_notice(format!("Markdown 以外のファイルです: {}", path.display()));
            }
        } else {
            self.set_notice(format!("リンク先が見つかりません: {url}"));
        }
    }

    fn update_window_title(&self, ctx: &egui::Context) {
        let title = match self.active_tab() {
            Some(tab) => format!("{} - IkMdView", tab.title),
            None => "IkMdView".to_owned(),
        };
        ctx.send_viewport_cmd(ViewportCommand::Title(title));
    }

    fn poll_update(&mut self) {
        if self.update.is_none()
            && let Ok(staged) = self.update_rx.try_recv()
        {
            self.update = Some(staged);
        }
        let Some(rx) = &self.update_check else {
            return;
        };
        let Ok(check) = rx.try_recv() else {
            return;
        };
        self.update_check = None;
        #[cfg(debug_assertions)]
        let (message, ready) = match check {
            Check::Skipped => ("デバッグビルドでは確認しません".to_owned(), false),
        };
        #[cfg(not(debug_assertions))]
        let (message, ready) = match check {
            Check::UpToDate => match &self.update {
                Some(update) => (
                    format!(
                        "IkMdView {} があります。Ver.Up で更新します",
                        update.version
                    ),
                    true,
                ),
                None => ("最新です".to_owned(), false),
            },
            Check::Ready(staged) => {
                let version = staged.version.clone();
                if self.update.is_none() {
                    self.update = Some(staged);
                }
                (
                    format!("IkMdView {version} があります。Ver.Up で更新します"),
                    true,
                )
            }
            Check::Failed => ("確認できませんでした".to_owned(), false),
        };
        if let Some(dialog) = &mut self.settings_dialog {
            dialog.finish_update_check(message, ready);
        }
    }

    fn request_update_check(&mut self, ctx: &egui::Context) {
        if self.update_check.is_some() {
            return;
        }
        let wake = ctx.clone();
        self.update_check = Some(update::check_now(move || wake.request_repaint()));
    }

    fn apply_update(&mut self, ctx: &egui::Context) {
        if self.update_launched {
            return;
        }
        let Some(staged) = self.update.clone() else {
            return;
        };
        match update::apply(&staged) {
            Ok(()) => {
                self.update_launched = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Err(err) => {
                self.set_notice(format!("更新を開始できません: {err}"));
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        frame::enforce();
        self.drain_incoming(&ctx);
        self.handle_file_drops(&ctx);
        self.handle_shortcuts(&ctx);
        self.check_auto_reload(&ctx);
        self.poll_update();
        self.update_window_title(&ctx);

        // Expire transient notice after 3 seconds
        if let Some((_, at)) = &self.notice
            && at.elapsed() > Duration::from_secs(3)
        {
            self.notice = None;
        }

        let p = theme::palette(self.settings.dark_mode);

        // 1. Tab bar
        let tab_entries: Vec<TabEntry<'_>> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| TabEntry {
                id: t.id,
                title: &t.title,
                tooltip: t.path.to_str().unwrap_or(&t.title),
                active: i == self.active,
                has_error: t.error.is_some(),
            })
            .collect();
        let bar_state = TabBarState {
            sidebar_open: self.sidebar_open,
            search_open: self.search_open,
            show_source: self.active_tab().is_some_and(|t| t.show_source),
            has_active: !self.tabs.is_empty(),
            tabs: &tab_entries,
        };
        if let Some(action) = tabbar::show(ui, p, &bar_state) {
            match action {
                TabAction::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
                TabAction::Select(i) => {
                    self.active = i;
                    self.refresh_siblings();
                }
                TabAction::Close(i) => self.close_tab(i),
                TabAction::Reorder { from, to } => {
                    if from < self.tabs.len() && to < self.tabs.len() {
                        let tab = self.tabs.remove(from);
                        self.tabs.insert(to, tab);
                        self.active = to;
                    }
                }
                TabAction::OpenFile => self.pick_and_open_files(),
                TabAction::ToggleSearch => {
                    self.search_open = !self.search_open;
                    if self.search_open {
                        self.search_focus_input = true;
                    } else {
                        self.search_query.clear();
                        self.search_matches.clear();
                    }
                }
                TabAction::ToggleSource => {
                    if let Some(tab) = self.active_tab_mut() {
                        tab.show_source = !tab.show_source;
                    }
                }
                TabAction::Reload => {
                    if let Some(tab) = self.active_tab_mut() {
                        tab.reload();
                        self.set_notice("再読込しました".to_owned());
                    }
                }
                TabAction::OpenSettings => {
                    self.settings_dialog = Some(SettingsDialog::new(&self.settings));
                }
            }
        }

        // 2. Sidebar
        if self.sidebar_open && !self.tabs.is_empty() {
            let headings = self
                .active_tab()
                .map(|t| t.parsed.headings.as_slice())
                .unwrap_or(&[]);
            let active_path = self.active_tab().map(|t| t.path.as_path());
            if let Some(action) = sidebar::show(ui, p, headings, &self.siblings, active_path) {
                match action {
                    SidebarAction::JumpToBlock(idx) => {
                        if let Some(tab) = self.active_tab_mut() {
                            tab.show_source = false;
                            tab.scroll_to_block = Some(idx);
                        }
                    }
                    SidebarAction::OpenFile(path) => self.open_path(path),
                }
            }
        }

        // 3. Main viewer panel
        if self.search_open {
            self.update_search_matches();
        }
        let focused_match = if self.search_open {
            self.search_matches.get(self.search_active).copied()
        } else {
            None
        };

        let mut viewer_action = None;
        let mut apply_update_now = false;
        let central_frame = egui::Frame::NONE.fill(p.bg);
        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ui, |ui| {
                if !self.update_dismissed
                    && !self.update_launched
                    && let Some(staged) = &self.update
                {
                    let version = staged.version.clone();
                    let banner = egui::Frame::NONE
                        .fill(p.surface)
                        .inner_margin(Margin::symmetric(12, 6))
                        .stroke(Stroke::new(1.0, p.accent));
                    banner.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "IkMdView {version} が利用できます"
                                ))
                                .size(12.5)
                                .color(p.text),
                            );
                            if widgets::primary_button(ui, p, "Ver.Up").clicked() {
                                apply_update_now = true;
                            }
                            if widgets::flat_button(ui, "今はしない").clicked() {
                                self.update_dismissed = true;
                            }
                        });
                    });
                }

                if let Some((msg, _)) = &self.notice {
                    let banner = egui::Frame::NONE
                        .fill(p.surface)
                        .inner_margin(Margin::symmetric(12, 6))
                        .stroke(Stroke::new(1.0, p.border));
                    banner.show(ui, |ui| {
                        ui.label(egui::RichText::new(msg).size(12.5).color(p.text));
                    });
                }

                if self.search_open && !self.tabs.is_empty() {
                    let mut search_state = SearchState {
                        open: self.search_open,
                        query: &mut self.search_query,
                        focus_input: &mut self.search_focus_input,
                        match_blocks: &self.search_matches,
                        active_match: self.search_active,
                    };
                    if let Some(act) = viewer::show_search_bar(ui, p, &mut search_state) {
                        viewer_action = Some(act);
                    }
                }

                if let Some(tab) = self.tabs.get_mut(self.active) {
                    let query = if self.search_open {
                        self.search_query.as_str()
                    } else {
                        ""
                    };
                    if let Some(act) = viewer::show_document(
                        ui,
                        p,
                        tab,
                        self.settings.font_size,
                        self.settings.max_width,
                        query,
                        focused_match,
                    ) {
                        viewer_action = Some(act);
                    }
                } else if let Some(act) = viewer::show_welcome(ui, p) {
                    viewer_action = Some(act);
                }

                chrome::resize_borders(ui);
            });

        if let Some(act) = viewer_action {
            match act {
                ViewerAction::OpenFile => self.pick_and_open_files(),
                ViewerAction::OpenLink(url) => self.handle_link(&url),
                ViewerAction::CopyText(text) => {
                    ctx.copy_text(text);
                    self.set_notice("クリップボードにコピーしました".to_owned());
                }
                ViewerAction::SearchNext => self.step_search(true),
                ViewerAction::SearchPrev => self.step_search(false),
                ViewerAction::CloseSearch => {
                    self.search_open = false;
                    self.search_query.clear();
                    self.search_matches.clear();
                }
            }
        }

        if apply_update_now {
            self.apply_update(&ctx);
        }

        // 4. Settings dialog
        let mut settings_action = None;
        if let Some(dialog) = &mut self.settings_dialog {
            settings_action = dialog.show(&ctx, p);
        }
        if let Some(result) = settings_action {
            match result {
                SettingsResult::Save(new_settings) => {
                    let font_changed = new_settings.font_path != self.settings.font_path;
                    let theme_changed = new_settings.dark_mode != self.settings.dark_mode;
                    self.settings = new_settings;
                    if let Err(err) = self.settings.save() {
                        self.set_notice(format!("設定を保存できません: {err}"));
                    }
                    if theme_changed {
                        theme::apply(&ctx, self.settings.dark_mode);
                    }
                    if font_changed {
                        fonts::install(&ctx, &self.settings);
                    }
                    self.settings_dialog = None;
                }
                SettingsResult::Close => {
                    self.settings_dialog = None;
                }
                SettingsResult::CheckUpdate => {
                    self.request_update_check(&ctx);
                }
                SettingsResult::ApplyUpdate => {
                    self.settings_dialog = None;
                    self.apply_update(&ctx);
                }
            }
        }
    }
}
