//! Modal dialogs: one renderer per [`Modal`] variant. Every field writes through the
//! matching [`ModalMsg`] variant handled in `src/update/misc.rs`; submission is never
//! faked and errors/busy states come straight from the form state.

use crate::app::App;
use crate::message::Message;
use crate::state::*;
use crate::theme::Colors;
use crate::ui::common::{self, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::font::Weight;
use iced::widget::{container, scrollable, Column, Row};
use iced::{Alignment, Font, Length};

const SEMI: Font = Font { weight: Weight::Semibold, ..Font::DEFAULT };

/// Entry point used by the shell. Returns `None` when no modal is open.
pub fn view(app: &App) -> Option<El<'_>> {
    // While a dismissed modal fades out, its last snapshot is drawn for the closing animation.
    let m = match (&app.modal, &app.anim.modal_closing) {
        (Some(m), _) => m,
        (None, Some((m, _))) => m,
        (None, None) => return None,
    };
    let c = &app.colors;
    let el = match m {
        Modal::Confirm(d) => confirm_view(c, d),
        Modal::CreateRepo(f) => create_repo_view(c, f),
        Modal::NewIssue(f) => new_issue_view(app, f),
        Modal::NewPull(f) => new_pull_view(app, f),
        Modal::Clone(f) => clone_view(c, f, &app.settings.clone_dir, &app.clone_ui),
        Modal::Branch(f) => branch_view(c, f),
        Modal::Workspace(f) => workspace_view(c, f),
        Modal::Release(f) => release_view(c, f, &app.remote.tags, &app.remote.branches),
        Modal::Label(f) => label_view(c, f),
        Modal::Milestone(f) => milestone_view(c, f),
        Modal::Gist(f) => gist_view(c, f),
        Modal::Webhook(f) => webhook_view(c, f),
        Modal::DeployKey(f) => deploy_key_view(c, f),
        Modal::Secret(f) => secret_view(c, f),
        Modal::Variable(f) => variable_view(c, f),
        Modal::Prompt(f) => prompt_view(c, f),
    };
    Some(el)
}

// ---------- Shared helpers ----------

fn wrap<'a>(m: ModalMsg) -> Message {
    Message::Modal(m)
}

fn label<'a>(c: &Colors, s: &str) -> El<'a> {
    iced::widget::text(s.to_string()).size(12.0).color(c.text_secondary).font(SEMI).into()
}

fn field<'a>(c: &Colors, title: &str, control: El<'a>, hint: Option<&str>) -> El<'a> {
    let mut col = Column::new().spacing(4).width(Length::Fill).push(label(c, title)).push(control);
    if let Some(h) = hint {
        col = col.push(common::small(c, h));
    }
    col.into()
}

fn input<'a>(c: &Colors, placeholder: &str, value: &str, mk: impl Fn(String) -> ModalMsg + 'a) -> El<'a> {
    common::input(c, placeholder, value, move |v| wrap(mk(v)))
}

fn secret_input<'a>(c: &Colors, placeholder: &str, value: &str, mk: impl Fn(String) -> ModalMsg + 'a) -> El<'a> {
    common::input_secret(c, placeholder, value, move |v| wrap(mk(v)))
}

