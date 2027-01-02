//! Unified workspaces: group repositories into projects, switch between them, see live
//! status per repository, and keep per-workspace shell/editor overrides.

use crate::app::App;
use crate::db::{Workspace, WorkspaceRepo};
use crate::git::RepoStatus;
use crate::message::Message;
use crate::state::{Load, SettingsMsg, WorkspaceMsg};
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{container, Column, Row};
use iced::{Alignment, Font, Length};

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

fn wmsg(m: WorkspaceMsg) -> Message {
    Message::Workspace(m)
}

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let has_active = app.workspace.active.is_some();
    let actions = vec![
        tip(
            c,
            icon_btn(c, "refresh", Some(wmsg(WorkspaceMsg::RefreshStatuses)), ButtonKind::Ghost),
            "Refresh statuses",
        ),
        btn_icon_sm(
            c,
            "folder-open",
            "Add repository",
            if has_active { Some(wmsg(WorkspaceMsg::AddRepo)) } else { None },
            ButtonKind::Secondary,
        ),
        btn_icon_sm(c, "plus", "New workspace", Some(wmsg(WorkspaceMsg::New)), ButtonKind::Primary),
    ];

    let mut body = Column::new().spacing(14).width(Length::Fill);

    if app.workspace.list.is_empty() {
        body = body.push(empty(
            c,
            "layers",
            "No workspaces yet",
            "A workspace groups repositories into one project with its own terminal shell and external editor.",
        ));
        return page(c, "Workspaces", Some("Group repositories into projects and switch between them"), actions, body.into());
    }

    // Workspace list.
    let list: Vec<Workspace> = app.workspace.list.clone();
    let mut rows = Column::new().spacing(6).width(Length::Fill);
    for w in &list {
        rows = rows.push(workspace_row(c, w, Some(w.id) == app.workspace.active));
    }
    body = body.push(section(c, "Workspaces", Some(badge(c, format!("{} total", list.len()), BadgeKind::Neutral)), rows.into()));

    let Some(ws) = list.iter().find(|w| Some(w.id) == app.workspace.active) else {
        body = body.push(small(c, "Select a workspace to see its repositories and settings."));
        return page(c, "Workspaces", Some("Group repositories into projects and switch between them"), actions, body.into());
    };

    // Repositories of the active workspace with live status.
    let repos: Vec<WorkspaceRepo> = app.workspace.repos.iter().filter(|r| r.workspace_id == ws.id).cloned().collect();
    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(h3(c, format!("Repositories in {}", ws.name)))
        .push(badge(c, format!("{}", repos.len()), BadgeKind::Neutral))
        .push(hfill())
        .push(btn_sm(c, "Add repository", Some(wmsg(WorkspaceMsg::AddRepo)), ButtonKind::Secondary))
        .push(btn_sm(c, "Refresh statuses", Some(wmsg(WorkspaceMsg::RefreshStatuses)), ButtonKind::Ghost));
    let batch_idle = !repos.is_empty() && !app.workspace.batch_busy;
    let command_ready = batch_idle && !app.workspace.command.trim().is_empty();
    let batch_row = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(btn_sm(
            c,
            if app.workspace.batch_busy { "Working…" } else { "Fetch all" },
            if batch_idle { Some(wmsg(WorkspaceMsg::BatchFetchAll)) } else { None },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Pull all",
            if batch_idle { Some(wmsg(WorkspaceMsg::BatchPullAll)) } else { None },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Run command",
            if command_ready { Some(wmsg(WorkspaceMsg::BatchRunCommand)) } else { None },
            ButtonKind::Primary,
        ))
        .push(btn_sm(
            c,
            "Open all in editor",
            if batch_idle { Some(wmsg(WorkspaceMsg::BatchOpenEditor)) } else { None },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Open all in terminal",
            if batch_idle { Some(wmsg(WorkspaceMsg::BatchOpenTerminal)) } else { None },
            ButtonKind::Secondary,
        ));

    let mut repo_list = Column::new().spacing(6).width(Length::Fill);
    if app.workspace.batch_results.is_empty() {
        if app.workspace.batch_busy {
            repo_list = repo_list.push(loading(c, "Running the workspace batch action…"));
        }
    } else {
        let mut results = Column::new().spacing(4).width(Length::Fill);
        for r in &app.workspace.batch_results {
            results = results.push(batch_result_row(c, r));
        }
        repo_list = repo_list.push(section(c, "Batch results", None, results.into()));
    }
    if repos.is_empty() {
        repo_list = repo_list.push(empty(
            c,
            "repo",
            "This workspace has no repositories",
            "Use Add repository to pick a folder on this computer that contains a Git repository. It is linked to the workspace only; the repository stays where it is.",
        ));
    } else {
        for r in &repos {
            repo_list = repo_list.push(workspace_repo_row(c, r, app.workspace.statuses.get(&r.path)));
        }
    }
    body = body.push(card_pad(
        c,
        Column::new()
            .spacing(10)
            .width(Length::Fill)
            .push(head)
            .push(batch_row)
            .push(repo_list),
    ));

    // Workspace-specific settings.
    let form = Column::new().spacing(8).width(Length::Fill)
        .push(small(
            c,
            format!("These overrides apply only to \"{}\". Leave a field empty to use the application-wide setting.", ws.name),
        ))
        .push(text("Terminal shell override").size(11.5).color(c.text_secondary).font(SEMI))
        .push(input(
            c,
            "Empty = application default shell (for example powershell, pwsh, cmd, bash)",
            &app.workspace.shell_override,
            |v| Message::Workspace(WorkspaceMsg::ShellOverride(v)),
        ))
        .push(text("External editor command override").size(11.5).color(c.text_secondary).font(SEMI))
        .push(input(
            c,
            "Empty = application editor setting (for example code --goto)",
            &app.workspace.editor_override,
            |v| Message::Workspace(WorkspaceMsg::EditorOverride(v)),
        ))
        .push(text("Workspace batch command").size(11.5).color(c.text_secondary).font(SEMI))
        .push(input(
            c,
            "Command to run in each repository (for example git status --short)",
            &app.workspace.command,
            |v| Message::Workspace(WorkspaceMsg::CommandChanged(v)),
        ))
        .push(small(c, "Saved per workspace. Run command executes it in every repository in the active workspace."))
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(btn_sm(c, "Save settings", Some(wmsg(WorkspaceMsg::SaveSettings)), ButtonKind::Primary))
                .push(small(c, "Overrides are stored per workspace and used by terminals and external editors opened from this workspace."))
                .push(hfill()),
        )
        .push(check(
            c,
            "Restore the active workspace when Patchwork starts",
            app.settings.restore_workspace,
            |b| Message::SettingsUi(SettingsMsg::SetRestoreWorkspace(b)),
        ));
    body = body.push(section(c, "Workspace settings", None, form.into()));

    page(
        c,
        "Workspaces",
        Some("Group repositories into projects and switch between them"),
        actions,
        body.into(),
    )
}

