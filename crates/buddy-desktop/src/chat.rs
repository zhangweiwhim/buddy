use crate::config::{self, Config, Preset, Provider, PRESETS};
use crate::i18n::{self, Lang, Strings};
use crate::llm::{ChatMessage, LlmChunk, LlmClient, Role};
use crate::pet::{MoodColors, PetStyleDisplay};
use crate::sounds::{Sfx, Sounds};
use crate::store::{Persona, SearchHit, SessionMeta, Store};
use crate::tts::Tts;
use chrono::TimeZone;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};
use crate::theme;
use eframe::egui::{
    self, Color32, ComboBox, Context, FontId, Key, RichText, Stroke, Ui, Vec2,
};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct Message {
    pub from_user: bool,
    pub text: String,
    pub greeting: bool,
    pub pending: bool,
    pub created_at: i64,
    pub appeared_at: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Chat,
    Settings,
    Search,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SettingsTab {
    Appearance,
    Llm,
    Persona,
    Behavior,
    About,
}

enum SessionAction {
    Switch(String),
    New,
    Rename,
    Delete,
    TogglePin,
    EditTag,
}

pub struct Chat {
    pub messages: Vec<Message>,
    pub input: String,
    pub focus_next: bool,
    pub close_requested: bool,
    pub mode: Mode,
    settings_tab: SettingsTab,
    pub settings_status: Option<(String, Instant)>,
    regen_request: Option<usize>,
    md_cache: CommonMarkCache,

    // session management
    sessions: Vec<SessionMeta>,
    active_session_id: Option<String>,
    rename_buffer: Option<String>,

    // background auto-naming task
    naming_task: Option<NamingTask>,
    // sessions awaiting auto-naming, drained one at a time when `naming_task`
    // is free (a single naming worker runs at once).
    pending_names: Vec<String>,

    // cross-session search
    search_query: String,
    search_results: Vec<SearchHit>,
    search_focus_next: bool,

    // persona cache (rehydrated from DB)
    personas: Vec<Persona>,
    /// Local edit buffer for the persona being viewed in Settings → Persona.
    persona_edit_buf: Option<Persona>,

    streaming_char_acc: usize,
    /// The session that owns the currently in-flight streaming reply (captured
    /// at dispatch). Lets a reply finish into the right session even if the user
    /// switches sessions mid-stream.
    in_flight_session: Option<String>,
    /// Full text accumulated for the in-flight reply, independent of the live
    /// pending bubble — so the reply can still be persisted if the user
    /// navigates away (which clears the visible message).
    streaming_buf: String,
    /// Set when the user clicks "Clear history": the in-memory clear happens
    /// immediately, but the DB delete is deferred to `show()` where the Store is
    /// in scope (render_tab_about has no Store) — otherwise the DB keeps the rows
    /// and the history reappears on the next session switch / restart.
    pending_clear_history: bool,

    tag_filter: String,
    tag_edit_buf: Option<String>,
    /// Whether the "no LLM configured" onboarding hint has been shown this run,
    /// so a BYOK newcomer is pointed at Settings once without nagging.
    api_hint_shown: bool,
    /// Background "Test connection" probe: `Some` while in flight; `test_msg`
    /// holds the last result and persists until the next test.
    test_rx: Option<mpsc::Receiver<Result<(), String>>>,
    /// Last probe result: (success, localized message). The bool drives the
    /// color so it survives a runtime language switch (don't string-compare).
    test_msg: Option<(bool, String)>,

    #[cfg(feature = "hotkey")]
    hotkey_capturing: bool,
}

struct NamingTask {
    session_id: String,
    rx: mpsc::Receiver<String>,
}

impl Chat {
    pub fn new(strings: &'static Strings) -> Self {
        Self {
            messages: greetings_for(strings),
            input: String::new(),
            focus_next: true,
            close_requested: false,
            mode: Mode::Chat,
            settings_tab: SettingsTab::Llm,
            settings_status: None,
            regen_request: None,
            md_cache: CommonMarkCache::default(),
            sessions: Vec::new(),
            active_session_id: None,
            rename_buffer: None,
            naming_task: None,
            pending_names: Vec::new(),
            search_query: String::new(),
            search_results: Vec::new(),
            search_focus_next: false,
            personas: Vec::new(),
            persona_edit_buf: None,
            streaming_char_acc: 0,
            in_flight_session: None,
            streaming_buf: String::new(),
            pending_clear_history: false,
            tag_filter: String::new(),
            tag_edit_buf: None,
            api_hint_shown: false,
            test_rx: None,
            test_msg: None,
            #[cfg(feature = "hotkey")]
            hotkey_capturing: false,
        }
    }

    /// One-time bootstrap from the DB: load personas (seed default if empty),
    /// load session list, pick the most recent (or create one), load
    /// messages.
    pub fn bootstrap(&mut self, store: &Store, strings: &Strings, config: &mut Config) {
        // Personas
        self.personas = store.list_personas().unwrap_or_default();
        if self.personas.is_empty() {
            if let Ok(id) = store.create_persona(
                strings.persona_default_name,
                &config.llm.system_prompt,
                "*",
            ) {
                config.active_persona_id = Some(id);
                let _ = config.save();
                self.personas = store.list_personas().unwrap_or_default();
            }
        }
        // Ensure config.active_persona_id points at an existing persona;
        // otherwise default to the first one we have.
        let active_valid = config
            .active_persona_id
            .as_ref()
            .map(|aid| self.personas.iter().any(|p| &p.id == aid))
            .unwrap_or(false);
        if !active_valid {
            config.active_persona_id = self.personas.first().map(|p| p.id.clone());
            let _ = config.save();
        }

        // Sessions
        self.sessions = store.list_sessions().unwrap_or_default();
        if let Some(latest) = self.sessions.first().cloned() {
            self.switch_session(latest.id, store, strings);
        } else {
            self.create_new_session(store, strings, config);
        }
    }

    pub fn active_session_title(&self) -> Option<String> {
        let id = self.active_session_id.as_ref()?;
        self.sessions
            .iter()
            .find(|s| &s.id == id)
            .map(|s| s.title.clone())
    }

    fn refresh_sessions(&mut self, store: &Store) {
        self.sessions = store.list_sessions().unwrap_or_default();
    }

    fn switch_session(&mut self, id: String, store: &Store, strings: &Strings) {
        self.active_session_id = Some(id.clone());
        self.messages.clear();
        let past = Instant::now().checked_sub(std::time::Duration::from_secs(2)).unwrap_or_else(Instant::now);
        if let Ok(records) = store.load_messages(&id) {
            for r in records {
                self.messages.push(Message {
                    from_user: r.role == "user",
                    text: r.content,
                    greeting: false,
                    pending: false,
                    created_at: r.created_at,
                    appeared_at: past,
                });
            }
        }
        if self.messages.is_empty() {
            self.messages = greetings_for(strings);
        }
        self.rename_buffer = None;
    }

    fn create_new_session(&mut self, store: &Store, strings: &Strings, config: &Config) {
        let n = self
            .sessions
            .iter()
            .filter(|s| {
                s.title.starts_with(strings.session_default_title)
                    || s.title.starts_with("New session")
                    || s.title.starts_with("新会话")
            })
            .count()
            + 1;
        let title = format!("{} {}", strings.session_default_title, n);
        if let Ok(id) =
            store.create_session(&title, config.active_persona_id.as_deref())
        {
            self.refresh_sessions(store);
            self.active_session_id = Some(id);
            self.messages = greetings_for(strings);
        }
    }

    fn current_session_persona_prompt(&self) -> Option<&str> {
        let sid = self.active_session_id.as_ref()?;
        let pid = self
            .sessions
            .iter()
            .find(|s| &s.id == sid)
            .and_then(|s| s.persona_id.as_ref())?;
        self.personas
            .iter()
            .find(|p| &p.id == pid)
            .map(|p| p.system_prompt.as_str())
    }

    #[allow(dead_code)] // replaced by inline persona ComboBox; kept for future overlays
    fn active_session_persona_icon(&self) -> Option<&str> {
        let sid = self.active_session_id.as_ref()?;
        let pid = self
            .sessions
            .iter()
            .find(|s| &s.id == sid)
            .and_then(|s| s.persona_id.as_ref())?;
        self.personas
            .iter()
            .find(|p| &p.id == pid)
            .map(|p| p.icon.as_str())
    }

    /// If the current session still carries a default title (auto-generated
    /// "新会话 N") and has at least one user + one completed assistant
    /// message, kick off a background LLM call to summarize it into a short
    /// title. The reply arrives via mpsc — `poll_naming` consumes it.
    fn maybe_start_naming(
        &mut self,
        sid: String,
        ctx: &Context,
        config: &Config,
        store: Option<&Store>,
    ) {
        if self.naming_task.is_some() {
            return;
        }
        if config.llm.provider == Provider::Local || config.llm.api_key.is_empty() {
            return;
        }
        // History comes from the PERSISTED messages of `sid` — not
        // `self.messages`, which holds the *active* session. This lets a session
        // be auto-named even when its first reply completed while the user was
        // viewing a different session (previously such sessions kept their
        // default "新会话 N" title forever).
        let Some(store) = store else {
            return;
        };
        let current_title = self
            .sessions
            .iter()
            .find(|s| s.id == sid)
            .map(|s| s.title.clone())
            .unwrap_or_default();
        if !is_default_title(&current_title) {
            return;
        }

        let Ok(records) = store.load_messages(&sid) else {
            return;
        };
        let has_user = records.iter().any(|r| r.role == "user");
        let has_asst = records.iter().any(|r| r.role == "assistant");
        if !(has_user && has_asst) {
            return;
        }

        // Take first ~3 turns max for context.
        let take_n = 6.min(records.len());
        let history: Vec<ChatMessage> = records[..take_n]
            .iter()
            .map(|r| ChatMessage {
                role: if r.role == "user" {
                    Role::User
                } else {
                    Role::Assistant
                },
                content: r.content.clone(),
            })
            .collect();

        let cfg = config.llm.clone();
        let lang = config.lang;
        let (tx, rx) = mpsc::channel();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            let prompt = match lang {
                Lang::ZhCn => "请用 5-15 个汉字总结上面对话的主题作为会话标题。只返回标题文本，不要引号、句号或前缀。",
                Lang::EnUs => "Summarize the topic of the conversation above in 3-7 words. Reply with ONLY the title text — no quotes, no punctuation, no prefixes.",
            };
            let mut hist = history;
            hist.push(ChatMessage {
                role: Role::User,
                content: prompt.to_string(),
            });
            if let Ok(title) = crate::llm::complete_sync(&cfg, &hist) {
                let cleaned = clean_title(&title);
                if !cleaned.is_empty() {
                    let _ = tx.send(cleaned);
                    ctx_clone.request_repaint();
                }
            }
        });

        self.naming_task = Some(NamingTask {
            session_id: sid,
            rx,
        });
    }

    /// Drain the background "test connection" probe result regardless of which
    /// settings tab/mode is showing. (It was previously consumed only inside
    /// render_tab_llm, so leaving that tab mid-probe left `test_rx` Some forever
    /// and the Test button permanently disabled until the user navigated back.)
    fn poll_test_connection(&mut self, strings: &Strings) {
        if let Some(rx) = &self.test_rx {
            if let Ok(res) = rx.try_recv() {
                self.test_rx = None;
                self.test_msg = Some(match res {
                    Ok(()) => (true, strings.test_ok.to_string()),
                    Err(e) => (false, friendly_llm_error(&e, strings)),
                });
            }
        }
    }

    fn poll_naming(&mut self, store: Option<&Store>) {
        let mut clear = false;
        let mut applied: Option<(String, String)> = None;
        if let Some(task) = &self.naming_task {
            match task.rx.try_recv() {
                Ok(title) => {
                    applied = Some((task.session_id.clone(), title));
                    clear = true;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(_) => clear = true,
            }
        }
        if let (Some((sid, title)), Some(store)) = (applied.as_ref(), store) {
            // Don't clobber a title the user changed while the naming call was
            // in flight — only apply the auto-name if it's still a default.
            let still_default = self
                .sessions
                .iter()
                .find(|s| &s.id == sid)
                .map(|s| is_default_title(&s.title))
                .unwrap_or(false);
            if still_default {
                let _ = store.rename_session(sid, title);
                self.refresh_sessions(store);
            }
        }
        if clear {
            self.naming_task = None;
        }
    }

    fn delete_current_session(&mut self, store: &Store, strings: &Strings, config: &Config) {
        let Some(active) = self.active_session_id.clone() else {
            return;
        };
        // If a reply is streaming into the session being deleted, abandon it —
        // otherwise its Done would append_message to a now-deleted session,
        // leaving an orphan row (no FK to cascade it away).
        if self.in_flight_session.as_deref() == Some(active.as_str()) {
            self.in_flight_session = None;
            self.streaming_buf.clear();
        }
        let _ = store.delete_session(&active);
        self.refresh_sessions(store);
        if let Some(latest) = self.sessions.first().cloned() {
            self.switch_session(latest.id, store, strings);
        } else {
            self.create_new_session(store, strings, config);
        }
    }

    fn sync_messages_to_db(&self, store: &Store) {
        let Some(sid) = self.active_session_id.as_deref() else {
            return;
        };
        let snapshot: Vec<(String, String, i64)> = self
            .messages
            .iter()
            .filter(|m| !m.greeting && !m.pending)
            .map(|m| {
                (
                    if m.from_user {
                        "user".to_string()
                    } else {
                        "assistant".to_string()
                    },
                    m.text.clone(),
                    m.created_at, // preserve the original per-message timestamp
                )
            })
            .collect();
        let _ = store.replace_messages(sid, &snapshot);
    }

    pub fn refresh_greetings(&mut self, strings: &'static Strings) {
        let mut i = 0;
        for m in self.messages.iter_mut() {
            if !m.greeting {
                continue;
            }
            if i == 0 {
                m.text = strings.greeting_1.into();
            } else if i == 1 {
                m.text = strings.greeting_2.into();
            }
            i += 1;
        }
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        size: Vec2,
        ctx: &Context,
        strings: &'static Strings,
        config: &mut Config,
        llm: &mut LlmClient,
        store: Option<&Store>,
        sounds: Option<&Sounds>,
        tts: Option<&Tts>,
    ) -> bool {
        // ---- Poll background auto-naming task ----
        self.poll_naming(store);
        // ---- Poll the "test connection" probe (every frame, any tab) ----
        self.poll_test_connection(strings);
        // ---- Apply a deferred "Clear history" (DB delete needs the Store) ----
        if self.pending_clear_history {
            self.pending_clear_history = false;
            // Abandon an in-flight reply ONLY if it belongs to the session being
            // cleared — otherwise clearing session B would drop a reply still
            // streaming into A (its Done would then persist nowhere). Mirrors the
            // ownership guard in delete_current_session.
            if self.in_flight_session.as_deref() == self.active_session_id.as_deref() {
                self.in_flight_session = None;
                self.streaming_buf.clear();
            }
            if let Some(store) = store {
                self.sync_messages_to_db(store);
            }
        }

        // ---- Handle dropped files ----
        let dropped: Vec<_> = ctx.input(|i| i.raw.dropped_files.clone());
        for file in dropped {
            if let Some(content) = read_dropped_file(&file) {
                let name = file
                    .path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| file.name.clone());
                let msg = format!("[{}]\n```\n{}\n```", name, content);
                self.input = msg;
            }
        }

        // ---- Drain streaming chunks into the pending message ----
        let chunks = llm.drain();
        // The session to auto-name after this drain: the ORIGINATING session of
        // a completed reply, regardless of whether it's the one on screen.
        let mut name_target: Option<String> = None;
        for chunk in chunks {
            // The reply belongs to the session that originated the request, even
            // if the user has since switched (which clears the live pending
            // bubble). `streaming_buf` mirrors the text regardless, so we can
            // still persist to the right session on Done/Err.
            let pending_idx = self.messages.iter().position(|m| m.pending);
            let visible = pending_idx.is_some();
            match chunk {
                LlmChunk::Delta(text) => {
                    self.streaming_buf.push_str(&text);
                    if let Some(idx) = pending_idx {
                        let m = &mut self.messages[idx];
                        if m.text == strings.thinking {
                            m.text.clear();
                        }
                        m.text.push_str(&text);
                        // Throttled typewriter click every ~6 streamed chars.
                        self.streaming_char_acc += text.chars().count();
                        if self.streaming_char_acc >= 6 {
                            if let Some(s) = sounds {
                                s.play(Sfx::Click);
                            }
                            self.streaming_char_acc = 0;
                        }
                    }
                }
                LlmChunk::Done => {
                    let final_text = if let Some(idx) = pending_idx {
                        let m = &mut self.messages[idx];
                        if m.text.is_empty() || m.text == strings.thinking {
                            m.text = "// (empty response)".into();
                        }
                        m.pending = false;
                        m.text.clone()
                    } else if self.streaming_buf.trim().is_empty() {
                        "// (empty response)".into()
                    } else {
                        self.streaming_buf.clone()
                    };
                    // Persist to the ORIGINATING session, not whatever is active
                    // now (the user may have switched mid-stream).
                    let sid = self.origin_session();
                    if let (Some(store), Some(sid)) = (store, sid.as_deref()) {
                        let _ = store.append_message(sid, "assistant", &final_text);
                    }
                    // The reply belongs to the session currently on screen but had
                    // no live bubble (the user switched away and back during the
                    // stream): show it now. It's already persisted above, so a
                    // later reload won't duplicate it.
                    let shown_now = pending_idx.is_none()
                        && self.in_flight_session.as_deref()
                            == self.active_session_id.as_deref();
                    if shown_now {
                        self.messages.push(Message {
                            from_user: false,
                            text: final_text.clone(),
                            greeting: false,
                            pending: false,
                            created_at: now_secs(),
                            appeared_at: Instant::now(),
                        });
                    }
                    // Auto-name / chirp / speak only when the reply is for the
                    // session the user is actually viewing (a live bubble, or the
                    // just-shown switch-back case) — never the wrong session after
                    // a mid-stream switch away.
                    let for_view = visible || shown_now;
                    // Auto-name the ORIGINATING session even if the user switched
                    // away — the title shows in the sidebar regardless of which
                    // session is on screen. (sounds/TTS below stay `for_view`.)
                    name_target = sid.clone();
                    self.streaming_char_acc = 0;
                    self.streaming_buf.clear();
                    self.in_flight_session = None;
                    if for_view {
                        if let Some(s) = sounds {
                            s.play(Sfx::ReplyDone);
                        }
                        if let Some(t) = tts {
                            t.speak(&final_text);
                        }
                    }
                }
                LlmChunk::Err(e) => {
                    let hint = friendly_llm_error(&e, strings);
                    let final_text = if let Some(idx) = pending_idx {
                        let m = &mut self.messages[idx];
                        // Keep any text already streamed before the failure —
                        // append the hint instead of discarding a partial reply.
                        if m.text.is_empty() || m.text == strings.thinking {
                            m.text = hint;
                        } else {
                            m.text.push_str("\n\n");
                            m.text.push_str(&hint);
                        }
                        m.pending = false;
                        m.text.clone()
                    } else {
                        // Navigated away: persist whatever streamed plus the hint.
                        let mut t = std::mem::take(&mut self.streaming_buf);
                        if !t.is_empty() {
                            t.push_str("\n\n");
                        }
                        t.push_str(&hint);
                        t
                    };
                    let sid = self.origin_session();
                    if let (Some(store), Some(sid)) = (store, sid.as_deref()) {
                        let _ = store.append_message(sid, "assistant", &final_text);
                    }
                    // Same switch-back handling as Done: if the failed reply is
                    // for the session on screen but had no live bubble, show it
                    // now (it's already persisted above).
                    let shown_now = pending_idx.is_none()
                        && self.in_flight_session.as_deref()
                            == self.active_session_id.as_deref();
                    if shown_now {
                        self.messages.push(Message {
                            from_user: false,
                            text: final_text.clone(),
                            greeting: false,
                            pending: false,
                            created_at: now_secs(),
                            appeared_at: Instant::now(),
                        });
                    }
                    self.streaming_char_acc = 0;
                    self.streaming_buf.clear();
                    self.in_flight_session = None;
                }
            }
        }
        // Defense-in-depth: drain() now synthesizes a terminal Err when the
        // worker drops its sender without a Done/Err (an abnormal exit), so the
        // Err arm normally finalizes everything. If we still reach here with an
        // in-flight session, tear down completely — including any bubble left
        // "pending" and the typewriter accumulator — so nothing wedges (a stuck
        // pending bubble blocks deletion and leaks stale state into the next
        // stream).
        if !llm.busy() && self.in_flight_session.is_some() {
            if let Some(idx) = self.messages.iter().position(|m| m.pending) {
                self.messages[idx].pending = false;
            }
            self.in_flight_session = None;
            self.streaming_buf.clear();
            self.streaming_char_acc = 0;
        }

        if let Some(user_idx) = self.regen_request.take() {
            self.trigger_regenerate(user_idx, ctx, strings, config, llm, store);
        }

        // After a completed reply, attempt to auto-name the session if it
        // still has a default title.
        // Queue the originating session for auto-naming, then start the next
        // queued one if the naming worker is idle. maybe_start_naming drops a
        // request when a prior naming task is still running; without this queue
        // a second session that completed during the first's naming would never
        // retry and would keep its default title.
        if let Some(sid) = name_target {
            if !self.pending_names.contains(&sid) {
                self.pending_names.push(sid);
            }
        }
        if self.naming_task.is_none() && !self.pending_names.is_empty() {
            let sid = self.pending_names.remove(0);
            self.maybe_start_naming(sid, ctx, config, store);
        }

        let frame = egui::Frame::none()
            .fill(theme::bg_deeper())
            .stroke(Stroke::new(1.0, theme::glass_border()))
            .rounding(14.0)
            .inner_margin(12.0);

        let mut user_typing = !self.input.is_empty();

        ui.allocate_ui_with_layout(
            size,
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                let frame_resp = frame.show(ui, |ui| {
                    let inner = size - Vec2::new(20.0, 20.0);
                    ui.set_min_size(inner);
                    ui.set_max_size(inner);

                    self.render_header(ui, strings, store, config);
                    ui.add_space(6.0);

                    match self.mode {
                        Mode::Chat => {
                            if self.render_chat_body(ui, ctx, strings, config, llm, store, sounds) {
                                user_typing = true;
                            }
                        }
                        Mode::Settings => {
                            self.render_settings(ui, strings, config, llm, ctx, store);
                        }
                        Mode::Search => {
                            self.render_search(ui, strings, store);
                        }
                    }
                });

                // ---- Resize handle (bottom-right corner) ----
                let frame_rect = frame_resp.response.rect;
                let handle_size = 16.0;
                let handle_rect = egui::Rect::from_min_size(
                    frame_rect.max - Vec2::splat(handle_size + 2.0),
                    Vec2::splat(handle_size),
                );
                let handle_id = ui.id().with("chat_resize_handle");
                let handle_resp =
                    ui.interact(handle_rect, handle_id, egui::Sense::drag());
                if handle_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                }
                let stroke_color = if handle_resp.hovered() || handle_resp.dragged() {
                    theme::accent()
                } else {
                    theme::glass_border()
                };
                let stroke = Stroke::new(1.2, stroke_color);
                // Three diagonal grip lines (smaller → longer toward corner)
                let painter = ui.painter();
                for i in 0..3 {
                    let offset = 3.0 + i as f32 * 4.5;
                    let from = handle_rect.right_bottom() - Vec2::new(offset, 2.0);
                    let to = handle_rect.right_bottom() - Vec2::new(2.0, offset);
                    painter.line_segment([from, to], stroke);
                }
                if handle_resp.dragged() {
                    let delta = handle_resp.drag_delta();
                    config.chat_size.0 =
                        (config.chat_size.0 + delta.x).clamp(280.0, 600.0);
                    config.chat_size.1 =
                        (config.chat_size.1 + delta.y).clamp(320.0, 800.0);
                }
                // Persist once the drag ends — a direct-manipulation resize
                // should stick across restarts without a manual Settings→Save
                // (window MOVES trigger a debounced save, but a pure resize
                // doesn't move the window, so it was previously lost on quit).
                if handle_resp.drag_stopped() {
                    let _ = config.save();
                }
            },
        );

        user_typing
    }

    fn render_header(
        &mut self,
        ui: &mut Ui,
        strings: &Strings,
        store: Option<&Store>,
        config: &Config,
    ) {
        let mut session_action: Option<SessionAction> = None;
        let mut rename_commit: Option<String> = None;
        let mut rename_cancel = false;
        // Deferred: persona to bind to the current session (set inside the
        // persona ComboBox closure; applied after the borrow ends).
        let mut bind_persona_to_session: Option<Option<String>> = None;

        let mut tag_commit: Option<String> = None;
        ui.horizontal(|ui| {
            if let Some(buf) = self.rename_buffer.as_mut() {
                let resp = ui.add(
                    egui::TextEdit::singleline(buf)
                        .desired_width(180.0)
                        .font(FontId::monospace(11.0))
                        .text_color(theme::text()),
                );
                resp.request_focus();
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    rename_commit = Some(buf.clone());
                }
                // Consume the key so the global Escape handler (main.rs) doesn't
                // ALSO close the whole chat panel in the same frame.
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                    rename_cancel = true;
                }
            } else if let Some(buf) = self.tag_edit_buf.as_mut() {
                ui.label(
                    RichText::new("#")
                        .font(FontId::monospace(11.0)),
                );
                let resp = ui.add(
                    egui::TextEdit::singleline(buf)
                        .desired_width(120.0)
                        .font(FontId::monospace(11.0))
                        .text_color(theme::text())
                        .hint_text(
                            RichText::new(strings.session_tag_hint)
                                .color(theme::text_dim())
                                .font(FontId::monospace(11.0)),
                        ),
                );
                resp.request_focus();
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    tag_commit = Some(buf.clone());
                }
                // Consume so the global Escape handler doesn't also close chat.
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                    self.tag_edit_buf = None;
                }
            } else if store.is_some() && self.active_session_id.is_some() {
                let active_title = self
                    .sessions
                    .iter()
                    .find(|s| Some(&s.id) == self.active_session_id.as_ref())
                    .map(|s| s.title.clone())
                    .unwrap_or_else(|| "—".into());
                // ---- Session selector ----
                ComboBox::from_id_salt("session_sel")
                    .selected_text(
                        RichText::new(truncate(&active_title, 18))
                            .color(theme::text())
                            .font(FontId::monospace(11.5))
                            .strong(),
                    )
                    .width(160.0)
                    .show_ui(ui, |ui| {
                        // Tag filter chips
                        let tags: Vec<String> = self.sessions.iter()
                            .map(|s| s.tag.clone())
                            .filter(|t| !t.is_empty())
                            .collect::<std::collections::BTreeSet<_>>()
                            .into_iter().collect();
                        if !tags.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                let all_active = self.tag_filter.is_empty();
                                if ui.selectable_label(all_active,
                                    RichText::new(strings.session_tag_all)
                                        .font(FontId::monospace(9.0))
                                ).clicked() {
                                    self.tag_filter.clear();
                                }
                                for t in &tags {
                                    let active = &self.tag_filter == t;
                                    if ui.selectable_label(active,
                                        RichText::new(t)
                                            .font(FontId::monospace(9.0))
                                            .color(theme::accent())
                                    ).clicked() {
                                        self.tag_filter = if active { String::new() } else { t.clone() };
                                    }
                                }
                            });
                            ui.separator();
                        }

                        for s in &self.sessions {
                            if !self.tag_filter.is_empty() && s.tag != self.tag_filter {
                                continue;
                            }
                            let is_active = Some(&s.id) == self.active_session_id.as_ref();
                            let label = if s.pinned && !s.tag.is_empty() {
                                format!("[pin][{}] {}", s.tag, truncate(&s.title, 18))
                            } else if s.pinned {
                                format!("[pin] {}", truncate(&s.title, 24))
                            } else if !s.tag.is_empty() {
                                format!("[{}] {}", s.tag, truncate(&s.title, 22))
                            } else {
                                truncate(&s.title, 28)
                            };
                            if ui.selectable_label(is_active, label).clicked() && !is_active {
                                session_action = Some(SessionAction::Switch(s.id.clone()));
                            }
                        }
                        ui.separator();
                        if ui.button(strings.session_new).clicked() {
                            session_action = Some(SessionAction::New);
                        }
                        if ui.button(strings.session_rename).clicked() {
                            session_action = Some(SessionAction::Rename);
                        }
                        let active_pinned = self
                            .sessions
                            .iter()
                            .find(|s| Some(&s.id) == self.active_session_id.as_ref())
                            .map(|s| s.pinned)
                            .unwrap_or(false);
                        let pin_label = if active_pinned {
                            strings.session_unpin
                        } else {
                            strings.session_pin
                        };
                        if ui.button(pin_label).clicked() {
                            session_action = Some(SessionAction::TogglePin);
                        }
                        if ui.button(strings.session_tag).clicked() {
                            let current_tag = self.sessions.iter()
                                .find(|s| Some(&s.id) == self.active_session_id.as_ref())
                                .map(|s| s.tag.clone())
                                .unwrap_or_default();
                            self.tag_edit_buf = Some(current_tag);
                            session_action = Some(SessionAction::EditTag);
                        }
                        if ui.button(strings.session_delete).clicked() {
                            session_action = Some(SessionAction::Delete);
                        }
                    });

                // ---- Per-session persona switcher ----
                let current_persona_id = self
                    .sessions
                    .iter()
                    .find(|s| Some(&s.id) == self.active_session_id.as_ref())
                    .and_then(|s| s.persona_id.clone());
                let persona_display = self
                    .personas
                    .iter()
                    .find(|p| Some(&p.id) == current_persona_id.as_ref())
                    .map(|p| {
                        if p.icon.is_empty() {
                            p.name.chars().next().unwrap_or('•').to_string()
                        } else {
                            p.icon.clone()
                        }
                    })
                    .unwrap_or_else(|| "·".to_string());
                ComboBox::from_id_salt("session_persona")
                    .selected_text(
                        RichText::new(persona_display)
                            .color(theme::accent())
                            .font(FontId::monospace(13.0)),
                    )
                    .width(48.0)
                    .show_ui(ui, |ui| {
                        for p in &self.personas {
                            let is_active = current_persona_id.as_ref() == Some(&p.id);
                            let label = if p.icon.is_empty() {
                                p.name.clone()
                            } else {
                                format!("{}  {}", p.icon, p.name)
                            };
                            if ui.selectable_label(is_active, label).clicked() && !is_active {
                                bind_persona_to_session = Some(Some(p.id.clone()));
                            }
                        }
                        // Allow clearing the binding entirely.
                        if !self.personas.is_empty() {
                            ui.separator();
                            if ui
                                .selectable_label(
                                    current_persona_id.is_none(),
                                    strings.persona_none,
                                )
                                .clicked()
                                && current_persona_id.is_some()
                            {
                                bind_persona_to_session = Some(None);
                            }
                        }
                    });
            } else {
                ui.label(
                    RichText::new(match self.mode {
                        Mode::Chat => strings.chat_title,
                        Mode::Settings => strings.settings_title,
                        Mode::Search => strings.search_title,
                    })
                    .color(theme::text())
                    .font(FontId::monospace(11.5))
                    .strong(),
                );
            }

            // ---- Gear / close on the right ----
            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    let close = ui.add(
                        egui::Button::new(
                            RichText::new("✕")
                                .color(theme::accent_secondary())
                                .font(FontId::monospace(12.0)),
                        )
                        .frame(false),
                    );
                    if close.clicked() {
                        self.close_requested = true;
                    }

                    let icon = match self.mode {
                        Mode::Chat => "⚙",
                        Mode::Settings => "↩",
                        Mode::Search => "↩",
                    };
                    let gear = ui.add(
                        egui::Button::new(
                            RichText::new(icon)
                                .color(theme::text_dim())
                                .font(FontId::monospace(12.0)),
                        )
                        .frame(false),
                    );
                    if gear.clicked() {
                        self.mode = match self.mode {
                            Mode::Chat => Mode::Settings,
                            Mode::Settings => Mode::Chat,
                            Mode::Search => Mode::Chat,
                        };
                    }

                    // Search button (only meaningful from chat view)
                    if matches!(self.mode, Mode::Chat) {
                        let search_btn = ui.add(
                            egui::Button::new(
                                RichText::new("?")
                                    .color(theme::text_dim())
                                    .font(FontId::monospace(11.0)),
                            )
                            .frame(false),
                        );
                        if search_btn.clicked() {
                            self.mode = Mode::Search;
                            self.search_focus_next = true;
                        }
                    }
                },
            );
        });

        // ---- Apply rename commit/cancel ----
        if rename_cancel {
            self.rename_buffer = None;
        }
        if let Some(new_title) = rename_commit {
            if let (Some(store), Some(sid)) = (store, self.active_session_id.as_deref()) {
                let _ = store.rename_session(sid, new_title.trim());
                self.refresh_sessions(store);
            }
            self.rename_buffer = None;
        }
        // ---- Apply tag commit ----
        if let Some(new_tag) = tag_commit {
            if let (Some(store), Some(sid)) = (store, self.active_session_id.as_deref()) {
                let _ = store.set_session_tag(sid, new_tag.trim());
                self.refresh_sessions(store);
            }
            self.tag_edit_buf = None;
        }

        // ---- Apply session action ----
        if let Some(action) = session_action {
            if let Some(store) = store {
                match action {
                    SessionAction::Switch(id) => self.switch_session(id, store, strings),
                    SessionAction::New => self.create_new_session(store, strings, config),
                    SessionAction::Rename => {
                        let current = self
                            .sessions
                            .iter()
                            .find(|s| Some(&s.id) == self.active_session_id.as_ref())
                            .map(|s| s.title.clone())
                            .unwrap_or_default();
                        self.rename_buffer = Some(current);
                    }
                    SessionAction::Delete => self.delete_current_session(store, strings, config),
                    SessionAction::TogglePin => {
                        if let Some(sid) = self.active_session_id.as_deref() {
                            let current_pinned = self
                                .sessions
                                .iter()
                                .find(|s| s.id == sid)
                                .map(|s| s.pinned)
                                .unwrap_or(false);
                            let _ = store.set_session_pinned(sid, !current_pinned);
                            self.refresh_sessions(store);
                        }
                    }
                    SessionAction::EditTag => {
                        // tag_edit_buf was already set in the dropdown handler
                    }
                }
            }
        }

        // ---- Rebind the current session's persona ----
        if let Some(new_persona) = bind_persona_to_session {
            if let (Some(store), Some(sid)) = (store, self.active_session_id.as_deref()) {
                let _ = store.set_session_persona(sid, new_persona.as_deref());
                // Refresh session list so the in-memory `persona_id` matches DB.
                self.sessions = store.list_sessions().unwrap_or_default();
            }
        }

        // Separator underneath the header row
        let sep_y = ui.cursor().min.y + 2.0;
        let rect = ui.available_rect_before_wrap();
        ui.painter().line_segment(
            [
                egui::pos2(rect.left(), sep_y),
                egui::pos2(rect.right(), sep_y),
            ],
            Stroke::new(0.5, theme::glass_border()),
        );
        ui.add_space(8.0);
    }

    fn render_chat_body(
        &mut self,
        ui: &mut Ui,
        ctx: &Context,
        strings: &Strings,
        config: &mut Config,
        llm: &mut LlmClient,
        store: Option<&Store>,
        sounds: Option<&Sounds>,
    ) -> bool {
        let mut typing = !self.input.is_empty();

        let avail_h = ui.available_height() - 60.0;
        let mut copy_text: Option<String> = None;
        let mut regen_idx: Option<usize> = None;
        let mut delete_idx: Option<usize> = None;

        // Borrow messages + md_cache as DISJOINT fields rather than deep-cloning
        // the whole history every frame — a clone copied every message body each
        // repaint (hundreds of MB/s with a large paste or thousands of turns).
        let messages = &self.messages;
        let md_cache = &mut self.md_cache;
        egui::ScrollArea::vertical()
            .max_height(avail_h)
            .auto_shrink([false, false])
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for (idx, msg) in messages.iter().enumerate() {
                    let action = render_message(ui, msg, idx, strings, md_cache);
                    match action {
                        Some(MessageAction::Copy) => copy_text = Some(msg.text.clone()),
                        Some(MessageAction::Regenerate(i)) => regen_idx = Some(i),
                        Some(MessageAction::Delete(i)) => delete_idx = Some(i),
                        None => {}
                    }
                    ui.add_space(4.0);
                }
            });

        if let Some(t) = copy_text {
            ctx.copy_text(t);
            self.settings_status =
                Some((strings.action_copied.to_string(), Instant::now()));
        }
        if let Some(i) = delete_idx {
            // Don't delete while a reply is streaming: removing a turn now would
            // desync the pending bubble and orphan the in-flight reply (its Done
            // still appends to the session). Deletes work again once it finishes.
            if self.in_flight_session.is_none()
                && i < self.messages.len()
                && !self.messages[i].greeting
            {
                self.messages.remove(i);
                if let Some(store) = store {
                    self.sync_messages_to_db(store);
                }
            }
        }
        if let Some(i) = regen_idx {
            self.regen_request = Some(i);
        }

        ui.add_space(4.0);

        let mode_color = if llm.is_configured() {
            theme::accent()
        } else {
            theme::text_dim()
        };
        let mode_text = if llm.is_configured() {
            format!("⚡ {}", provider_short(llm.provider()))
        } else {
            format!("◦ {}", strings.local_mode_label)
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(mode_text)
                    .color(mode_color)
                    .font(FontId::monospace(9.0)),
            );
            if let Some((text, t)) = &self.settings_status {
                if t.elapsed().as_secs_f32() < 1.5 {
                    ui.label(
                        RichText::new(format!("  {}", text))
                            .color(theme::accent_tertiary())
                            .font(FontId::monospace(9.0)),
                    );
                }
            }
        });

        ui.add_space(2.0);

        let line_count = self.input.lines().count().max(1);
        let desired_rows = line_count.clamp(1, 5);

        ui.horizontal_wrapped(|ui| {
            let send_w = ui.available_width() - 56.0;
            let input = egui::TextEdit::multiline(&mut self.input)
                .desired_width(send_w.max(80.0))
                .desired_rows(desired_rows)
                .font(FontId::monospace(12.0))
                .text_color(theme::text())
                .hint_text(
                    RichText::new(strings.input_hint)
                        .color(theme::text_dim())
                        .font(FontId::monospace(12.0)),
                );
            let resp = ui.add(input);
            if self.focus_next {
                resp.request_focus();
                self.focus_next = false;
            }
            if resp.has_focus() {
                typing = true;
            }

            let busy = llm.busy();

            // Enter (no Shift) → send; Shift+Enter → newline (handled by egui).
            // Skip Enter that's confirming an IME composition this frame so a CJK
            // user's confirm-Enter doesn't fire off a half-composed message.
            // (Event::Ime only occurs during composition, never for plain ASCII
            // typing, so this never blocks a normal send.)
            let (enter_key, ime_active) = ui.input(|i| {
                let enter = i.key_pressed(Key::Enter) && !i.modifiers.shift;
                let ime = i.events.iter().any(|e| matches!(e, egui::Event::Ime(_)));
                (enter, ime)
            });
            let enter_pressed = resp.has_focus() && enter_key && !ime_active;
            // egui inserts a '\n' into the multiline box for ANY plain Enter; pop
            // it whether or not we end up sending, so a non-sending Enter (busy /
            // empty input) can't accumulate blank lines in the input.
            if enter_pressed && self.input.ends_with('\n') {
                self.input.pop();
            }
            if enter_pressed && !busy && !self.input.trim().is_empty() {
                if let Some(s) = sounds {
                    s.play(Sfx::Send);
                }
                self.send_message(ctx, strings, config, llm, store);
                self.focus_next = true;
            }

            let btn_label = if busy { "…" } else { strings.send_btn };
            let send_btn = ui.add_enabled(
                !busy,
                egui::Button::new(
                    RichText::new(btn_label)
                        .color(Color32::WHITE)
                        .font(FontId::monospace(11.0))
                        .strong(),
                )
                .fill({let c = theme::accent(); Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 160)})
                .stroke(Stroke::new(0.0, Color32::TRANSPARENT))
                .rounding(8.0),
            );

            if send_btn.clicked() && !busy && !self.input.trim().is_empty() {
                if let Some(s) = sounds {
                    s.play(Sfx::Send);
                }
                self.send_message(ctx, strings, config, llm, store);
                self.focus_next = true;
            }
        });

        typing
    }

    fn send_message(
        &mut self,
        ctx: &Context,
        strings: &Strings,
        config: &Config,
        llm: &mut LlmClient,
        store: Option<&Store>,
    ) {
        let text = self.input.trim().to_string();
        self.input.clear();

        let lower = text.to_lowercase();
        if let Some(canned) = local_command(&lower, strings) {
            self.push_user(text, store);
            self.push_assistant(canned, store);
            return;
        }

        self.push_user(text, store);
        self.dispatch_to_llm(ctx, strings, config, llm, store);
    }

    fn push_user(&mut self, text: String, store: Option<&Store>) {
        self.messages.push(Message {
            from_user: true,
            text: text.clone(),
            greeting: false,
            pending: false,
            created_at: now_secs(),
            appeared_at: Instant::now(),
        });
        if let (Some(store), Some(sid)) = (store, &self.active_session_id) {
            let _ = store.append_message(sid, "user", &text);
        }
    }

    fn push_assistant(&mut self, text: String, store: Option<&Store>) {
        self.messages.push(Message {
            from_user: false,
            text: text.clone(),
            greeting: false,
            pending: false,
            created_at: now_secs(),
            appeared_at: Instant::now(),
        });
        if let (Some(store), Some(sid)) = (store, &self.active_session_id) {
            let _ = store.append_message(sid, "assistant", &text);
        }
    }

    fn trigger_regenerate(
        &mut self,
        user_idx: usize,
        ctx: &Context,
        strings: &Strings,
        config: &Config,
        llm: &mut LlmClient,
        store: Option<&Store>,
    ) {
        if llm.busy() {
            return;
        }
        let Some(msg) = self.messages.get(user_idx) else {
            return;
        };
        if !msg.from_user {
            return;
        }
        self.messages.truncate(user_idx + 1);
        if let Some(store) = store {
            self.sync_messages_to_db(store);
        }
        self.dispatch_to_llm(ctx, strings, config, llm, store);
    }

    /// The session that owns the in-flight reply (captured at dispatch). No
    /// fallback to the active session: a real stream always sets this at
    /// dispatch, so `None` here means the stream was abandoned (its session was
    /// deleted) — and the reply must then persist NOWHERE rather than leak into
    /// whatever session is now active.
    fn origin_session(&self) -> Option<String> {
        self.in_flight_session.clone()
    }

    fn dispatch_to_llm(
        &mut self,
        ctx: &Context,
        strings: &Strings,
        config: &Config,
        llm: &mut LlmClient,
        _store: Option<&Store>,
    ) {
        let mut cfg = config.llm.clone();
        let persona_prompt = self.current_session_persona_prompt();
        cfg.system_prompt = build_full_system_prompt(config, persona_prompt);
        llm.update_config(cfg);

        if llm.is_configured() {
            self.messages.push(Message {
                from_user: false,
                text: strings.thinking.to_string(),
                greeting: false,
                pending: true,
                created_at: now_secs(),
                appeared_at: Instant::now(),
            });
            let real: Vec<&Message> = self
                .messages
                .iter()
                .filter(|m| !m.greeting && !m.pending)
                .collect();
            let n = config.llm.history_limit.max(2);
            let start = real.len().saturating_sub(n);
            let history: Vec<ChatMessage> = real[start..]
                .iter()
                .map(|m| ChatMessage {
                    role: if m.from_user { Role::User } else { Role::Assistant },
                    content: m.text.clone(),
                })
                .collect();
            // Bind this request to the session it came from, so the drain loop
            // persists the reply to the right place even if the user switches
            // sessions before it finishes.
            self.in_flight_session = self.active_session_id.clone();
            self.streaming_buf.clear();
            llm.send(history, ctx.clone());
        } else {
            // Unconfigured (BYOK) mode: the first message gets the one-time setup
            // pointer so a newcomer knows real chat needs an API key; after that
            // we fall back to the in-character canned replies.
            let reply = if !self.api_hint_shown {
                self.api_hint_shown = true;
                strings.no_api_hint.to_string()
            } else {
                let last_user = self
                    .messages
                    .iter()
                    .rev()
                    .find(|m| m.from_user)
                    .map(|m| m.text.clone())
                    .unwrap_or_default();
                canned_reply(&last_user.to_lowercase(), strings)
            };
            self.push_assistant(reply, _store);
        }
    }

    // ────────────────────────────── SETTINGS ──────────────────────────────

    fn render_settings(
        &mut self,
        ui: &mut Ui,
        strings: &Strings,
        config: &mut Config,
        llm: &mut LlmClient,
        ctx: &Context,
        store: Option<&Store>,
    ) {
        let prev_tab = self.settings_tab;
        ui.horizontal(|ui| {
            tab_button(ui, &mut self.settings_tab, SettingsTab::Appearance, strings.tab_appearance);
            tab_button(ui, &mut self.settings_tab, SettingsTab::Llm, strings.tab_llm);
            tab_button(ui, &mut self.settings_tab, SettingsTab::Persona, strings.tab_persona);
            tab_button(ui, &mut self.settings_tab, SettingsTab::Behavior, strings.tab_behavior);
            tab_button(ui, &mut self.settings_tab, SettingsTab::About, strings.tab_about);
        });
        if self.settings_tab != prev_tab {
            // Leaving a tab cancels its transient sub-state so it can't leak:
            // a half-armed hotkey capture (Behavior) that would otherwise bind
            // the next stray keypress, or a stale "test OK" badge (Llm) that no
            // longer reflects the current config.
            #[cfg(feature = "hotkey")]
            {
                self.hotkey_capturing = false;
            }
            self.test_msg = None;
        }
        ui.add_space(6.0);

        let scroll_h = ui.available_height() - 50.0;
        egui::ScrollArea::vertical()
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| match self.settings_tab {
                SettingsTab::Appearance => self.render_tab_appearance(ui, strings, config, ctx),
                SettingsTab::Llm => self.render_tab_llm(ui, strings, config, llm),
                SettingsTab::Persona => self.render_tab_persona(ui, strings, config, store),
                SettingsTab::Behavior => self.render_tab_behavior(ui, strings, config),
                SettingsTab::About => self.render_tab_about(ui, strings, config),
            });

        ui.add_space(4.0);

        ui.horizontal(|ui| {
            let reset_btn = ui.add(
                egui::Button::new(
                    RichText::new(strings.settings_reset)
                        .color(theme::text_dim())
                        .font(FontId::monospace(10.5)),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(0.5, theme::glass_border()))
                .rounding(6.0),
            );
            if reset_btn.clicked() {
                config.llm = config::LlmConfig::default();
                llm.update_config(config.llm.clone());
            }

            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    let save_btn = ui.add(
                        egui::Button::new(
                            RichText::new(strings.settings_save)
                                .color(Color32::WHITE)
                                .font(FontId::monospace(10.5))
                                .strong(),
                        )
                        .fill({let c = theme::accent(); Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 160)})
                        .stroke(Stroke::new(0.0, Color32::TRANSPARENT))
                        .rounding(8.0),
                    );
                    if save_btn.clicked() {
                        llm.update_config(config.llm.clone());
                        match config.save() {
                            Ok(_) => {
                                self.settings_status =
                                    Some((strings.settings_saved.to_string(), Instant::now()));
                            }
                            Err(e) => {
                                self.settings_status =
                                    Some((format!("Save error: {e}"), Instant::now()));
                            }
                        }
                    }

                    let back_btn = ui.add(
                        egui::Button::new(
                            RichText::new(strings.settings_back)
                                .color(theme::text_dim())
                                .font(FontId::monospace(10.5)),
                        )
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::new(0.5, theme::glass_border()))
                        .rounding(6.0),
                    );
                    if back_btn.clicked() {
                        self.mode = Mode::Chat;
                    }
                },
            );
        });

        if let Some((text, t)) = &self.settings_status {
            if t.elapsed().as_secs() < 4 {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(text)
                        .color(theme::accent_tertiary())
                        .font(FontId::monospace(10.5)),
                );
            }
        }

        let _ = ctx;
    }

    fn render_tab_appearance(&mut self, ui: &mut Ui, strings: &Strings, config: &mut Config, ctx: &Context) {
        row_label(ui, strings.settings_theme);
        {
            use crate::config::ThemeMode;
            let prev_mode = config.theme_mode;
            let label = match config.theme_mode {
                ThemeMode::Dark => strings.theme_dark,
                ThemeMode::Light => strings.theme_light,
            };
            ComboBox::from_id_salt("theme_mode")
                .selected_text(label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut config.theme_mode, ThemeMode::Dark, strings.theme_dark);
                    ui.selectable_value(&mut config.theme_mode, ThemeMode::Light, strings.theme_light);
                });
            if config.theme_mode != prev_mode {
                theme::apply_mode(ctx, config.theme_mode);
            }
        }

        ui.add_space(12.0);
        row_label(ui, strings.settings_language);
        let prev_lang = config.lang;
        ComboBox::from_id_salt("lang")
            .selected_text(config.lang.display())
            .show_ui(ui, |ui| {
                for &l in Lang::all() {
                    ui.selectable_value(&mut config.lang, l, l.display());
                }
            });
        if config.lang != prev_lang {
            let new_strings = i18n::strings(config.lang);
            self.refresh_greetings(new_strings);
        }

        ui.add_space(12.0);
        row_label(ui, strings.settings_pet_style);
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("pet_style")
                .selected_text(config.pet_style.display_emoji())
                .show_ui(ui, |ui| {
                    for &s in crate::pet::PetStyle::all() {
                        ui.selectable_value(&mut config.pet_style, s, s.display_emoji());
                    }
                });
            if ui.add(
                egui::Button::new(
                    RichText::new(strings.settings_pet_random)
                        .font(FontId::monospace(10.5)),
                )
                .fill(theme::glass_surface())
                .stroke(Stroke::new(1.0, theme::glass_border()))
                .rounding(6.0),
            ).clicked() {
                let all = crate::pet::PetStyle::all();
                let mut pick = all[fastrand::usize(..all.len())];
                while pick == config.pet_style && all.len() > 1 {
                    pick = all[fastrand::usize(..all.len())];
                }
                config.pet_style = pick;
            }
        });

        ui.add_space(10.0);
        row_label(ui, strings.settings_pet_size);
        ui.add(egui::Slider::new(&mut config.pet_size, 130.0..=320.0).integer());
    }

    fn render_tab_llm(
        &mut self,
        ui: &mut Ui,
        strings: &Strings,
        config: &mut Config,
        llm: &mut LlmClient,
    ) {
        row_label(ui, strings.settings_preset);
        let mut preset_applied = false;
        ComboBox::from_id_salt("preset")
            .selected_text("—")
            .show_ui(ui, |ui| {
                for p in PRESETS {
                    if ui.selectable_label(false, p.name).clicked() {
                        apply_preset(config, p);
                        llm.update_config(config.llm.clone());
                        preset_applied = true;
                    }
                }
            });
        if preset_applied {
            // A preset swaps provider/url/model wholesale — invalidate any prior
            // "test OK/failed" badge (same invariant as the field edits below).
            self.test_msg = None;
        }
        ui.add_space(8.0);

        // Any edit to the probed config invalidates a prior "test OK/failed"
        // badge — otherwise a stale green OK lingers next to settings it never
        // actually tested (e.g. after switching provider, or editing the URL).
        let provider_before = config.llm.provider;
        row_label(ui, strings.settings_provider);
        ComboBox::from_id_salt("provider")
            .selected_text(provider_label(config.llm.provider, strings))
            .show_ui(ui, |ui| {
                for &p in Provider::all() {
                    ui.selectable_value(
                        &mut config.llm.provider,
                        p,
                        provider_label(p, strings),
                    );
                }
            });
        if config.llm.provider != provider_before {
            self.test_msg = None;
        }
        ui.add_space(8.0);

        row_label(ui, strings.settings_base_url);
        if ui
            .add(
                egui::TextEdit::singleline(&mut config.llm.base_url)
                    .desired_width(f32::INFINITY)
                    .font(FontId::monospace(11.5))
                    .hint_text("https://api.openai.com"),
            )
            .changed()
        {
            self.test_msg = None;
        }
        ui.add_space(8.0);

        row_label(ui, strings.settings_api_key);
        if ui
            .add(
                egui::TextEdit::singleline(&mut config.llm.api_key)
                    .desired_width(f32::INFINITY)
                    .font(FontId::monospace(11.5))
                    .password(true)
                    .hint_text("sk-…"),
            )
            .changed()
        {
            self.test_msg = None;
        }
        ui.add_space(8.0);

        row_label(ui, strings.settings_model);
        if ui
            .add(
                egui::TextEdit::singleline(&mut config.llm.model)
                    .desired_width(f32::INFINITY)
                    .font(FontId::monospace(11.5))
                    .hint_text("gpt-4o-mini"),
            )
            .changed()
        {
            self.test_msg = None;
        }
        ui.add_space(8.0);

        row_label(ui, strings.settings_system_prompt);
        ui.add(
            egui::TextEdit::multiline(&mut config.llm.system_prompt)
                .desired_width(f32::INFINITY)
                .font(FontId::monospace(10.5))
                .desired_rows(3),
        );
        ui.add_space(8.0);

        row_label(
            ui,
            &format!("{} :: {:.2}", strings.settings_temperature, config.llm.temperature),
        );
        ui.add(egui::Slider::new(&mut config.llm.temperature, 0.0..=2.0).show_value(false));

        // ── Test connection ── verify the BYOK key/base-url/model actually work
        // before the user hits a wall mid-chat. Runs a tiny probe on a worker
        // thread so the UI never blocks on the network round-trip.
        // (Probe result is drained every frame in `poll_test_connection` so the
        // button can't get stuck disabled when this tab isn't showing.)
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let testing = self.test_rx.is_some();
            // Local mode talks to nothing, so there is nothing to test — disable
            // the button there instead of returning a misleading network error.
            let can_test = !testing && config.llm.provider != Provider::Local;
            let resp = ui.add_enabled(
                can_test,
                egui::Button::new(
                    RichText::new(strings.settings_test_conn).font(FontId::monospace(11.5)),
                )
                .fill(theme::glass_surface())
                .stroke(Stroke::new(1.0, theme::glass_border())),
            );
            if resp.clicked() {
                self.test_msg = None;
                let cfg = config.llm.clone();
                let probe = vec![ChatMessage {
                    role: Role::User,
                    content: "ping".into(),
                }];
                let (tx, rx) = mpsc::channel();
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let res = crate::llm::complete_sync(&cfg, &probe).map(|_| ());
                    let _ = tx.send(res);
                    ctx.request_repaint();
                });
                self.test_rx = Some(rx);
            }
            if testing {
                ui.label(
                    RichText::new(strings.settings_testing)
                        .color(theme::text_dim())
                        .font(FontId::monospace(10.5)),
                );
            } else if let Some((ok, msg)) = &self.test_msg {
                ui.label(
                    RichText::new(msg)
                        .color(if *ok { theme::accent() } else { theme::accent_secondary() })
                        .font(FontId::monospace(10.5)),
                );
            }
        });
    }

    fn render_tab_persona(
        &mut self,
        ui: &mut Ui,
        strings: &Strings,
        config: &mut Config,
        store: Option<&Store>,
    ) {
        // ---- Active persona selector ----
        row_label(ui, strings.persona_current);
        let prev_active = config.active_persona_id.clone();
        let active_display = config
            .active_persona_id
            .as_ref()
            .and_then(|aid| self.personas.iter().find(|p| &p.id == aid))
            .map(|p| format!("{} {}", p.icon, p.name))
            .unwrap_or_else(|| strings.persona_none.to_string());
        ComboBox::from_id_salt("persona_active")
            .selected_text(active_display)
            .width(220.0)
            .show_ui(ui, |ui| {
                for p in &self.personas {
                    let display = if p.icon.is_empty() {
                        p.name.clone()
                    } else {
                        format!("{} {}", p.icon, p.name)
                    };
                    let mut selected = config.active_persona_id.as_ref() == Some(&p.id);
                    if ui.selectable_label(selected, display).clicked() {
                        config.active_persona_id = Some(p.id.clone());
                        selected = true;
                    }
                    let _ = selected;
                }
            });
        if config.active_persona_id != prev_active {
            // Rebuild edit buffer to reflect the newly selected persona.
            self.persona_edit_buf = config
                .active_persona_id
                .as_ref()
                .and_then(|aid| self.personas.iter().find(|p| &p.id == aid))
                .cloned();
            let _ = config.save();
        }
        // First-time init.
        if self.persona_edit_buf.is_none() {
            self.persona_edit_buf = config
                .active_persona_id
                .as_ref()
                .and_then(|aid| self.personas.iter().find(|p| &p.id == aid))
                .cloned();
        }

        ui.add_space(10.0);

        // ---- Editable fields ----
        let mut changed = false;
        let buf_id = self.persona_edit_buf.as_ref().map(|p| p.id.clone());
        if let Some(buf) = self.persona_edit_buf.as_mut() {
            row_label(ui, strings.persona_icon);
            if ui
                .add(
                    egui::TextEdit::singleline(&mut buf.icon)
                        .desired_width(80.0)
                        .font(FontId::monospace(13.0))
                        .hint_text("*"),
                )
                .changed()
            {
                changed = true;
            }
            ui.add_space(6.0);

            row_label(ui, strings.persona_name);
            if ui
                .add(
                    egui::TextEdit::singleline(&mut buf.name)
                        .desired_width(f32::INFINITY)
                        .font(FontId::monospace(11.5)),
                )
                .changed()
            {
                changed = true;
            }
            ui.add_space(6.0);

            row_label(ui, strings.persona_prompt);
            if ui
                .add(
                    egui::TextEdit::multiline(&mut buf.system_prompt)
                        .desired_width(f32::INFINITY)
                        .font(FontId::monospace(10.5))
                        .desired_rows(6),
                )
                .changed()
            {
                changed = true;
            }
        }

        // Persist edits immediately so the user doesn't need an extra save.
        if changed {
            if let (Some(store), Some(buf)) = (store, self.persona_edit_buf.as_ref()) {
                let _ = store.update_persona(
                    &buf.id,
                    buf.name.trim(),
                    &buf.system_prompt,
                    buf.icon.trim(),
                );
                self.personas = store.list_personas().unwrap_or_default();
            }
        }

        ui.add_space(12.0);

        // ---- Actions ----
        ui.horizontal(|ui| {
            let new_btn = ui.add(
                glass_button(strings.persona_new, theme::accent()),
            );
            if new_btn.clicked() {
                if let Some(store) = store {
                    if let Ok(new_id) = store.create_persona(
                        strings.persona_new_name,
                        &config.llm.system_prompt,
                        "*",
                    ) {
                        self.personas = store.list_personas().unwrap_or_default();
                        config.active_persona_id = Some(new_id.clone());
                        self.persona_edit_buf = self
                            .personas
                            .iter()
                            .find(|p| p.id == new_id)
                            .cloned();
                        let _ = config.save();
                    }
                }
            }

            // Don't allow deleting the last persona — keep at least one.
            let can_delete = self.personas.len() > 1;
            let del_btn = ui.add_enabled(
                can_delete,
                glass_button(strings.persona_delete, theme::accent_secondary()),
            );
            if del_btn.clicked() {
                if let (Some(store), Some(id)) = (store, buf_id) {
                    let _ = store.delete_persona(&id);
                    self.personas = store.list_personas().unwrap_or_default();
                    config.active_persona_id =
                        self.personas.first().map(|p| p.id.clone());
                    self.persona_edit_buf = config
                        .active_persona_id
                        .as_ref()
                        .and_then(|aid| self.personas.iter().find(|p| &p.id == aid))
                        .cloned();
                    // Sessions list also needs to refresh because some
                    // sessions may now have persona_id = NULL.
                    self.sessions = store.list_sessions().unwrap_or_default();
                    let _ = config.save();
                }
            }
        });
    }

    fn render_tab_behavior(&mut self, ui: &mut Ui, strings: &Strings, config: &mut Config) {
        row_label(ui, strings.settings_pet_name);
        ui.add(
            egui::TextEdit::singleline(&mut config.pet.name)
                .desired_width(f32::INFINITY)
                .font(FontId::monospace(11.5))
                .hint_text("BUDDY-7700"),
        );
        ui.add_space(8.0);

        row_label(ui, strings.settings_pet_persona);
        ui.label(
            RichText::new(strings.settings_pet_persona_hint)
                .color(theme::text_dim())
                .font(FontId::monospace(9.5)),
        );
        ui.add(
            egui::TextEdit::multiline(&mut config.pet.persona)
                .desired_width(f32::INFINITY)
                .font(FontId::monospace(10.5))
                .desired_rows(3),
        );
        ui.add_space(8.0);

        row_label(ui, strings.settings_birthday);
        ui.label(
            RichText::new(strings.settings_birthday_hint)
                .color(theme::text_dim())
                .font(FontId::monospace(9.5)),
        );
        ui.add(
            egui::TextEdit::singleline(&mut config.pet.birthday)
                .desired_width(120.0)
                .font(FontId::monospace(11.0))
                .hint_text("06-15"),
        );
        ui.add_space(4.0);
        ui.checkbox(&mut config.festival_overlay, strings.settings_festival);
        ui.add_space(12.0);

        row_label(ui, strings.settings_mood_override);
        ui.label(
            RichText::new(strings.settings_mood_override_hint)
                .color(theme::text_dim())
                .font(FontId::monospace(9.5)),
        );
        self.render_mood_override_chips(ui, strings, config);
        ui.add_space(12.0);

        ui.checkbox(&mut config.enable_snap, strings.settings_enable_snap);
        ui.add_space(4.0);

        ui.checkbox(&mut config.enable_wander, strings.settings_wander);
        ui.add_space(4.0);

        ui.checkbox(&mut config.enable_peek, strings.settings_peek);
        ui.add_space(8.0);

        // Chat panel size sliders
        row_label(ui, strings.settings_chat_size);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(strings.settings_chat_width)
                    .color(theme::text_dim())
                    .font(FontId::monospace(10.0)),
            );
            ui.add(egui::Slider::new(&mut config.chat_size.0, 280.0..=600.0).integer());
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(strings.settings_chat_height)
                    .color(theme::text_dim())
                    .font(FontId::monospace(10.0)),
            );
            ui.add(egui::Slider::new(&mut config.chat_size.1, 320.0..=800.0).integer());
        });
        ui.add_space(4.0);

        ui.checkbox(&mut config.enable_sound, strings.settings_sound);
        ui.add_space(4.0);

        ui.checkbox(&mut config.enable_tts, strings.settings_tts);
        ui.add_space(4.0);

        #[cfg(feature = "autostart")]
        {
            let prev_autostart = config.autostart;
            ui.checkbox(&mut config.autostart, strings.settings_autostart);
            if config.autostart != prev_autostart {
                let ok = crate::startup::set_enabled(config.autostart);
                if !ok {
                    config.autostart = prev_autostart;
                    self.settings_status =
                        Some(("// autostart toggle failed".into(), Instant::now()));
                } else {
                    // Persist immediately: this mutates external OS state, and
                    // the launch-time reconciliation treats config.autostart as
                    // the source of truth — without saving here, an unsaved
                    // toggle is silently reverted on the next launch.
                    let _ = config.save();
                }
            }
        }
        ui.add_space(8.0);

        #[cfg(feature = "hotkey")]
        {
            row_label(ui, strings.settings_hotkey);
            self.render_hotkey_capture(ui, strings, config);
        }

        ui.add_space(8.0);
        row_label(ui, strings.settings_fps);
        ui.horizontal(|ui| {
            let fps_label = if config.target_fps == 0 {
                format!("{} (30)", strings.fps_auto)
            } else {
                format!("{} FPS", config.target_fps)
            };
            ui.label(
                RichText::new(fps_label)
                    .color(theme::accent())
                    .font(FontId::monospace(10.5)),
            );
            if config.target_fps != 0 {
                if ui.add(
                    egui::Button::new(
                        RichText::new(strings.fps_auto)
                            .font(FontId::monospace(9.5)),
                    )
                    .rounding(4.0),
                ).clicked() {
                    config.target_fps = 0;
                }
            }
        });
        let mut fps_val = if config.target_fps == 0 { 30.0 } else { config.target_fps as f32 };
        if ui
            .add(egui::Slider::new(&mut fps_val, 10.0..=60.0).show_value(false))
            .changed()
        {
            config.target_fps = fps_val.round() as u32;
        }
    }

    /// Mood-override chip group: an [Auto] chip plus one per user-selectable
    /// Mood. Selecting a chip pins the pet's expression; [Auto] returns
    /// to context-driven moods.
    fn render_mood_override_chips(
        &mut self,
        ui: &mut Ui,
        strings: &Strings,
        config: &mut Config,
    ) {
        ui.horizontal_wrapped(|ui| {
            let auto_active = config.mood_override.is_none();
            let auto_text = RichText::new(strings.mood_auto)
                .font(FontId::monospace(10.5))
                .color(if auto_active {
                    theme::accent()
                } else {
                    theme::text_dim()
                })
                .strong();
            if ui
                .selectable_label(auto_active, auto_text)
                .clicked()
            {
                config.mood_override = None;
            }
            for &mood in crate::pet::Mood::all_user_selectable() {
                let active = config.mood_override == Some(mood);
                let color = mood.primary();
                let txt = RichText::new(mood.short_label())
                    .font(FontId::monospace(10.5))
                    .color(if active { color } else { theme::text_dim() })
                    .strong();
                if ui.selectable_label(active, txt).clicked() {
                    config.mood_override = Some(mood);
                }
            }
        });
    }

    #[cfg(feature = "hotkey")]
    fn render_hotkey_capture(&mut self, ui: &mut Ui, strings: &Strings, config: &mut Config) {
        if config.hotkey.is_empty() {
            config.hotkey = crate::hotkey::default_binding();
        }
        // If we're capturing, drain the next non-modifier key + mods into
        // a new binding.
        if self.hotkey_capturing {
            // Consume Escape up front so cancelling capture doesn't ALSO fire the
            // global Escape handler (which would close the whole chat panel).
            let cancelled = ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, eframe::egui::Key::Escape)
            });
            let captured = if cancelled {
                Some(Err(()))
            } else {
                ui.input(|i| {
                    for ev in &i.events {
                        if let eframe::egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } = ev
                        {
                            if let Some(b) =
                                crate::hotkey::egui_capture_to_binding(*key, *modifiers)
                            {
                                return Some(Ok(b));
                            }
                        }
                    }
                    None
                })
            };
            match captured {
                Some(Ok(new)) => {
                    if crate::hotkey::is_valid(&new) {
                        config.hotkey = new;
                        self.settings_status =
                            Some((strings.hotkey_bound.into(), Instant::now()));
                    } else {
                        self.settings_status =
                            Some((strings.hotkey_invalid.into(), Instant::now()));
                    }
                    self.hotkey_capturing = false;
                }
                Some(Err(_)) => {
                    // Escape — cancel capture, no change.
                    self.hotkey_capturing = false;
                }
                None => {}
            }
            // While capturing, force repaint so the prompt flashes / the
            // user gets feedback immediately on press.
            ui.ctx().request_repaint();
        }

        ui.horizontal(|ui| {
            let current = if config.hotkey.is_empty() {
                "—".to_string()
            } else {
                crate::hotkey::display(&config.hotkey)
            };
            let label = if self.hotkey_capturing {
                RichText::new(format!("[ {} ]", strings.hotkey_press_now))
                    .color(theme::accent_secondary())
                    .font(FontId::monospace(11.0))
            } else {
                RichText::new(current)
                    .color(theme::accent())
                    .font(FontId::monospace(11.5))
            };
            ui.label(label);
            if ui
                .button(
                    RichText::new(if self.hotkey_capturing {
                        strings.hotkey_cancel
                    } else {
                        strings.hotkey_rebind
                    })
                    .font(FontId::monospace(10.5)),
                )
                .clicked()
            {
                self.hotkey_capturing = !self.hotkey_capturing;
            }
            if ui
                .button(
                    RichText::new(strings.hotkey_reset).font(FontId::monospace(10.5)),
                )
                .clicked()
            {
                config.hotkey = crate::hotkey::default_binding();
                self.hotkey_capturing = false;
                self.settings_status =
                    Some((strings.hotkey_reset_ok.into(), Instant::now()));
            }
        });
        ui.label(
            RichText::new(strings.settings_hotkey_hint)
                .color(theme::text_dim())
                .font(FontId::monospace(9.5)),
        );
    }

    #[allow(unused_variables)]
    fn render_tab_about(&mut self, ui: &mut Ui, strings: &Strings, config: &mut Config) {
        ui.label(
            RichText::new(format!(
                "{} v{}",
                strings.about_version,
                env!("CARGO_PKG_VERSION")
            ))
            .color(theme::text())
            .font(FontId::monospace(11.5))
            .strong(),
        );
        ui.add_space(8.0);

        let path = config::config_path();
        ui.label(
            RichText::new(strings.about_config_path)
                .color(theme::text_dim())
                .font(FontId::monospace(10.5)),
        );
        ui.label(
            RichText::new(path.display().to_string())
                .color(theme::accent())
                .font(FontId::monospace(9.5)),
        );
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let open_btn = ui.add(
                glass_button(strings.about_open_config, theme::text()),
            );
            if open_btn.clicked() {
                reveal_in_file_manager(&path);
            }

            let clear_btn = ui.add(
                glass_button(strings.about_clear_history, theme::accent_secondary()),
            );
            if clear_btn.clicked() {
                self.messages.retain(|m| m.greeting);
                // Defer the DB delete to show() (no Store here). Without it the
                // rows survive and the history reappears on switch/restart.
                self.pending_clear_history = true;
            }
        });
        ui.add_space(6.0);

        let export_btn = ui.add(
            glass_button(strings.about_export_md, theme::accent_tertiary()),
        );
        if export_btn.clicked() {
            match self.export_current_session_md(strings) {
                Ok(p) => {
                    self.settings_status = Some((
                        format!("{} {}", strings.export_ok, p.display()),
                        Instant::now(),
                    ));
                }
                Err(e) => {
                    self.settings_status = Some((
                        format!("{} :: {}", strings.export_failed, e),
                        Instant::now(),
                    ));
                }
            }
        }

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let _export_cfg = ui.add(
                glass_button(strings.settings_export, theme::text()),
            );
            #[cfg(feature = "dialogs")]
            if _export_cfg.clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("TOML", &["toml"])
                    .set_file_name("cyber-buddy-config.toml")
                    .save_file()
                {
                    let mut snapshot = (*config).clone();
                    // Don't leak the API key into a portable file —
                    // serde-skip already drops it but the in-memory copy
                    // still has it; clear explicitly to be safe.
                    snapshot.llm.api_key.clear();
                    match toml::to_string_pretty(&snapshot) {
                        Ok(s) => match std::fs::write(&path, s) {
                            Ok(_) => {
                                self.settings_status = Some((
                                    format!("{} {}", strings.export_ok, path.display()),
                                    Instant::now(),
                                ));
                            }
                            Err(e) => {
                                self.settings_status = Some((
                                    format!("{} :: {}", strings.export_failed, e),
                                    Instant::now(),
                                ));
                            }
                        },
                        Err(e) => {
                            self.settings_status = Some((
                                format!("{} :: {}", strings.export_failed, e),
                                Instant::now(),
                            ));
                        }
                    }
                }
            }

            let _import_cfg = ui.add(
                glass_button(strings.settings_import, theme::text()),
            );
            #[cfg(feature = "dialogs")]
            if _import_cfg.clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("TOML", &["toml"])
                    .pick_file()
                {
                    match std::fs::read_to_string(&path)
                        .map_err(|e| format!("{e}"))
                        .and_then(|s| {
                            toml::from_str::<crate::config::Config>(&s)
                                .map_err(|e| format!("{e}"))
                        }) {
                        Ok(mut imported) => {
                            // Keep current API key — the imported file
                            // intentionally doesn't carry one (keyring is
                            // local to this machine).
                            imported.llm.api_key = config.llm.api_key.clone();
                            // Re-run the same float sanitization load() does:
                            // an imported TOML can carry NaN/inf pet_size or
                            // chat_size that would otherwise collapse the window
                            // to 0x0 and pin a CPU until the next launch.
                            imported.sanitize_floats();
                            *config = imported;
                            let _ = config.save();
                            self.settings_status = Some((
                                strings.settings_import_ok.to_string(),
                                Instant::now(),
                            ));
                        }
                        Err(e) => {
                            self.settings_status = Some((
                                format!("{} :: {}", strings.settings_import_fail, e),
                                Instant::now(),
                            ));
                        }
                    }
                }
            }
        });
        // ---- Shortcuts cheat-sheet ----
        ui.add_space(14.0);
        ui.label(
            RichText::new(strings.shortcuts_title)
                .color(theme::text())
                .font(FontId::monospace(11.0))
                .strong(),
        );
        ui.add_space(6.0);
        #[cfg(feature = "hotkey")]
        let hotkey_combo = crate::hotkey::display(&config.hotkey);
        #[cfg(not(feature = "hotkey"))]
        let hotkey_combo = String::from("—");
        let rows: [(&str, &str); 8] = [
            (strings.key_dblclick, strings.shortcut_dblclick),
            (strings.key_drag, strings.shortcut_drag),
            (strings.key_shift_drag, strings.shortcut_shift_drag),
            (strings.key_hover, strings.shortcut_hover),
            ("Esc", strings.shortcut_esc),
            ("Enter", strings.shortcut_enter),
            (hotkey_combo.as_str(), strings.shortcut_global),
            (strings.key_tray, strings.shortcut_tray),
        ];
        for (key, desc) in rows {
            ui.horizontal(|ui| {
                ui.add_sized(
                    [110.0, 16.0],
                    egui::Label::new(
                        RichText::new(key)
                            .color(theme::accent())
                            .font(FontId::monospace(10.0))
                            .strong(),
                    ),
                );
                ui.label(
                    RichText::new(desc)
                        .color(theme::text_dim())
                        .font(FontId::monospace(10.0)),
                );
            });
        }

        ui.add_space(12.0);
        ui.label(
            RichText::new("Powered by egui + Rust")
                .color(theme::text_dim())
                .font(FontId::monospace(9.0)),
        );
    }

    fn render_search(&mut self, ui: &mut Ui, strings: &Strings, store: Option<&Store>) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("?")
                    .color(theme::accent())
                    .font(FontId::monospace(14.0)),
            );
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.search_query)
                    .desired_width(f32::INFINITY)
                    .font(FontId::monospace(12.0))
                    .text_color(theme::accent())
                    .hint_text(
                        RichText::new(strings.search_hint)
                            .color(theme::text_dim())
                            .font(FontId::monospace(12.0)),
                    ),
            );
            if self.search_focus_next {
                resp.request_focus();
                self.search_focus_next = false;
            }
            // Live search: refresh on any change.
            if resp.changed() {
                self.search_results = match store {
                    Some(store) => store.search(&self.search_query).unwrap_or_default(),
                    None => Vec::new(),
                };
            }
        });

        ui.add_space(6.0);

        let mut switch_to: Option<String> = None;
        let avail_h = ui.available_height() - 8.0;
        egui::ScrollArea::vertical()
            .max_height(avail_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.search_results.is_empty() && !self.search_query.trim().is_empty() {
                    ui.label(
                        RichText::new(strings.search_no_results)
                            .color(theme::text_dim())
                            .font(FontId::monospace(11.0)),
                    );
                }
                for hit in &self.search_results {
                    let frame = egui::Frame::none()
                        .fill(theme::glass_surface())
                        .stroke(Stroke::new(0.5, theme::glass_border()))
                        .rounding(10.0)
                        .inner_margin(8.0);
                    let resp = frame
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let role_color = if hit.role == "user" {
                                    theme::accent_secondary()
                                } else {
                                    theme::accent()
                                };
                                ui.label(
                                    RichText::new(truncate(&hit.session_title, 26))
                                        .color(theme::text())
                                        .font(FontId::monospace(10.5))
                                        .strong(),
                                );
                                ui.label(
                                    RichText::new(hit.role.to_string())
                                        .color(role_color)
                                        .font(FontId::monospace(9.5)),
                                );
                                ui.label(
                                    RichText::new(fmt_full_local(hit.created_at))
                                        .color(theme::text_dim())
                                        .font(FontId::monospace(9.0)),
                                );
                            });
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(snippet_around(&hit.content, &self.search_query))
                                    .color(theme::text())
                                    .font(FontId::monospace(11.0)),
                            );
                        })
                        .response
                        .interact(egui::Sense::click());
                    if resp.clicked() {
                        switch_to = Some(hit.session_id.clone());
                    }
                    ui.add_space(4.0);
                }
            });

        if let (Some(sid), Some(store)) = (switch_to, store) {
            self.switch_session(sid, store, strings);
            self.mode = Mode::Chat;
        }
    }

    fn export_current_session_md(&self, strings: &Strings) -> Result<PathBuf, String> {
        let title = self
            .active_session_title()
            .unwrap_or_else(|| "session".to_string());
        let mut out = String::new();
        out.push_str(&format!("# {}\n\n", title));
        for m in self.messages.iter().filter(|m| !m.greeting && !m.pending) {
            let role = if m.from_user { "User" } else { "Buddy" };
            let ts = fmt_full_local(m.created_at);
            if ts.is_empty() {
                out.push_str(&format!("## {}\n\n", role));
            } else {
                out.push_str(&format!("## {} — {}\n\n", role, ts));
            }
            out.push_str(&m.text);
            out.push_str("\n\n");
        }

        let downloads = dirs::download_dir()
            .or_else(dirs::home_dir)
            .ok_or_else(|| "no download dir".to_string())?;
        let safe_title: String = title
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ') {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let safe_title = safe_title.trim().replace(' ', "-");
        let safe_title = if safe_title.is_empty() {
            "session".to_string()
        } else {
            safe_title
        };
        // Cap length (char-safe) so a long multibyte title can't blow past the
        // OS filename limit (NAME_MAX ~255 bytes; CJK is up to 3 bytes/char).
        let safe_title: String = safe_title.chars().take(48).collect();
        // Second precision so two exports of the same session within a minute
        // don't silently overwrite each other.
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        let path = downloads.join(format!("buddy-{}-{}.md", safe_title, stamp));
        std::fs::write(&path, out).map_err(|e| format!("{e}"))?;
        let _ = strings;
        Ok(path)
    }
}