/// Reusable multi-line Markdown composer with Write/Preview modes, file attachments, drag-and-drop
/// feedback and user-controlled height. The editor content lives on `App` so typing keeps its
/// cursor; the form's Markdown string is synced after each action.
fn markdown_composer<'a>(app: &'a App, placeholder: &'a str) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let comp = &app.composer;
    let text_body = comp.text();

    let smaller = (comp.height > crate::composer::MIN_HEIGHT)
        .then(|| wrap(ModalMsg::ComposerHeight(comp.height - 40.0)));
    let larger = (comp.height < crate::composer::MAX_HEIGHT)
        .then(|| wrap(ModalMsg::ComposerHeight(comp.height + 40.0)));
    let tools = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(common::btn_sm(
            c,
            "Write",
            Some(wrap(ModalMsg::ComposerPreview(false))),
            if comp.preview { ButtonKind::Ghost } else { ButtonKind::Subtle },
        ))
        .push(common::btn_sm(
            c,
            "Preview",
            Some(wrap(ModalMsg::ComposerPreview(true))),
            if comp.preview { ButtonKind::Subtle } else { ButtonKind::Ghost },
        ))
        .push(common::hfill())
        .push(common::btn_sm(c, "Attach file…", Some(wrap(ModalMsg::ComposerAttach)), ButtonKind::Secondary))
        .push(common::btn_sm(c, "−", smaller, ButtonKind::Ghost))
        .push(common::small(c, format!("{:.0} px", comp.height)))
        .push(common::btn_sm(c, "+", larger, ButtonKind::Ghost));

    let mut col = Column::new().spacing(6).width(Length::Fill).push(tools);
    if comp.drop_hover {
        let accent = c.accent;
        let soft = c.accent_soft;
        col = col.push(
            container(common::text("Drop the file to attach it to this description".to_string()).size(12.0).color(accent))
                .padding([7, 10])
                .width(Length::Fill)
                .style(move |_t| container::Style {
                    background: Some(iced::Background::Color(soft)),
                    border: iced::Border { color: accent, width: 1.0, radius: 8.0.into() },
                    ..container::Style::default()
                }),
        );
    }

    let area: El<'a> = if comp.preview {
        let inner = container(common::markdown_view(c, &text_body))
            .padding(12)
            .width(Length::Fill);
        let scroller = scrollable(inner)
            .height(Length::Fixed(comp.height))
            .style(move |_t, _s| style::scrollable_style(&cc));
        container(scroller)
            .width(Length::Fill)
            .height(Length::Fixed(comp.height))
            .style(move |_t| container::Style {
                background: Some(iced::Background::Color(cc.input_bg)),
                border: iced::Border { color: cc.border, width: 1.0, radius: 8.0.into() },
                ..container::Style::default()
            })
            .into()
    } else {
        common::textarea(c, placeholder, &comp.content, comp.height, move |action| wrap(ModalMsg::ComposerAction(action)))
    };
    col = col.push(area);

    if !comp.attachments.is_empty() {
        let mut list = Column::new().spacing(4).width(Length::Fill);
        for (i, att) in comp.attachments.iter().enumerate() {
            list = list.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(common::icons::icon("file", 13.0, c.text_secondary))
                    .push(common::text(att.name.clone()).size(12.5).color(c.text))
                    .push(common::small(c, crate::util::format_bytes(att.size)))
                    .push(common::hfill())
                    .push(common::btn_sm(
                        c,
                        "Remove",
                        Some(wrap(ModalMsg::ComposerRemoveAttachment(i))),
                        ButtonKind::Ghost,
                    )),
            );
        }
        col = col.push(
            container(list)
                .padding([7, 10])
                .width(Length::Fill)
                .style(move |_t| container::Style {
                    background: Some(iced::Background::Color(cc.surface)),
                    border: iced::Border { color: cc.border, width: 1.0, radius: 8.0.into() },
                    ..container::Style::default()
                }),
        );
    }
    col = col.push(common::small(
        c,
        "Drag and drop a file here, or use Attach file. Text files are inserted as fenced code blocks; other files become Markdown links.",
    ));
    col.into()
}

fn check<'a>(c: &Colors, title: &str, checked: bool, mk: impl Fn(bool) -> ModalMsg + 'a) -> El<'a> {
    common::check(c, title, checked, move |v| wrap(mk(v)))
}

fn pick_list<'a>(
    c: &Colors,
    options: &'a [String],
    value: &str,
    placeholder: &str,
    mk: impl Fn(String) -> ModalMsg + 'a,
) -> El<'a> {
    let selected = if value.trim().is_empty() { None } else { Some(value.to_string()) };
    common::pick(c, options, selected, placeholder, move |v| wrap(mk(v)))
}

fn error_block<'a>(c: &Colors, error: &Option<String>) -> Option<El<'a>> {
    error.as_ref().map(|e| common::error_box(c, e.as_str(), None))
}

fn actions<'a>(_c: &Colors, buttons: Vec<El<'a>>) -> El<'a> {
    let mut row = Row::new().spacing(8).align_y(Alignment::Center).push(common::hfill());
    for b in buttons {
        row = row.push(b);
    }
    row.into()
}

fn cancel<'a>(c: &Colors, text: &str) -> El<'a> {
    common::btn(c, text, Some(wrap(ModalMsg::Close)), ButtonKind::Secondary)
}

fn submit<'a>(c: &Colors, text: &str, busy: bool, msg: ModalMsg) -> El<'a> {
    let shown = if busy { "Working…".to_string() } else { text.to_string() };
    common::btn(c, &shown, if busy { None } else { Some(wrap(msg)) }, ButtonKind::Primary)
}

fn finish_error<'a>(mut col: Column<'a, Message>, c: &Colors, error: &Option<String>) -> Column<'a, Message> {
    if let Some(e) = error_block(c, error) {
        col = col.push(e);
    }
    col
}

/// Row of preset option chips. The active option is highlighted when it matches.
fn chips<'a>(c: &Colors, options: &[&'static str], active: &str, mk: impl Fn(&'static str) -> ModalMsg + 'a) -> El<'a> {
    let mut row = Row::new().spacing(6).align_y(Alignment::Center);
    for opt in options {
        let on = !active.trim().is_empty() && active.trim().eq_ignore_ascii_case(opt);
        let kind = if on { ButtonKind::Primary } else { ButtonKind::Secondary };
        row = row.push(common::btn_sm(c, opt, Some(wrap(mk(opt))), kind));
    }
    row.into()
}

