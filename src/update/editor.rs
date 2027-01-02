//! Update handlers for the integrated terminal and the code editor.

use crate::app::App;
use crate::message::Message;
use crate::state::*;
use crate::terminal::TermEvent;
use iced::Task;
use std::path::PathBuf;
use std::time::Instant;

impl App {
    // =====================================================================
    // Terminal events
    // =====================================================================

    pub(crate) fn handle_term_event(&mut self, ev: TermEvent) -> Task<Message> {
        match ev {
            TermEvent::Output(_, _) => Task::none(),
            TermEvent::Exited(id) => {
                let was_active = self.terminal_ui.active == Some(id);
                if was_active {
                    let next = self.terminals.sessions.iter().find(|s| s.id != id && s.is_alive()).map(|s| s.id);
                    self.terminal_ui.active = next;
                    self.toast(BadgeKind::Info, "Terminal process exited.");
                }
                Task::none()
            }
        }
    }

    // =====================================================================
    // Terminal UI
    // =====================================================================

    fn open_terminal(&mut self, shell_override: Option<&str>) -> Task<Message> {
        let cwd = if self.terminal_ui.cwd.is_dir() {
            self.terminal_ui.cwd.clone()
        } else if let Some(local) = &self.local.current {
            local.path.clone()
        } else {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        };
        let (rows, cols) = {
            let (r, c) = self.terminal_ui.last_size;
            (r.max(5), c.max(20))
        };
        let previous = self.terminals.workspace_shell.clone();
        if let Some(shell) = shell_override {
            self.terminals.workspace_shell = Some(shell.to_string());
        }
        let result = self.terminals.open(&cwd, None, rows, cols);
        self.terminals.workspace_shell = previous;
        match result {
            Ok(id) => {
                self.terminal_ui.active = Some(id);
                self.terminal_ui.focused = true;
                self.terminal_ui.show_shells = false;
            }
            Err(e) => {
                self.terminal_ui.focused = false;
                self.toast_error(format!("Terminal: {e}"));
            }
        }
        Task::none()
    }

    fn recompute_terminal_search(&mut self) {
        let Some(id) = self.terminal_ui.active else {
            self.terminal_ui.search_results.clear();
            self.terminal_ui.search_index = 0;
            return;
        };
        let lines = self.terminals.get(id).map(|s| s.all_lines()).unwrap_or_default();
        self.terminal_ui.search_results = crate::terminal::search_lines(&lines, &self.terminal_ui.search_query, 120);
        self.terminal_ui.search_index = 0;
    }

    /// Copies the selected visible terminal rows to the clipboard. Returns false when nothing is selected.
    pub(crate) fn copy_terminal_selection(&mut self, session_id: u64) -> bool {
        let Some((a, b)) = self.terminal_ui.selection else {
            return false;
        };
        let Some(session) = self.terminals.get(session_id) else {
            return false;
        };
        let rows: Vec<String> = session.with_screen(|sc| {
            let (_, cols) = sc.size();
            sc.rows(0, cols).collect()
        });
        let text = crate::terminal::selection_text_from_rows(&rows, a, b);
        if text.trim().is_empty() {
            self.toast(BadgeKind::Info, "The selected terminal rows are empty.");
            return true;
        }
        match arboard::Clipboard::new().and_then(|mut clip| clip.set_text(text)) {
            Ok(()) => self.toast_success("Copied selected terminal text."),
            Err(e) => self.toast_error(format!("Could not copy terminal text: {e}")),
        }
        true
    }