// ────────────────────────────── helpers ──────────────────────────────

fn tab_button(ui: &mut Ui, current: &mut SettingsTab, this: SettingsTab, label: &str) {
    let selected = *current == this;
    let (color, fill, stroke) = if selected {
        let c = theme::accent();
        (
            theme::text(),
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 90),
            Stroke::new(1.0, c),
        )
    } else {
        (theme::text_dim(), Color32::TRANSPARENT, Stroke::NONE)
    };
    let btn = ui.add(
        egui::Button::new(
            RichText::new(label)
                .color(color)
                .font(FontId::monospace(10.5))
                .strong(),
        )
        .fill(fill)
        .stroke(stroke)
        .rounding(6.0),
    );
    if btn.clicked() {
        *current = this;
    }
}

fn row_label(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .color(theme::text_dim())
            .font(FontId::monospace(10.5))
            .strong(),
    );
}

fn glass_button(label: &str, text_color: Color32) -> egui::Button<'_> {
    egui::Button::new(
        RichText::new(label)
            .color(text_color)
            .font(FontId::monospace(10.5)),
    )
    .fill(theme::glass_surface())
    .stroke(Stroke::new(0.5, theme::glass_border()))
    .rounding(6.0)
}

fn apply_preset(config: &mut Config, p: &Preset) {
    config.llm.provider = p.provider;
    config.llm.base_url = p.base_url.to_string();
    config.llm.model = p.model.to_string();
}