// ---------- Confirm ----------

fn confirm_view<'a>(c: &'a Colors, d: &'a ConfirmDialog) -> El<'a> {
    let confirm_kind = if d.danger { ButtonKind::Danger } else { ButtonKind::Primary };
    let body = Column::new()
        .spacing(14)
        .width(Length::Fill)
        .push(common::para(c, d.body.as_str()))
        .push(actions(
            c,
            vec![
                cancel(c, "Cancel"),
                common::btn(c, d.confirm_label.as_str(), Some(wrap(ModalMsg::Confirm)), confirm_kind),
            ],
        ));
    common::modal(c, d.title.as_str(), 480.0, body.into())
}

// ---------- Create repository ----------

fn create_repo_view<'a>(c: &'a Colors, f: &'a CreateRepoForm) -> El<'a> {
    const GITIGNORES: [&str; 6] = ["None", "Rust", "Node", "Python", "Go", "Java"];
    const LICENSES: [&str; 6] = ["None", "mit", "apache-2.0", "gpl-3.0", "bsd-3-clause", "mpl-2.0"];

    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(
            c,
            "Repository name",
            input(c, "my-project", f.name.as_str(), ModalMsg::CreateRepoName),
            Some("Letters, numbers, hyphens and underscores. Created under your account."),
        ))
        .push(field(
            c,
            "Description",
            input(c, "Short description (optional)", f.description.as_str(), ModalMsg::CreateRepoDescription),
            None,
        ))
        .push(check(c, "Private repository", f.private, ModalMsg::CreateRepoPrivate))
        .push(check(c, "Initialize with a README", f.auto_init, ModalMsg::CreateRepoAutoInit))
        .push(field(
            c,
            ".gitignore template",
            input(c, "Rust, Node, Python… (optional)", f.gitignore.as_str(), ModalMsg::CreateRepoGitignore),
            Some("Used only when the repository is initialized."),
        ))
        .push(chips(c, &GITIGNORES, f.gitignore.as_str(), |v| ModalMsg::CreateRepoGitignore(v.to_string())))
        .push(field(
            c,
            "License template",
            input(c, "mit, apache-2.0… (optional)", f.license.as_str(), ModalMsg::CreateRepoLicense),
            Some("Used only when the repository is initialized."),
        ))
        .push(chips(c, &LICENSES, f.license.as_str(), |v| ModalMsg::CreateRepoLicense(v.to_string())));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Create repository", f.busy, ModalMsg::CreateRepoSubmit)]));
    common::modal(c, "New repository", 560.0, body.into())
}

// ---------- New issue ----------

fn new_issue_view<'a>(app: &'a App, f: &'a NewIssueForm) -> El<'a> {
    let c = &app.colors;
    let title = if f.owner.is_empty() || f.repo.is_empty() {
        "New issue".to_string()
    } else {
        format!("New issue · {}/{}", f.owner, f.repo)
    };
    let mut col = Column::new().spacing(12).width(Length::Fill);

    if f.template_loading {
        col = col.push(common::loading(c, "Loading issue templates…"));
    } else if !f.templates.is_empty() {
        let mut list = Column::new().spacing(6).width(Length::Fill);
        for (i, (name, desc, _body)) in f.templates.iter().enumerate() {
            let desc_text = if desc.trim().is_empty() { "No description".to_string() } else { desc.clone() };
            let row = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(common::btn_sm(c, name.as_str(), Some(wrap(ModalMsg::IssueUseTemplate(i))), ButtonKind::Secondary))
                .push(common::small(c, desc_text.as_str()));
            list = list.push(row);
        }
        col = col.push(field(c, "Start from a template", list.into(), None));
    }

    col = col
        .push(field(c, "Title", input(c, "Issue title", f.title.as_str(), ModalMsg::IssueTitle), None))
        .push(field(
            c,
            "Description",
            markdown_composer(app, "Describe the issue (Markdown supported)"),
            Some("Write Markdown, switch to Preview, drag and drop files, or resize the editor."),
        ))
        .push(field(
            c,
            "Labels",
            input(c, "bug, enhancement", f.labels_input.as_str(), ModalMsg::IssueLabels),
            Some("Comma-separated label names. Labels must already exist in the repository."),
        ))
        .push(field(
            c,
            "Assignees",
            input(c, "octocat, hubot", f.assignee.as_str(), ModalMsg::IssueAssignee),
            Some("Comma-separated GitHub logins."),
        ));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Create issue", f.busy, ModalMsg::IssueSubmit)]));
    common::modal(c, title.as_str(), 580.0, body.into())
}