    pub(crate) fn update_terminal_ui(&mut self, msg: TerminalMsg) -> Task<Message> {
        match msg {
            TerminalMsg::New | TerminalMsg::NewInCwd => self.open_terminal(None),
            TerminalMsg::NewWithShell(shell) => self.open_terminal(Some(&shell)),
            TerminalMsg::Select(id) | TerminalMsg::Focus(id) => {
                if self.terminals.get(id).is_some() {
                    if self.terminal_ui.active != Some(id) {
                        self.terminal_ui.selection = None;
                    }
                    self.terminal_ui.active = Some(id);
                    self.terminal_ui.focused = true;
                    if self.terminal_ui.search_open {
                        self.recompute_terminal_search();
                    }
                }
                Task::none()
            }
            TerminalMsg::Blur => {
                self.terminal_ui.focused = false;
                Task::none()
            }
            TerminalMsg::Close(id) => {
                self.terminals.close(id);
                if self.terminal_ui.active == Some(id) {
                    self.terminal_ui.active = self.terminals.sessions.last().map(|s| s.id);
                    self.terminal_ui.selection = None;
                }
                self.terminal_ui.show_shells = false;
                if self.terminal_ui.search_open {
                    self.recompute_terminal_search();
                }
                Task::none()
            }
            TerminalMsg::Exited(id) => self.handle_term_event(TermEvent::Exited(id)),
            TerminalMsg::SetCwd(path) => {
                self.terminal_ui.cwd = path;
                Task::none()
            }
            TerminalMsg::ToggleShellMenu => {
                self.terminal_ui.show_shells = !self.terminal_ui.show_shells;
                Task::none()
            }
            TerminalMsg::ToggleSearch => {
                self.terminal_ui.search_open = !self.terminal_ui.search_open;
                if self.terminal_ui.search_open {
                    self.terminal_ui.focused = false;
                    self.recompute_terminal_search();
                }
                Task::none()
            }
            TerminalMsg::SearchQuery(v) => {
                self.terminal_ui.search_query = v;
                self.recompute_terminal_search();
                Task::none()
            }
            TerminalMsg::SearchNext => {
                let len = self.terminal_ui.search_results.len();
                if len > 0 {
                    self.terminal_ui.search_index = (self.terminal_ui.search_index + 1) % len;
                }
                Task::none()
            }
            TerminalMsg::SearchPrev => {
                let len = self.terminal_ui.search_results.len();
                if len > 0 {
                    self.terminal_ui.search_index = (self.terminal_ui.search_index + len - 1) % len;
                }
                Task::none()
            }
            TerminalMsg::CloseSearch => {
                self.terminal_ui.search_open = false;
                self.terminal_ui.search_query.clear();
                self.terminal_ui.search_results.clear();
                self.terminal_ui.search_index = 0;
                Task::none()
            }
            TerminalMsg::SelectRow { session, row } => {
                if self.terminals.get(session).is_some() {
                    self.terminal_ui.active = Some(session);
                    self.terminal_ui.focused = true;
                    self.terminal_ui.selection = match self.terminal_ui.selection {
                        None => Some((row, row)),
                        Some((a, b)) if a == b && a == row => None,
                        Some((a, b)) if a == b => Some((a.min(row), a.max(row))),
                        Some(_) => Some((row, row)),
                    };
                }
                Task::none()
            }
            TerminalMsg::ClearSelection => {
                self.terminal_ui.selection = None;
                Task::none()
            }
            TerminalMsg::CopySelection => {
                let Some(id) = self.terminal_ui.active else {
                    self.toast(BadgeKind::Info, "No terminal session is active.");
                    return Task::none();
                };
                if !self.copy_terminal_selection(id) {
                    self.toast(BadgeKind::Info, "Click a terminal row, then another row to select lines before copying.");
                }
                Task::none()
            }
        }
    }

    // =====================================================================
    // Editor
    // =====================================================================