fn provider_label(p: Provider, strings: &Strings) -> &'static str {
    match p {
        Provider::Local => strings.provider_local,
        Provider::OpenAiCompat => strings.provider_openai,
        Provider::Anthropic => strings.provider_anthropic,
    }
}

fn provider_short(p: Provider) -> &'static str {
    match p {
        Provider::Local => "local",
        Provider::OpenAiCompat => "openai-compat",
        Provider::Anthropic => "anthropic",
    }
}

enum MessageAction {
    Copy,
    Regenerate(usize),
    Delete(usize),
}

fn render_message(
    ui: &mut Ui,
    msg: &Message,
    idx: usize,
    strings: &Strings,
    md_cache: &mut CommonMarkCache,
) -> Option<MessageAction> {
    if msg.greeting {
        ui.label(
            RichText::new(&msg.text)
                .color(theme::text_dim())
                .font(FontId::monospace(10.5))
                .italics(),
        );
        return None;
    }

    let avail_w = ui.available_width();
    let bubble_w = (avail_w * 0.82).max(160.0).min(avail_w - 12.0);

    let anim_t = msg.appeared_at.elapsed().as_secs_f32() / 0.25;
    let anim_t = anim_t.min(1.0);
    let alpha_mul = anim_t;
    if anim_t < 1.0 {
        ui.ctx().request_repaint();
    }

    let base_fill = if msg.from_user {
        theme::bubble_user()
    } else {
        theme::bubble_assistant()
    };
    // Fade the bubble in by scaling ALL channels of the (premultiplied) base
    // toward transparent — scaling alpha alone would leave RGB > alpha (invalid
    // premultiplied), flashing the bubble too bright for the first ~250ms.
    let fill = Color32::from_rgba_premultiplied(
        (base_fill.r() as f32 * alpha_mul) as u8,
        (base_fill.g() as f32 * alpha_mul) as u8,
        (base_fill.b() as f32 * alpha_mul) as u8,
        (base_fill.a() as f32 * alpha_mul) as u8,
    );

    let use_markdown = !msg.from_user && !msg.pending;

    let pad_left = if msg.from_user {
        (avail_w - bubble_w - 4.0).max(0.0)
    } else {
        0.0
    };

    ui.horizontal(|ui| {
        if pad_left > 0.0 {
            ui.add_space(pad_left);
        }
        // Allocate an explicit-width box for the bubble. This is the
        // *strict* width constraint that nested widgets (including
        // CommonMarkViewer) honor when wrapping — `set_max_width` alone
        // wasn't enough.
        ui.allocate_ui_with_layout(
            egui::vec2(bubble_w, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                // Force wrap as the default text-layout mode for every
                // descendant widget in this sub-tree.
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

                egui::Frame::none()
                    .fill(fill)
                    .stroke(Stroke::new(0.5, {
                        let b = theme::glass_border();
                        Color32::from_rgba_premultiplied(
                            (b.r() as f32 * alpha_mul) as u8,
                            (b.g() as f32 * alpha_mul) as u8,
                            (b.b() as f32 * alpha_mul) as u8,
                            (b.a() as f32 * alpha_mul) as u8,
                        )
                    }))
                    .rounding(12.0)
                    .inner_margin(egui::Margin::symmetric(12.0, 9.0))
                    .show(ui, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

                        let ts = fmt_hm_local(msg.created_at);
                        let has_ts = !ts.is_empty();
                        if has_ts {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(ts)
                                            .color(fade_color(theme::text_dim(), alpha_mul))
                                            .font(FontId::monospace(8.5)),
                                    );
                                },
                            );
                            ui.add_space(2.0);
                        }

                        if use_markdown {
                            if alpha_mul >= 1.0 {
                                CommonMarkViewer::new()
                                    .max_image_width(Some(bubble_w as usize))
                                    .show(ui, md_cache, &msg.text);
                            } else {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&msg.text)
                                            .color(fade_color(theme::text(), alpha_mul))
                                            .font(FontId::monospace(11.5)),
                                    )
                                    .wrap(),
                                );
                            }
                        } else {
                            let base_color = if msg.pending {
                                theme::text_dim()
                            } else {
                                theme::text()
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&msg.text)
                                        .color(fade_color(base_color, alpha_mul))
                                        .font(FontId::monospace(11.5)),
                                )
                                .wrap(),
                            );
                        }
                    });
            },
        );
    });

    if msg.pending || anim_t < 1.0 {
        return None;
    }

    let mut action: Option<MessageAction> = None;
    ui.horizontal(|ui| {
        if pad_left > 0.0 {
            ui.add_space(pad_left + 6.0);
        } else {
            ui.add_space(6.0);
        }
        if action_button(ui, strings.action_copy, theme::text_dim()).clicked() {
            action = Some(MessageAction::Copy);
        }
        if msg.from_user {
            if action_button(ui, strings.action_regenerate, theme::text_dim()).clicked() {
                action = Some(MessageAction::Regenerate(idx));
            }
        } else if idx > 0
            && action_button(ui, strings.action_regenerate, theme::text_dim()).clicked()
        {
            // Only draw regenerate on an assistant bubble that actually has a
            // preceding message to re-run (short-circuit keeps it hidden at
            // idx 0 instead of showing a dead button).
            action = Some(MessageAction::Regenerate(idx - 1));
        }
        if action_button(ui, "✕", theme::text_dim()).clicked() {
            action = Some(MessageAction::Delete(idx));
        }
    });

    action
}