// ---------- New pull request ----------

fn new_pull_view<'a>(app: &'a App, f: &'a NewPullForm) -> El<'a> {
    let c = &app.colors;
    let title = if f.owner.is_empty() || f.repo.is_empty() {
        "New pull request".to_string()
    } else {
        format!("New pull request · {}/{}", f.owner, f.repo)
    };
    let branch_controls: (El<'a>, El<'a>) = if f.branches.is_empty() {
        (
            input(c, "feature-branch", f.head.as_str(), ModalMsg::PullHead),
            input(c, "main", f.base.as_str(), ModalMsg::PullBase),
        )
    } else {
        (
            pick_list(c, f.branches.as_slice(), f.head.as_str(), "Select source branch", ModalMsg::PullHead),
            pick_list(c, f.branches.as_slice(), f.base.as_str(), "Select target branch", ModalMsg::PullBase),
        )
    };
    let mut col = Column::new().spacing(12).width(Length::Fill);
    if f.branches.is_empty() {
        col = col.push(common::small(c, "Branch list is not loaded yet. Type the branch names, or reopen this dialog to load them."));
    }
    let col = col
        .push(field(c, "Source branch (head)", branch_controls.0, Some("Branch with your changes.")))
        .push(field(c, "Target branch (base)", branch_controls.1, Some("Branch that receives the changes.")))
        .push(field(c, "Title", input(c, "Pull request title", f.title.as_str(), ModalMsg::PullTitle), None))
        .push(field(
            c,
            "Description",
            markdown_composer(app, "Describe the changes (Markdown supported)"),
            Some(if f.template_loaded {
                "A pull request template was applied when one exists in the base branch. Preview your Markdown or attach files below."
            } else {
                "Write Markdown, switch to Preview, drag and drop files, or resize the editor."
            }),
        ))
        .push(check(c, "Create as draft", f.draft, ModalMsg::PullDraft));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Create pull request", f.busy, ModalMsg::PullSubmit)]));
    common::modal(c, title.as_str(), 580.0, body.into())
}

// ---------- Clone ----------

fn clone_view<'a>(c: &'a Colors, f: &'a CloneForm, default_dir: &'a str, clone_ui: &'a CloneUiState) -> El<'a> {
    let active = clone_ui.running || clone_ui.pending || f.busy;
    if active {
        let mut col = Column::new().spacing(12).width(Length::Fill)
            .push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(common::icons::icon("download", 16.0, c.accent))
                    .push(common::h3(c, "Cloning repository"))
                    .push(common::hfill())
                    .push(common::badge(c, if clone_ui.running { "Running" } else { "Starting" }, BadgeKind::Info)),
            )
            .push(common::kv(c, "Repository", if clone_ui.url.is_empty() { f.url.clone() } else { clone_ui.url.clone() }))
            .push(common::kv(c, "Destination", clone_ui.destination.clone()))
            .push(common::kv(c, "Status", if clone_ui.stage.is_empty() { "Starting clone".to_string() } else { clone_ui.stage.clone() }));
        if let Some(pct) = clone_ui.percent {
            let progress = iced::widget::progress_bar(0.0..=100.0, pct as f32)
                .style(move |_t| iced::widget::progress_bar::Style {
                    background: iced::Background::Color(c.elevated),
                    bar: iced::Background::Color(c.accent),
                    border: iced::Border { color: c.border, width: 1.0, radius: 4.0.into() },
                });
            col = col.push(Row::new().spacing(8).align_y(Alignment::Center)
                .push(container(progress).width(Length::Fill))
                .push(common::mono(c, format!("{pct}%"), 12.0)));
        }
        if !clone_ui.detail.is_empty() {
            col = col.push(common::small(c, clone_ui.detail.as_str()));
        }
        col = col.push(common::small(c, "Git runs in the background, so the window stays responsive. Cancel stops the git process and removes an incomplete destination folder created by this clone."));
        col = finish_error(col, c, &f.error);
        col = col.push(actions(c, vec![button_kind(c, "Cancel clone", Some(wrap(ModalMsg::CloneCancelled)), ButtonKind::Danger)]));
        return common::modal(c, "Clone repository", 560.0, col.into());
    }
    let dest_hint = if default_dir.trim().is_empty() {
        "Leave empty to pick the folder from your settings.".to_string()
    } else {
        format!("Leave empty to use {default_dir}")
    };
    let folder = if f.folder_name.trim().is_empty() {
        f.url.trim().trim_end_matches('/').trim_end_matches(".git").rsplit('/').next().unwrap_or("repository").to_string()
    } else {
        f.folder_name.trim().to_string()
    };
    let dest_dir = if f.dest_dir.trim().is_empty() { default_dir.trim() } else { f.dest_dir.trim() };
    let destination = if dest_dir.is_empty() { format!("{folder} (in your default clone folder)") } else { format!("{dest_dir}/{folder}").replace('\\', "/") };
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(
            c,
            "Repository URL",
            input(c, "https://github.com/owner/repo.git", f.url.as_str(), ModalMsg::CloneUrl),
            Some("Accepts a full URL or owner/name for a public GitHub repository."),
        ))
        .push(field(
            c,
            "Parent folder",
            input(c, "Destination folder (optional)", f.dest_dir.as_str(), ModalMsg::CloneDest),
            Some(dest_hint.as_str()),
        ))
        .push(field(
            c,
            "Branch",
            input(c, "Default branch (optional)", f.branch.as_str(), ModalMsg::CloneBranch),
            Some("Leave empty to use the remote default branch, or enter one branch such as main."),
        ))
        .push(field(
            c,
            "Clone depth",
            input(c, "Full history (optional shallow depth, for example 1)", f.depth.as_str(), ModalMsg::CloneDepth),
            Some("A positive number creates a shallow clone with only that many recent commits."),
        ))
        .push(check(c, "Clone submodules", f.submodules, ModalMsg::CloneSubmodules))
        .push(common::kv(c, "Destination preview", destination));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Clone repository", f.busy, ModalMsg::CloneSubmit)]));
    common::modal(c, "Clone repository", 560.0, body.into())
}