fn batch_result_row<'a>(c: &Colors, r: &crate::state::WorkspaceBatchResult) -> El<'a> {
    let cc = *c;
    let (ok, text_result) = match &r.result {
        Ok(t) => (true, t.clone()),
        Err(e) => (false, e.clone()),
    };
    let color = if ok { c.success } else { c.danger };
    container(
        Column::new()
            .spacing(3)
            .width(Length::Fill)
            .push(
                Row::new()
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .push(icons::icon(if ok { "check" } else { "alert" }, 13.0, color))
                    .push(text(r.repo.clone()).size(12.5).color(c.text).font(SEMI))
                    .push(hfill()),
            )
            .push(text(text_result).size(11.5).color(if ok { c.text_secondary } else { c.danger }).wrapping(iced::widget::text::Wrapping::Word)),
    )
    .padding([6, 8])
    .width(Length::Fill)
    .style(move |_t| style::elevated(&cc))
    .into()
}

fn workspace_row<'a>(c: &Colors, w: &Workspace, active: bool) -> El<'a> {
    let cc = *c;
    let mut row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("layers", 16.0, if active { c.accent } else { c.text_secondary }))
        .push(text(w.name.clone()).size(13.5).color(c.text).font(if active { SEMI } else { Font::DEFAULT }));
    if active {
        row = row.push(badge(c, "Active", BadgeKind::Accent));
    }
    row = row
        .push(small(c, format!("last opened {}", crate::util::relative_time_now(w.last_opened_at))))
        .push(hfill());
    if !active {
        row = row.push(btn_sm(c, "Switch", Some(wmsg(WorkspaceMsg::Select(w.id))), ButtonKind::Primary));
    }
    row = row.push(btn_sm(c, "Rename", Some(wmsg(WorkspaceMsg::Rename(w.id))), ButtonKind::Ghost));
    row = row.push(btn_sm(c, "Delete", Some(wmsg(WorkspaceMsg::Delete(w.id))), ButtonKind::Ghost));
    container(row)
        .padding([6, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn repo_status_el<'a>(c: &Colors, load: Option<&Load<RepoStatus>>) -> El<'a> {
    match load {
        None | Some(Load::Idle) => small(c, "Status not loaded yet"),
        Some(Load::Loading) => small(c, "Reading repository status…"),
        Some(Load::Failed(e)) => text(format!("Status failed: {e}")).size(11.5).color(c.danger).into(),
        Some(Load::Ready(s)) => {
            let mut row = Row::new().spacing(6).align_y(Alignment::Center);
            if s.detached {
                row = row.push(badge(c, "Detached HEAD", BadgeKind::Warning));
            } else if s.branch.is_empty() {
                row = row.push(badge(c, "No branch", BadgeKind::Neutral));
            } else {
                row = row.push(badge(c, s.branch.clone(), BadgeKind::Accent));
            }
            if let Some(up) = &s.upstream {
                row = row.push(small(c, format!("tracking {up}")));
            }
            if s.ahead > 0 {
                row = row.push(badge(c, format!("{} ahead", s.ahead), BadgeKind::Info));
            }
            if s.behind > 0 {
                row = row.push(badge(c, format!("{} behind", s.behind), BadgeKind::Warning));
            }
            if let Some(op) = s.operation {
                row = row.push(badge(c, op.label(), BadgeKind::Warning));
            }
            if s.initial {
                row = row.push(badge(c, "No commits yet", BadgeKind::Neutral));
            }
            if s.is_clean() {
                row = row.push(badge(c, "Clean", BadgeKind::Success));
            } else {
                row = row.push(badge(c, format!("{} changed file(s)", s.files.len()), BadgeKind::Warning));
            }
            row.into()
        }
    }
}

fn workspace_repo_row<'a>(c: &Colors, repo: &WorkspaceRepo, status: Option<&Load<RepoStatus>>) -> El<'a> {
    let cc = *c;
    let path = repo.path.clone();
    let info = Column::new()
        .spacing(3)
        .width(Length::Fill)
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("repo", 15.0, c.text_secondary))
                .push(text(repo.name.clone()).size(13.5).color(c.text).font(SEMI)),
        )
        .push(text(path.clone()).size(11.5).color(c.text_muted).font(MONO))
        .push(repo_status_el(c, status));
    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(container(info).width(Length::Fill))
        .push(btn_sm(c, "Open", Some(wmsg(WorkspaceMsg::OpenRepo(path.clone()))), ButtonKind::Primary))
        .push(btn_sm(c, "Terminal", Some(wmsg(WorkspaceMsg::NewTerminal(path.clone()))), ButtonKind::Ghost))
        .push(btn_sm(c, "History", Some(wmsg(WorkspaceMsg::OpenHistory(path.clone()))), ButtonKind::Ghost))
        .push(btn_sm(c, "Compare", Some(wmsg(WorkspaceMsg::OpenCompare(path.clone()))), ButtonKind::Ghost))
        .push(btn_sm(
            c,
            "Remove",
            Some(wmsg(WorkspaceMsg::RemoveRepo { workspace_id: repo.workspace_id, path: repo.path.clone() })),
            ButtonKind::Ghost,
        ));
    container(row)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}