fn fade_color(c: Color32, t: f32) -> Color32 {
    Color32::from_rgba_premultiplied(
        (c.r() as f32 * t) as u8,
        (c.g() as f32 * t) as u8,
        (c.b() as f32 * t) as u8,
        (c.a() as f32 * t) as u8,
    )
}

fn action_button(ui: &mut Ui, label: &str, color: Color32) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .color(color)
                .font(FontId::monospace(9.0)),
        )
        .frame(false),
    )
}

fn build_full_system_prompt(config: &Config, persona_prompt: Option<&str>) -> String {
    let mut s = String::new();
    let name = config.pet.name.trim();
    let persona = config.pet.persona.trim();
    if !name.is_empty() {
        s.push_str(&format!("Your name is {}. ", name));
    }
    if !persona.is_empty() {
        s.push_str(persona);
        s.push_str("\n\n");
    }
    // Persona prompt (if the active session has one) replaces the global
    // system_prompt as the base. Otherwise fall back to the LLM config one.
    let base = persona_prompt
        .filter(|p| !p.trim().is_empty())
        .unwrap_or(&config.llm.system_prompt);
    s.push_str(base);
    s
}

fn local_command(lower: &str, strings: &Strings) -> Option<String> {
    let lower = lower.trim();
    if lower == "/help" {
        return Some(strings.help_text.to_string());
    }
    if lower == "/status" {
        return Some("// CPU: 42% // MEM: 1.21GW // MOOD: VIBING".into());
    }
    if lower == "/name" {
        return Some("// DESIGNATION: BUDDY-7700 // CALLSIGN: NEON".into());
    }
    if lower == "/joke" {
        return Some("// 为什么程序员喜欢黑暗模式? 因为光会吸引 bug. // why do devs prefer dark mode? light attracts bugs.".into());
    }
    if lower == "/bye" {
        return Some("// SIGNAL FADING… stay sharp, choomba.".into());
    }
    if lower == "/config" || lower == "/settings" {
        return Some("// 点击右上角 ⚙ 进入设置 / click ⚙ to open settings".into());
    }
    None
}