fn button_kind<'a>(c: &Colors, label_text: &str, msg: Option<Message>, kind: ButtonKind) -> El<'a> {
    common::btn(c, label_text, msg, kind)
}

// ---------- Branch / tag ----------

fn branch_view<'a>(c: &'a Colors, f: &'a BranchForm) -> El<'a> {
    let (title, name_label, placeholder, hint, submit_text, show_checkout): (String, &str, &str, String, &str, bool) = match &f.mode {
        BranchFormMode::Create => (
            "New branch".to_string(),
            "Branch name",
            "feature/my-change",
            "Created from the current HEAD in the local repository.".to_string(),
            "Create branch",
            true,
        ),
        BranchFormMode::Rename(old) if old.starts_with("remote:") => (
            "Rename branch on GitHub".to_string(),
            "New branch name",
            "new-name",
            format!("Renames remote branch {} on GitHub. Local branches keep their name.", old.trim_start_matches("remote:")),
            "Rename branch",
            false,
        ),
        BranchFormMode::Rename(old) => (
            "Rename branch".to_string(),
            "New branch name",
            "new-name",
            format!("Renames local branch {old}."),
            "Rename branch",
            false,
        ),
        BranchFormMode::CreateRemote { owner, repo, start_point, .. } => (
            "New branch on GitHub".to_string(),
            "Branch name",
            "feature/my-change",
            format!("Creates a branch in {owner}/{repo} starting at {start_point}."),
            "Create branch",
            false,
        ),
        BranchFormMode::CreateTag { owner, repo, .. } => (
            "New tag on GitHub".to_string(),
            "Tag name",
            "v1.0.0",
            format!("Creates a lightweight tag in {owner}/{repo} at the selected commit."),
            "Create tag",
            false,
        ),
    };
    let mut col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(c, name_label, input(c, placeholder, f.name.as_str(), ModalMsg::BranchName), Some(hint.as_str())));
    if show_checkout {
        col = col.push(check(c, "Check out the new branch after creating it", f.checkout, ModalMsg::BranchCheckout));
    }
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, submit_text, f.busy, ModalMsg::BranchSubmit)]));
    common::modal(c, title.as_str(), 520.0, body.into())
}

// ---------- Workspace ----------

fn workspace_view<'a>(c: &'a Colors, f: &'a WorkspaceForm) -> El<'a> {
    let (title, submit_text) = if f.id.is_some() { ("Rename workspace", "Save name") } else { ("New workspace", "Create workspace") };
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(
            c,
            "Workspace name",
            input(c, "My workspace", f.name.as_str(), ModalMsg::WorkspaceName),
            Some("Workspaces group local repositories for quick switching and restoration."),
        ));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, submit_text, false, ModalMsg::WorkspaceSubmit)]));
    common::modal(c, title, 460.0, body.into())
}

// ---------- Release ----------