    fn open_local_file_loaded(&mut self, path: PathBuf, result: Result<String, String>) -> Task<Message> {
        match result {
            Ok(text) => {
                let id = self.editor.next_id;
                self.editor.next_id += 1;
                let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into_owned());
                let hint = path.to_string_lossy().into_owned();
                let content = iced::widget::text_editor::Content::with_text(&text);
                self.editor.files.push(OpenFile {
                    id,
                    title,
                    path: Some(path),
                    remote: None,
                    content,
                    saved_text: text,
                    syntax_hint: hint,
                    loading: false,
                    error: None,
                });
                self.editor.active = Some(id);
                self.editor.find_matches.clear();
                self.editor.find_open = false;
                let nav = if !matches!(self.route, Route::Editor) { self.navigate(Route::Editor) } else { Task::none() };
                nav
            }
            Err(e) => {
                self.toast_error(format!("Could not open file: {e}"));
                Task::none()
            }
        }
    }

    pub(crate) fn close_editor_file(&mut self, id: u64) -> Task<Message> {
        let Some(pos) = self.editor.files.iter().position(|f| f.id == id) else {
            return Task::none();
        };
        self.editor.files.remove(pos);
        if self.editor.active == Some(id) {
            let next = self.editor.files.get(pos).or_else(|| self.editor.files.last()).map(|f| f.id);
            self.editor.active = next;
            self.recompute_find();
        }
        Task::none()
    }

    /// Recomputes find matches for the active file (line index + preview text).
    pub(crate) fn recompute_find(&mut self) {
        let query = self.editor.find_query.clone();
        let Some(file) = self.editor.active_file() else {
            self.editor.find_matches.clear();
            return;
        };
        if !self.editor.find_open || query.is_empty() {
            self.editor.find_matches.clear();
            return;
        }
        let needle = query.to_lowercase();
        let text = file.content.text();
        let mut matches = Vec::new();
        for (i, line) in text.lines().enumerate() {
            if line.to_lowercase().contains(&needle) {
                matches.push((i, crate::util::truncate(line.trim(), 140)));
                if matches.len() >= 300 {
                    break;
                }
            }
        }
        self.editor.find_matches = matches;
    }

    pub(crate) fn update_editor(&mut self, msg: EditorMsg) -> Task<Message> {
        match msg {
            EditorMsg::Action(id, action) => {
                let tab_size = self.settings.editor_tab_size.clamp(1, 8);
                let is_tab = matches!(
                    &action,
                    iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert('\t'))
                );
                if let Some(file) = self.editor.files.iter_mut().find(|f| f.id == id) {
                    if !file.loading {
                        if is_tab {
                            for _ in 0..tab_size {
                                let _ = file
                                    .content
                                    .perform(iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert(' ')));
                            }
                        } else {
                            let _ = file.content.perform(action);
                        }
                    }
                }
                if self.editor.active == Some(id) {
                    self.recompute_find();
                }
                Task::none()
            }
            EditorMsg::Select(id) => {
                if self.editor.files.iter().any(|f| f.id == id) {
                    self.editor.active = Some(id);
                    self.recompute_find();
                }
                Task::none()
            }
            EditorMsg::Close(id) => {
                let dirty = self.editor.files.iter().find(|f| f.id == id).map(|f| f.is_dirty()).unwrap_or(false);
                if dirty {
                    self.confirm("Close without saving?", "This file has unsaved changes. They will be lost if you close it now.", "Close without saving", true, PendingAction::CloseEditorFile { id });
                    Task::none()
                } else {
                    self.close_editor_file(id)
                }
            }
            EditorMsg::OpenDialog => Task::perform(
                crate::update::run_blocking(move || rfd::FileDialog::new().set_title("Open file in editor").pick_file().ok_or_else(|| "No file selected.".to_string())),
                |r| match r {
                    Ok(Ok(path)) => Message::Editor(EditorMsg::OpenLocalPath(path)),
                    Ok(Err(e)) => Message::Editor(EditorMsg::OpenLocalPath(PathBuf::from(format!("\u{0}{e}")))),
                    Err(e) => Message::Editor(EditorMsg::OpenLocalPath(PathBuf::from(format!("\u{0}{e}")))),
                },
            ),
            EditorMsg::OpenLocalPath(path) => {
                let path_str = path.to_string_lossy().into_owned();
                // Errors from the file dialog are passed as "\0message".
                if let Some(err) = path_str.strip_prefix('\u{0}') {
                    if err != "No file selected." {
                        self.toast_error(err.to_string());
                    }
                    return Task::none();
                }
                if let Some(existing) = self.editor.files.iter().find(|f| f.path.as_deref() == Some(path.as_path())) {
                    self.editor.active = Some(existing.id);
                    let nav = if !matches!(self.route, Route::Editor) { self.navigate(Route::Editor) } else { Task::none() };
                    return nav;
                }
                let p2 = path.clone();
                Task::perform(
                    crate::update::run_blocking(move || std::fs::read(&p2).map_err(|e| format!("{e}"))),
                    move |r| Message::Editor(EditorMsg::OpenLocalFileLoaded { path: path.clone(), result: r.and_then(|x| x).and_then(to_text) }),
                )
            }
            EditorMsg::OpenLocalFileLoaded { path, result } => self.open_local_file_loaded(path, result),
            EditorMsg::OpenRemote { owner, repo, path, branch } => {
                if let Some(existing) = self.editor.files.iter().find(|f| f.remote.as_ref().map(|t| t.owner == owner && t.repo == repo && t.path == path && t.branch == branch).unwrap_or(false)) {
                    self.editor.active = Some(existing.id);
                    let nav = if !matches!(self.route, Route::Editor) { self.navigate(Route::Editor) } else { Task::none() };
                    return nav;
                }
                let Some(gh) = self.api_client() else {
                    self.toast(BadgeKind::Warning, "Sign in to open files from GitHub.");
                    return Task::none();
                };
                self.editor.pending_remote = Some(RemoteTarget { owner: owner.clone(), repo: repo.clone(), path: path.clone(), sha: String::new(), branch: branch.clone() });
                let p2 = path.clone();
                Task::perform(
                    async move {
                        let item = gh.content_file(&owner, &repo, &p2, Some(&branch)).await.map_err(|e| e.user_message())?;
                        let bytes = match item.decoded_content() {
                            Some(b) => b,
                            None => gh.raw_content(&owner, &repo, &p2, Some(&branch)).await.map_err(|e| e.user_message())?,
                        };
                        Ok::<(String, String), String>((to_text(bytes.clone())?, item.sha.clone()))
                    },
                    move |r| Message::Editor(EditorMsg::RemoteLoaded { path: path.clone(), result: r }),
                )
            }
            EditorMsg::RemoteLoaded { path, result } => {
                let target = self.editor.pending_remote.take().filter(|t| t.path == path);
                match result {
                    Ok((text, sha)) => {
                        let Some(mut target) = target else {
                            return Task::none();
                        };
                        target.sha = sha;
                        let id = self.editor.next_id;
                        self.editor.next_id += 1;
                        let title = path.rsplit('/').next().unwrap_or(&path).to_string();
                        let hint = format!("{}/{}", target.repo, path);
                        let content = iced::widget::text_editor::Content::with_text(&text);
                        self.editor.files.push(OpenFile {
                            id,
                            title,
                            path: None,
                            remote: Some(target),
                            content,
                            saved_text: text,
                            syntax_hint: hint,
                            loading: false,
                            error: None,
                        });
                        self.editor.active = Some(id);
                        let nav = if !matches!(self.route, Route::Editor) { self.navigate(Route::Editor) } else { Task::none() };
                        nav
                    }
                    Err(e) => {
                        self.toast_error(format!("Could not open file: {e}"));
                        Task::none()
                    }
                }
            }
            EditorMsg::SaveActive => {
                if self.editor.saving {
                    return Task::none();
                }
                let Some(file) = self.editor.active_file() else {
                    return Task::none();
                };
                if file.loading {
                    return Task::none();
                }
                if !file.is_dirty() {
                    self.toast(BadgeKind::Info, "No unsaved changes.");
                    return Task::none();
                }
                let id = file.id;
                let text = file.content.text();
                let local_path = file.path.clone();
                let remote_target = file.remote.clone();
                self.editor.saving = true;
                self.editor.pending_saves = 1;
                if let Some(path) = local_path {
                    let p2 = path.clone();
                    let t2 = text.clone();
                    let saved = text.clone();
                    Task::perform(
                        crate::update::run_blocking(move || std::fs::write(&p2, t2.as_bytes()).map_err(|e| format!("{e}"))),
                        move |r| Message::Editor(EditorMsg::LocalSaved {
                            id,
                            path: path.clone(),
                            text: saved.clone(),
                            result: r.and_then(|x| x).map(|_| "Saved.".to_string()),
                        }),
                    )
                } else if let Some(target) = remote_target {
                    let Some(gh) = self.api_client() else {
                        self.editor.saving = false;
                        self.editor.pending_saves = 0;
                        self.toast(BadgeKind::Warning, "Sign in to save files to GitHub.");
                        return Task::none();
                    };
                    let message = format!("Update {} from Patchwork", target.path);
                    let p = target.path.clone();
                    let saved = text.clone();
                    Task::perform(
                        async move {
                            let v = gh
                                .put_file(&target.owner, &target.repo, &target.path, &message, text.as_bytes(), Some(&target.sha), Some(&target.branch))
                                .await
                                .map_err(|e| e.user_message())?;
                            let sha = v.get("content").and_then(|c| c.get("sha")).and_then(|s| s.as_str()).unwrap_or("").to_string();
                            Ok::<String, String>(sha)
                        },
                        move |r| Message::Editor(EditorMsg::RemoteSaved {
                            id,
                            path: p.clone(),
                            text: saved.clone(),
                            result: r,
                        }),
                    )
                } else {
                    self.editor.saving = false;
                    self.editor.pending_saves = 0;
                    Task::none()
                }
            }
            EditorMsg::LocalSaved { id, path, text, result } => {
                self.editor.pending_saves = self.editor.pending_saves.saturating_sub(1);
                self.editor.saving = self.editor.pending_saves > 0;
                match result {
                    Ok(_) => {
                        if let Some(file) = self.editor.files.iter_mut().find(|f| f.id == id) {
                            file.saved_text = text;
                            file.error = None;
                        }
                        self.editor.status = Some((format!("Saved {}", path.display()), Instant::now()));
                        self.toast_success(format!("Saved {}", path.display()));
                    }
                    Err(e) => {
                        self.editor.status = Some((format!("Save failed: {e}"), Instant::now()));
                        self.toast_error(format!("Save failed: {e}"));
                    }
                }
                Task::none()
            }
            EditorMsg::RemoteSaved { id, path, text, result } => {
                self.editor.pending_saves = self.editor.pending_saves.saturating_sub(1);
                self.editor.saving = self.editor.pending_saves > 0;
                match result {
                    Ok(sha) => {
                        if let Some(file) = self.editor.files.iter_mut().find(|f| f.id == id) {
                            file.saved_text = text;
                            file.error = None;
                            if let Some(t) = file.remote.as_mut() {
                                if !sha.is_empty() {
                                    t.sha = sha;
                                }
                            }
                        }
                        self.editor.status = Some((format!("Committed {path} to GitHub"), Instant::now()));
                        self.toast_success(format!("Committed {path} to GitHub."));
                    }
                    Err(e) => {
                        self.editor.status = Some((format!("Save failed: {e}"), Instant::now()));
                        self.toast_error(format!("Save failed: {e}"));
                    }
                }
                Task::none()
            }
            EditorMsg::SaveAll => {
                if self.editor.saving {
                    return Task::none();
                }
                let dirty: Vec<(u64, String, Option<PathBuf>, Option<RemoteTarget>)> = self
                    .editor
                    .files
                    .iter()
                    .filter(|f| f.is_dirty() && !f.loading)
                    .map(|f| (f.id, f.content.text(), f.path.clone(), f.remote.clone()))
                    .collect();
                if dirty.is_empty() {
                    self.toast(BadgeKind::Info, "No unsaved changes.");
                    return Task::none();
                }
                let gh = self.api_client();
                let mut tasks: Vec<Task<Message>> = Vec::new();
                for (id, text, path, remote) in dirty {
                    if let Some(path) = path {
                        let p2 = path.clone();
                        let t2 = text.clone();
                        let saved = text.clone();
                        tasks.push(Task::perform(
                            crate::update::run_blocking(move || std::fs::write(&p2, t2.as_bytes()).map_err(|e| format!("{e}"))),
                            move |r| {
                                Message::Editor(EditorMsg::LocalSaved {
                                    id,
                                    path: path.clone(),
                                    text: saved.clone(),
                                    result: r.and_then(|x| x).map(|_| "Saved.".to_string()),
                                })
                            },
                        ));
                    } else if let Some(target) = remote {
                        let Some(client) = gh.clone() else {
                            self.toast(BadgeKind::Warning, "Sign in to save GitHub files.");
                            continue;
                        };
                        let message = format!("Update {} from Patchwork", target.path);
                        let p = target.path.clone();
                        let saved = text.clone();
                        tasks.push(Task::perform(
                            async move {
                                let v = client
                                    .put_file(&target.owner, &target.repo, &target.path, &message, text.as_bytes(), Some(&target.sha), Some(&target.branch))
                                    .await
                                    .map_err(|e| e.user_message())?;
                                Ok::<String, String>(
                                    v.get("content").and_then(|c| c.get("sha")).and_then(|s| s.as_str()).unwrap_or("").to_string(),
                                )
                            },
                            move |r| Message::Editor(EditorMsg::RemoteSaved {
                                id,
                                path: p.clone(),
                                text: saved.clone(),
                                result: r,
                            }),
                        ));
                    }
                }
                if tasks.is_empty() {
                    Task::none()
                } else {
                    self.editor.pending_saves = tasks.len();
                    self.editor.saving = true;
                    Task::batch(tasks)
                }
            }
            EditorMsg::InsertTab => {
                let tab_size = self.settings.editor_tab_size.clamp(1, 8);
                if let Some(file) = self.editor.active_file_mut() {
                    if !file.loading {
                        for _ in 0..tab_size {
                            let _ = file
                                .content
                                .perform(iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Insert(' ')));
                        }
                    }
                }
                self.recompute_find();
                Task::none()
            }
            EditorMsg::ToggleMarkdownPreview => {
                self.editor.markdown_preview = !self.editor.markdown_preview;
                Task::none()
            }
            EditorMsg::ToggleGoto => {
                self.editor.goto_open = !self.editor.goto_open;
                if self.editor.goto_open {
                    self.editor.find_open = false;
                    self.editor.goto_line.clear();
                }
                Task::none()
            }
            EditorMsg::GotoLine(v) => {
                self.editor.goto_line = v.chars().filter(|c| c.is_ascii_digit()).collect();
                Task::none()
            }
            EditorMsg::GotoLineSubmit => {
                let raw = self.editor.goto_line.trim().to_string();
                let Some(target) = raw.parse::<usize>().ok() else {
                    self.toast(BadgeKind::Warning, "Enter a valid line number.");
                    return Task::none();
                };
                if let Some(file) = self.editor.active_file_mut() {
                    let line_count = file.content.line_count().max(1);
                    let line = target.clamp(1, line_count);
                    use iced::widget::text_editor::{Action, Motion};
                    file.content.perform(Action::Move(Motion::DocumentStart));
                    for _ in 1..line {
                        file.content.perform(Action::Move(Motion::Down));
                    }
                    file.content.perform(Action::Move(Motion::Home));
                    self.editor.status = Some((format!("Moved cursor to line {line} of {line_count}"), Instant::now()));
                    self.editor.goto_open = false;
                    self.editor.goto_line.clear();
                    self.recompute_find();
                }
                Task::none()
            }
            EditorMsg::CloseGoto => {
                self.editor.goto_open = false;
                self.editor.goto_line.clear();
                Task::none()
            }
            EditorMsg::ToggleFind => {
                self.editor.find_open = !self.editor.find_open;
                if !self.editor.find_open {
                    self.editor.find_matches.clear();
                } else {
                    self.editor.goto_open = false;
                    self.recompute_find();
                }
                Task::none()
            }
            EditorMsg::FindQuery(v) => {
                self.editor.find_query = v;
                self.recompute_find();
                Task::none()
            }
            EditorMsg::ReplaceQuery(v) => {
                self.editor.replace_query = v;
                Task::none()
            }
            EditorMsg::ReplaceAll => {
                let find = self.editor.find_query.clone();
                if find.is_empty() {
                    return Task::none();
                }
                let replace = self.editor.replace_query.clone();
                let mut count = 0usize;
                if let Some(file) = self.editor.active_file_mut() {
                    let text = file.content.text();
                    let new_text = text.replace(&find, &replace);
                    count = text.matches(&find).count();
                    if count > 0 {
                        file.content = iced::widget::text_editor::Content::with_text(&new_text);
                    }
                }
                if count > 0 {
                    self.editor.status = Some((format!("Replaced {count} occurrence(s)"), Instant::now()));
                    self.recompute_find();
                } else {
                    self.toast(BadgeKind::Info, "No matches to replace.");
                }
                Task::none()
            }
            EditorMsg::CloseFind => {
                self.editor.find_open = false;
                self.editor.find_matches.clear();
                Task::none()
            }
            EditorMsg::ReloadActive => {
                let Some(file) = self.editor.active_file() else {
                    return Task::none();
                };
                let id = file.id;
                if file.is_dirty() {
                    self.toast(BadgeKind::Warning, "Save or discard your changes before reloading from disk.");
                    return Task::none();
                }
                let path = file.path.clone();
                let remote = file.remote.clone();
                self.close_editor_file(id);
                if let Some(path) = path {
                    let p2 = path.clone();
                    Task::perform(
                        crate::update::run_blocking(move || std::fs::read(&p2).map_err(|e| format!("{e}"))),
                        move |r| Message::Editor(EditorMsg::OpenLocalFileLoaded { path: path.clone(), result: r.and_then(|x| x).and_then(to_text) }),
                    )
                } else if let Some(t) = remote {
                    let task = self.update_editor(EditorMsg::OpenRemote { owner: t.owner, repo: t.repo, path: t.path, branch: t.branch });
                    task
                } else {
                    Task::none()
                }
            }
            EditorMsg::StatusExpired => {
                self.editor.status = None;
                Task::none()
            }
        }
    }
}

fn to_text(bytes: Vec<u8>) -> Result<String, String> {
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return Err("This looks like a binary file and cannot be shown in the text editor.".into());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