/// Turn a raw LLM error (from `llm::format_err`: `"HTTP <code>: …"`,
/// `"network: …"`, or `"missing API key"`) into a friendly, localized hint that
/// tells a BYOK user what to actually do, while keeping the technical detail
/// appended for debugging.
fn friendly_llm_error(raw: &str, s: &Strings) -> String {
    let hint = if let Some(code) = raw
        .strip_prefix("HTTP ")
        .and_then(|r| r.split(':').next())
        .and_then(|c| c.trim().parse::<u16>().ok())
    {
        match code {
            // auth / billing — the key or account is the problem
            401 | 402 | 403 => s.err_auth,
            // request reached the server but was rejected: bad model name,
            // wrong endpoint, or malformed request (the common BYOK mistakes)
            400 | 404 | 422 => s.err_not_found,
            // transient — back off and retry
            408 | 429 => s.err_rate_limit,
            // other 3xx/4xx (redirect, 405, 409, 451, …): the endpoint/URL or
            // request is the problem, not a server outage — point at the config.
            300..=499 => s.err_not_found,
            500..=599 => s.err_server,
            _ => s.err_server, // any other status: it reached the server, not a network fault
        }
    } else if raw.contains("API key") {
        s.err_auth
    } else {
        // no HTTP status ⇒ a transport/connection failure (ureq "network: …")
        s.error_network
    };
    format!("{hint} :: {raw}")
}