fn release_view<'a>(c: &'a Colors, f: &'a ReleaseForm, tags: &'a Load<Vec<crate::github::types::Tag>>, branches: &'a Load<Vec<crate::github::types::Branch>>) -> El<'a> {
    let editing = f.id.is_some();
    let title = if editing { "Edit release".to_string() } else if f.owner.is_empty() { "New release".to_string() } else { format!("New release · {}/{}", f.owner, f.repo) };
    let submit_text = if editing { "Save release" } else if f.draft { "Save draft release" } else { "Publish release" };
    let mut col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(
            c,
            "Tag",
            input(c, "v1.0.0", f.tag.as_str(), ModalMsg::ReleaseTag),
            Some("An existing tag, or a new tag created at the target branch or commit."),
        ));
    if let Some(list) = tags.ready() {
        let names: Vec<String> = list.iter().map(|t| t.name.clone()).collect();
        if !names.is_empty() {
            let mut chips = Row::new().spacing(6).align_y(Alignment::Center).push(common::small(c, "Existing tags:"));
            for n in names.into_iter().take(8) {
                let label = n.clone();
                chips = chips.push(common::btn_sm(c, label.as_str(), Some(wrap(ModalMsg::ReleaseTag(n))), ButtonKind::Ghost));
            }
            col = col.push(chips);
        }
    }
    col = col.push(field(
        c,
        "Target branch or commit",
        input(c, "main (optional)", f.target.as_str(), ModalMsg::ReleaseTarget),
        Some("Used when the tag does not exist yet. Defaults to the repository default branch."),
    ));
    if let Some(list) = branches.ready() {
        let names: Vec<String> = list.iter().map(|b| b.name.clone()).collect();
        if !names.is_empty() {
            let mut chips = Row::new().spacing(6).align_y(Alignment::Center).push(common::small(c, "Branches:"));
            for n in names.into_iter().take(8) {
                let label = n.clone();
                chips = chips.push(common::btn_sm(c, label.as_str(), Some(wrap(ModalMsg::ReleaseTarget(n))), ButtonKind::Ghost));
            }
            col = col.push(chips);
        }
    }
    col = col.push(field(
        c,
        "Release title",
        input(c, "Release title (optional)", f.name.as_str(), ModalMsg::ReleaseName),
        None,
    ));
    col = col.push(field(
        c,
        "Release notes",
        input(c, "Describe the release (Markdown supported)", f.body.as_str(), ModalMsg::ReleaseBody),
        Some("Rendered as Markdown on GitHub. Use Generate release notes to fill title and body from commits and merged pull requests since the previous release."),
    ));
    col = col.push(field(
        c,
        "Previous tag (optional, for generated notes)",
        input(c, "Previous release tag, for example v0.1.4 (optional)", f.previous_tag.as_str(), ModalMsg::ReleasePreviousTag),
        Some("GitHub compares this tag with the new tag. Leave empty to let GitHub choose the previous release."),
    ));
    let mut note_row = Row::new().spacing(8).align_y(Alignment::Center)
        .push(common::btn_icon(
            c,
            "zap",
            Some(if f.generating_notes { "Generating release notes…" } else { "Generate release notes" }),
            if f.generating_notes || f.busy || f.tag.trim().is_empty() { None } else { Some(wrap(ModalMsg::ReleaseGenerateNotes)) },
            ButtonKind::Secondary,
        ))
        .push(common::small(c, if f.tag.trim().is_empty() { "Enter a tag first to enable note generation." } else { "Uses GitHub's generated release notes API for the tag and optional previous tag." }));
    if f.generating_notes {
        note_row = note_row.push(common::small(c, "Working…"));
    }
    col = col.push(note_row);
    col = col.push(Row::new()
        .spacing(18)
        .align_y(Alignment::Center)
        .push(check(c, "Draft release", f.draft, ModalMsg::ReleaseDraft))
        .push(check(c, "Pre-release", f.prerelease, ModalMsg::ReleasePrerelease)));
    let col = finish_error(col, c, &f.error);
    let busy = f.busy || f.generating_notes;
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, submit_text, busy, ModalMsg::ReleaseSubmit)]));
    common::modal(c, title.as_str(), 600.0, body.into())
}

// ---------- Label ----------

fn label_view<'a>(c: &'a Colors, f: &'a LabelForm) -> El<'a> {
    let title = if f.owner.is_empty() { "New label".to_string() } else { format!("New label · {}/{}", f.owner, f.repo) };
    let preview_name = if f.name.trim().is_empty() { "label preview" } else { f.name.trim() };
    let preview: El<'a> = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(common::label_chip(c, preview_name, if f.color.trim().is_empty() { "cccccc" } else { f.color.trim() }))
        .push(common::small(c, "Preview"))
        .into();
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(c, "Label name", input(c, "bug", f.name.as_str(), ModalMsg::LabelName), None))
        .push(field(
            c,
            "Color",
            input(c, "ff5500 or #ff5500", f.color.as_str(), ModalMsg::LabelColor),
            Some("Six-digit hex color without the leading # is also accepted."),
        ))
        .push(preview)
        .push(field(
            c,
            "Description",
            input(c, "Short description (optional)", f.description.as_str(), ModalMsg::LabelDescription),
            None,
        ));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Create label", f.busy, ModalMsg::LabelSubmit)]));
    common::modal(c, title.as_str(), 520.0, body.into())
}