fn canned_reply(input: &str, strings: &Strings) -> String {
    let lower = input.trim();
    if lower.contains("help") || lower.contains("帮助") {
        return strings.help_text.to_string();
    }
    if lower.contains("hello")
        || lower.starts_with("hi")
        || lower.contains("你好")
        || lower.contains("hey")
    {
        return "// SCAN COMPLETE :: 欢迎回来 / welcome back, operator.".into();
    }
    if lower.contains("love") || lower.contains("喜欢") {
        return "// AFFECTION SUBROUTINE ENGAGED <3".into();
    }
    if lower.contains("name") || lower.contains("名字") {
        return "// DESIGNATION: BUDDY-7700".into();
    }
    format!(
        "// ECHO :: \"{}\"  // 没匹配到协议 / no protocol match. /help",
        truncate(input, 60)
    )
}

fn greetings_for(strings: &Strings) -> Vec<Message> {
    let now = Instant::now();
    vec![
        Message {
            from_user: false,
            text: strings.greeting_1.into(),
            greeting: true,
            pending: false,
            created_at: 0,
            appeared_at: now,
        },
        Message {
            from_user: false,
            text: strings.greeting_2.into(),
            greeting: true,
            pending: false,
            created_at: 0,
            appeared_at: now,
        },
    ]
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn fmt_hm_local(secs: i64) -> String {
    if secs == 0 {
        return String::new();
    }
    chrono::Local
        .timestamp_opt(secs, 0)
        .single()
        .map(|t| t.format("%H:%M").to_string())
        .unwrap_or_default()
}

fn fmt_full_local(secs: i64) -> String {
    if secs == 0 {
        return String::new();
    }
    chrono::Local
        .timestamp_opt(secs, 0)
        .single()
        .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

fn is_default_title(title: &str) -> bool {
    // Only the actual generated prefixes — NOT a bare "Session", which would
    // misclassify a user title like "Session planning 2026" as auto-default and
    // let the background LLM rename clobber it.
    let t = title.trim();
    t.starts_with("新会话") || t.starts_with("New session")
}

fn clean_title(s: &str) -> String {
    // Strip wrapping quotes/punctuation and grab the first non-empty line.
    let cleaned: String = s
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '“' | '”' | '。' | '.' | '#' | '-' | '*' | '`' | '【' | '】' | '[' | ']')
        })
        .trim()
        .chars()
        .take(40)
        .collect();
    cleaned
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(n).collect();
        out.push('…');
        out
    }
}