// ---------- Milestone ----------

fn milestone_view<'a>(c: &'a Colors, f: &'a MilestoneForm) -> El<'a> {
    let title = if f.owner.is_empty() { "New milestone".to_string() } else { format!("New milestone · {}/{}", f.owner, f.repo) };
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(c, "Title", input(c, "v1.0", f.title.as_str(), ModalMsg::MilestoneTitle), None))
        .push(field(
            c,
            "Description",
            input(c, "What does this milestone cover? (optional)", f.description.as_str(), ModalMsg::MilestoneDescription),
            None,
        ))
        .push(field(
            c,
            "Due date",
            input(c, "2027-03-31T00:00:00Z", f.due_on.as_str(), ModalMsg::MilestoneDue),
            Some("ISO 8601 date and time. Leave empty for no due date."),
        ));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Create milestone", f.busy, ModalMsg::MilestoneSubmit)]));
    common::modal(c, title.as_str(), 540.0, body.into())
}

// ---------- Gist ----------

fn gist_view<'a>(c: &'a Colors, f: &'a GistForm) -> El<'a> {
    let editing = f.id.is_some();
    let title = if editing { "Edit gist" } else { "New gist" };

    let mut files = Column::new().spacing(10).width(Length::Fill);
    if f.files.is_empty() {
        files = files.push(common::small(c, "No files yet. Add at least one file."));
    }
    let active_count = f.files.iter().filter(|x| !x.removed).count().max(1);
    for (i, file) in f.files.iter().enumerate() {
        if file.removed {
            let row = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(common::icons::icon("trash", 14.0, c.danger))
                .push(common::body(c, file.original_name.clone().unwrap_or_else(|| file.name.clone())))
                .push(common::badge(c, "Will be deleted on save", BadgeKind::Danger))
                .push(common::hfill());
            files = files.push(container(row).width(Length::Fill).padding(8));
            continue;
        }
        let mut card = Column::new().spacing(8).width(Length::Fill);
        if let Some(orig) = &file.original_name {
            if orig != &file.name {
                card = card.push(common::small(c, format!("Renaming {orig} to {}", file.name.trim())));
            }
        }
        let name_row = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(input(c, "file name, e.g. notes.md", file.name.as_str(), move |v| ModalMsg::GistFileName(i, v)))
            .push(common::icon_btn(
                c,
                "trash",
                Some(wrap(ModalMsg::GistFileRemove(i))),
                ButtonKind::Ghost,
            ));
        card = card
            .push(label(c, &format!("File {}", i + 1)))
            .push(name_row)
            .push(field(
                c,
                "Content",
                input(c, "File content", file.content.as_str(), move |v| ModalMsg::GistFileContent(i, v)),
                None,
            ));
        files = files.push(common::card_pad(c, card));
    }

    let files_height = (active_count as f32 * 128.0).clamp(120.0, 330.0);
    let cc = *c;
    let files_scroll: El<'a> = scrollable(files)
        .height(Length::Fixed(files_height))
        .width(Length::Fill)
        .style(move |_t, _s| crate::ui::style::scrollable_style(&cc))
        .into();

    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(c, "Description", input(c, "Gist description (optional)", f.description.as_str(), ModalMsg::GistDescription), None))
        .push(check(c, "Public gist (visible to everyone)", f.public, ModalMsg::GistPublic))
        .push(label(c, "Files"))
        .push(files_scroll)
        .push(common::btn_icon(c, "plus", Some("Add file"), Some(wrap(ModalMsg::GistFileAdd)), ButtonKind::Secondary))
        .push(common::small(c, "File contents edited here are single-line. Use github.com to edit long multi-line files."));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, if editing { "Save gist" } else { "Create gist" }, f.busy, ModalMsg::GistSubmit)]));
    common::modal(c, title, 600.0, body.into())
}

// ---------- Webhook ----------