/// Show up to ~120 chars of `text`, centered around the first case-insensitive
/// occurrence of `query`. Used by the search result list to give context.
fn snippet_around(text: &str, query: &str) -> String {
    const WIN: usize = 60;
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return truncate(text, 120);
    }
    let lower = text.to_lowercase();
    let Some(byte_idx) = lower.find(&q) else {
        return truncate(text, 120);
    };
    // Char offset of the match, measured in the LOWERCASED string — `byte_idx`
    // came from `lower.find`, so `lower[..byte_idx]` is always on a char
    // boundary (the old `text[..byte_idx]` panicked, because case folding can
    // shift byte lengths, e.g. ẞ→ß / İ→i̇ / ligatures). We index the original
    // text's char vector by the same ordinal; folding can also shift char
    // counts, so we clamp — the ±60 window stays centred and never slices
    // mid-codepoint.
    let char_idx = lower[..byte_idx].chars().count();
    let chars: Vec<char> = text.chars().collect();
    let start_char = char_idx.saturating_sub(WIN).min(chars.len());
    let end_char = (char_idx + q.chars().count() + WIN)
        .min(chars.len())
        .max(start_char);
    let mut out = String::new();
    if start_char > 0 {
        out.push('…');
    }
    out.extend(&chars[start_char..end_char]);
    if end_char < chars.len() {
        out.push('…');
    }
    out
}