fn webhook_view<'a>(c: &'a Colors, f: &'a WebhookForm) -> El<'a> {
    let title = if f.owner.is_empty() { "New webhook".to_string() } else { format!("New webhook · {}/{}", f.owner, f.repo) };
    // GitHub webhook payload media types: "json" or "form" (the modal opens pre-filled with "json").
    let options: Vec<String> = vec!["json".to_string(), "form".to_string()];
    let selected = if f.content_type.trim().is_empty() { None } else { Some(f.content_type.clone()) };
    let content_type: El<'a> = common::pick(c, options, selected, "json", |v| wrap(ModalMsg::WebhookContentType(v)));
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(
            c,
            "Payload URL",
            input(c, "https://example.com/webhook", f.url.as_str(), ModalMsg::WebhookUrl),
            Some("GitHub sends event deliveries to this URL."),
        ))
        .push(field(c, "Content type", content_type, Some("Media type used to serialize payloads: json or form.")))
        .push(field(
            c,
            "Secret",
            secret_input(c, "Signing secret (optional)", f.secret.as_str(), ModalMsg::WebhookSecret),
            Some("Used to sign deliveries with HMAC-SHA256. Stored hidden."),
        ))
        .push(field(
            c,
            "Events",
            input(c, "push, pull_request (or * for all)", f.events.as_str(), ModalMsg::WebhookEvents),
            Some("Comma-separated webhook event names."),
        ))
        .push(check(c, "Active", f.active, ModalMsg::WebhookActive));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Add webhook", f.busy, ModalMsg::WebhookSubmit)]));
    common::modal(c, title.as_str(), 560.0, body.into())
}

// ---------- Deploy key ----------

fn deploy_key_view<'a>(c: &'a Colors, f: &'a DeployKeyForm) -> El<'a> {
    let title = if f.owner.is_empty() { "Add deploy key".to_string() } else { format!("Add deploy key · {}/{}", f.owner, f.repo) };
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(c, "Title", input(c, "Production server", f.title.as_str(), ModalMsg::DeployKeyTitle), None))
        .push(field(
            c,
            "Key",
            input(c, "ssh-ed25519 AAAA…", f.key.as_str(), ModalMsg::DeployKeyKey),
            Some("Paste the public key only (the contents of a .pub file)."),
        ))
        .push(check(c, "Read-only (the key cannot push)", f.read_only, ModalMsg::DeployKeyReadOnly));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Add deploy key", f.busy, ModalMsg::DeployKeySubmit)]));
    common::modal(c, title.as_str(), 580.0, body.into())
}

// ---------- Actions secret ----------

fn secret_view<'a>(c: &'a Colors, f: &'a SecretForm) -> El<'a> {
    let title = if f.owner.is_empty() { "New Actions secret".to_string() } else { format!("New Actions secret · {}/{}", f.owner, f.repo) };
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(
            c,
            "Name",
            input(c, "MY_SECRET", f.name.as_str(), ModalMsg::SecretName),
            Some("Letters, numbers and underscores only. Cannot start with a number."),
        ))
        .push(field(
            c,
            "Value",
            secret_input(c, "Secret value", f.value.as_str(), ModalMsg::SecretValue),
            Some("Encrypted with the repository public key before upload. The value is never shown again."),
        ));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Save secret", f.busy, ModalMsg::SecretSubmit)]));
    common::modal(c, title.as_str(), 540.0, body.into())
}

// ---------- Actions variable ----------

fn variable_view<'a>(c: &'a Colors, f: &'a VariableForm) -> El<'a> {
    let title = if f.editing { "Edit Actions variable".to_string() } else if f.owner.is_empty() { "New Actions variable".to_string() } else { format!("New Actions variable · {}/{}", f.owner, f.repo) };
    let cc = *c;
    let name_control: El<'a> = if f.editing {
        container(common::mono(c, f.name.as_str(), 13.0))
            .width(Length::Fill)
            .padding(8)
            .style(move |_t| iced::widget::container::Style {
                background: Some(iced::Background::Color(cc.elevated)),
                border: iced::Border { color: cc.border, width: 1.0, radius: 5.0.into() },
                ..Default::default()
            })
            .into()
    } else {
        input(c, "MY_VARIABLE", f.name.as_str(), ModalMsg::VariableName)
    };
    let name_hint = if f.editing { "Variable names cannot be changed. Create a new variable to rename it." } else { "Letters, numbers and underscores. Use secrets for sensitive values." };
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(c, "Name", name_control, Some(name_hint)))
        .push(field(
            c,
            "Value",
            input(c, "Variable value", f.value.as_str(), ModalMsg::VariableValue),
            Some("Variables are stored as plain text and are visible in workflow logs if printed."),
        ));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, "Save variable", f.busy, ModalMsg::VariableSubmit)]));
    common::modal(c, title.as_str(), 540.0, body.into())
}

// ---------- Generic prompt ----------

fn prompt_view<'a>(c: &'a Colors, f: &'a PromptForm) -> El<'a> {
    let col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(common::para(c, f.label.as_str()))
        .push(input(c, "", f.value.as_str(), ModalMsg::PromptValue));
    let col = finish_error(col, c, &f.error);
    let body = col.push(actions(c, vec![cancel(c, "Cancel"), submit(c, f.confirm_label.as_str(), f.busy, ModalMsg::PromptSubmit)]));
    common::modal(c, f.title.as_str(), 500.0, body.into())
}