fn read_dropped_file(file: &egui::DroppedFile) -> Option<String> {
    const MAX_SIZE: u64 = 512_000;
    if let Some(bytes) = &file.bytes {
        return String::from_utf8(bytes.to_vec()).ok().map(|s| truncate(&s, 8000));
    }
    if let Some(path) = &file.path {
        let meta = std::fs::metadata(path).ok()?;
        // Only read REGULAR files. A FIFO/socket/device reports len()==0 (passing
        // the size check), and read_to_string on a FIFO blocks the UI thread
        // forever waiting for a writer — freezing the whole app on a hostile drop.
        if !meta.is_file() {
            return None;
        }
        if meta.len() > MAX_SIZE {
            return Some(format!("(file too large: {} bytes)", meta.len()));
        }
        return std::fs::read_to_string(path).ok().map(|s| truncate(&s, 8000));
    }
    None
}

fn reveal_in_file_manager(path: &std::path::Path) {
    let dir = path.parent().unwrap_or(path);
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(dir).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(dir).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{strings, Lang};

    #[test]
    fn llm_error_is_classified_by_status() {
        let s = strings(Lang::EnUs);
        let pick = |raw: &str| friendly_llm_error(raw, s);
        // reached-the-server failures map to actionable hints, not "network error"
        assert!(pick("HTTP 401: bad key").starts_with(s.err_auth));
        assert!(pick("HTTP 402: pay up").starts_with(s.err_auth));
        assert!(pick("HTTP 400: unknown model").starts_with(s.err_not_found));
        assert!(pick("HTTP 404: no route").starts_with(s.err_not_found));
        assert!(pick("HTTP 422: bad payload").starts_with(s.err_not_found));
        assert!(pick("HTTP 429: slow down").starts_with(s.err_rate_limit));
        assert!(pick("HTTP 503: boom").starts_with(s.err_server));
        // only a transport failure (no HTTP status) is a network error
        assert!(pick("network: dns failure").starts_with(s.error_network));
        assert!(pick("missing API key").starts_with(s.err_auth));
        // the raw detail is always preserved for debugging
        assert!(pick("HTTP 400: foo").contains("HTTP 400: foo"));
    }

    #[test]
    fn is_default_title_only_matches_generated_prefixes() {
        assert!(is_default_title("新会话 3"));
        assert!(is_default_title("New session 2"));
        // a user title that merely starts with "Session" must NOT be treated as
        // an auto-default (or the LLM rename would clobber it)
        assert!(!is_default_title("Session planning 2026"));
        assert!(!is_default_title("My chat"));
    }

    // Regression: snippet_around used to slice the original text with a byte
    // offset taken from the lowercased copy. Characters whose lowercase form has
    // a different byte length (ẞ→ß, İ→i̇, ﬀ ligature) shifted the offset onto a
    // non-char-boundary and panicked. These must all return without panicking.
    #[test]
    fn snippet_around_handles_case_fold_length_shifts() {
        let cases = [
            ("GROẞARTIG hello world", "artig"),     // ẞ (3 bytes) → ß (2 bytes)
            ("İstanbul is a city", "stanbul"),       // İ → i̇ (grows a codepoint)
            ("oﬀer the ﬁle now", "er"),              // ligatures
            ("plain ascii text here", "ascii"),      // ordinary path
            ("中文消息里的搜索词测试", "搜索"),        // multibyte, no case fold
            ("edge", "edge"),                         // match at index 0
        ];
        for (text, query) in cases {
            let out = snippet_around(text, query);
            assert!(!out.is_empty(), "snippet for {text:?}/{query:?} was empty");
        }
    }
}
