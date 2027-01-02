//! GitHub Actions screen: repository selection, workflows, runs, jobs and logs.

use crate::app::App;
use crate::github::types::WorkflowRun;
use crate::message::Message;
use crate::state::{ActionsMsg, Load, RunDetailState};
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, scrollable, Column, Row};
use iced::{Alignment, Length};

const STATUS_FILTERS: [&str; 7] = ["all", "queued", "in_progress", "completed", "success", "failure", "cancelled"];

#[derive(Clone, PartialEq)]
struct WfOpt {
    id: Option<i64>,
    label: String,
}

impl std::fmt::Display for WfOpt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn rel(iso: &Option<String>) -> String {
    iso.as_deref()
        .and_then(crate::util::parse_iso)
        .map(|dt| crate::util::relative_time_now(dt.timestamp()))
        .unwrap_or_default()
}

fn row_btn<'a>(c: &Colors, content: El<'a>, msg: Message) -> El<'a> {
    let cc = *c;
    button(content)
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |t, s| style::button_style(&cc, ButtonKind::Subtle)(t, s))
        .on_press(msg)
        .into()
}

fn select_row_btn<'a>(c: &Colors, content: El<'a>, msg: Message, selected: bool) -> El<'a> {
    let cc = *c;
    button(content)
        .width(Length::Fill)
        .padding([8, 10])
        .style(move |t, s| style::button_style(&cc, if selected { ButtonKind::Secondary } else { ButtonKind::Subtle })(t, s))
        .on_press(msg)
        .into()
}

fn label_col<'a>(c: &Colors, label: &str, control: El<'a>) -> El<'a> {
    Column::new()
        .spacing(4)
        .push(text(label.to_string()).size(11).color(c.text_muted))
        .push(control)
        .into()
}

fn pretty(s: &str) -> String {
    s.replace('_', " ")
}

fn status_badge<'a>(c: &Colors, status: &Option<String>, conclusion: &Option<String>) -> El<'a> {
    match conclusion.as_deref().filter(|s| !s.is_empty()) {
        Some(concl) => badge(c, pretty(concl), state_kind(concl)),
        None => {
            let st = status.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "queued".into());
            badge(c, pretty(&st), state_kind(&st))
        }
    }
}

fn run_icon_color(c: &Colors, status: &Option<String>, conclusion: &Option<String>) -> iced::Color {
    if let Some(concl) = conclusion.as_deref().filter(|s| !s.is_empty()) {
        return badge_fg(c, state_kind(concl));
    }
    match status.as_deref() {
        Some("in_progress") | Some("queued") | Some("waiting") | Some("pending") | Some("requested") => c.info,
        _ => c.text_muted,
    }
}

pub fn view(app: &App) -> El<'_> {
    let c = app.colors;
    let a = &app.actions;

    let input_row: El<'_> = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(container(input_submit(
            &c,
            "owner/repository or GitHub URL",
            &a.repo_input,
            |v| Message::Actions(ActionsMsg::RepoInput(v)),
            Some(Message::Actions(ActionsMsg::LoadRepo)),
        ))
        .width(Length::Fill))
        .push(btn(&c, "Load repository", Some(Message::Actions(ActionsMsg::LoadRepo)), ButtonKind::Primary))
        .into();

    let mut actions: Vec<El<'_>> = Vec::new();
    if a.repo.is_some() {
        actions.push(icon_btn_tip(
            &c,
            "refresh",
            "Refresh workflows and runs",
            Some(Message::Actions(ActionsMsg::Refresh)),
            ButtonKind::Ghost,
        ));
    }

    let content: El<'_> = match &a.repo {
        None => view_choose(app, input_row),
        Some((owner, repo)) => view_repo(app, owner, repo, input_row),
    };

    page(&c, "Actions", Some("Workflows, runs, jobs and logs"), actions, content)
}

fn view_choose<'a>(app: &'a App, input_row: El<'a>) -> El<'a> {
    let c = app.colors;
    let a = &app.actions;

    let intro = card_pad(
        &c,
        Column::new()
            .spacing(8)
            .push(h3(&c, "Repository"))
            .push(muted(&c, "Enter owner/name, or pick a recently visited repository."))
            .push(input_row),
    );

    let body: El<'a> = if a.recent_repos.is_empty() {
        empty(
            &c,
            "actions",
            "No recent repositories",
            "Open a repository from Repositories first, or enter owner/name above. Actions needs a signed-in account with access to the repository.",
        )
    } else {
        let mut list = Column::new().spacing(6).width(Length::Fill);
        for r in &a.recent_repos {
            let desc = if r.description.trim().is_empty() { String::new() } else { format!(" — {}", crate::util::truncate(&r.description, 90)) };
            let sub = format!("{}{} · visited {}", r.full_name, desc, crate::util::relative_time_now(r.visited_at));
            let mut line = Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(icons::icon("repo", 15.0, c.text_secondary))
                .push(
                    Column::new()
                        .spacing(2)
                        .push(h3(&c, r.full_name.as_str()))
                        .push(small(&c, sub))
                        .width(Length::Fill),
                );
            if !r.language.is_empty() {
                line = line.push(small(&c, r.language.as_str()));
            }
            if r.stars > 0 {
                line = line.push(small(&c, format!("★ {}", crate::util::format_number(r.stars))));
            }
            if r.is_private {
                line = line.push(badge(&c, "Private", BadgeKind::Neutral));
            }
            line = line.push(icons::icon("chevron-right", 14.0, c.text_muted));
            list = list.push(row_btn(&c, line.into(), Message::Actions(ActionsMsg::SelectRecent(r.full_name.clone()))));
        }
        list.into()
    };

    let trailing = Some(btn_icon(&c, "refresh", Some("Reload"), Some(Message::Actions(ActionsMsg::Refresh)), ButtonKind::Ghost));
    Column::new()
        .spacing(16)
        .width(Length::Fill)
        .push(intro)
        .push(section(&c, "Recent repositories", trailing, body))
        .into()
}

fn view_repo<'a>(app: &'a App, owner: &str, repo: &str, input_row: El<'a>) -> El<'a> {
    let c = app.colors;
    let a = &app.actions;
    let full = format!("{owner}/{repo}");

    let mut col = Column::new().spacing(16).width(Length::Fill);

    // Repository switcher.
    col = col.push(card_pad(
        &c,
        Column::new()
            .spacing(10)
            .push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon("repo", 16.0, c.accent))
                    .push(h2(&c, full.as_str()))
                    .push(badge(&c, "Actions", BadgeKind::Accent))
                    .push(hfill())
                    .push(btn_sm(
                        &c,
                        "Open on GitHub",
                        Some(Message::Actions(ActionsMsg::OpenInBrowser(format!("https://github.com/{full}/actions")))),
                        ButtonKind::Secondary,
                    )),
            )
            .push(input_row),
    ));

    // Filters.
    let wf_opts: Vec<WfOpt> = {
        let mut v = vec![WfOpt { id: None, label: "All workflows".into() }];
        if let Some(list) = a.workflows.ready() {
            for w in list {
                v.push(WfOpt { id: Some(w.id), label: format!("{} · {}", w.name, w.state) });
            }
        }
        v
    };
    let wf_selected = match a.selected_workflow {
        Some(id) => wf_opts.iter().find(|o| o.id == Some(id)).cloned(),
        None => wf_opts.first().cloned(),
    };
    let status_opts: Vec<&'static str> = STATUS_FILTERS.to_vec();
    let status_selected = status_opts.iter().copied().find(|s| *s == a.status_filter);

    let filters = Row::new()
        .spacing(12)
        .align_y(Alignment::End)
        .push(label_col(
            &c,
            "Workflow",
            container(pick(&c, wf_opts, wf_selected, "All workflows", |o: WfOpt| Message::Actions(ActionsMsg::SelectWorkflow(o.id)))).width(Length::Fixed(260.0)).into(),
        ))
        .push(label_col(
            &c,
            "Status",
            container(pick(&c, status_opts, status_selected, "Any status", |s: &'static str| {
                Message::Actions(ActionsMsg::SetStatusFilter(s.to_string()))
            }))
            .width(Length::Fixed(170.0))
            .into(),
        ))
        .push(label_col(
            &c,
            "Branch (Enter or Refresh applies)",
            container(input_submit(
                &c,
                "Any branch",
                &a.branch_filter,
                |v| Message::Actions(ActionsMsg::BranchFilter(v)),
                Some(Message::Actions(ActionsMsg::Refresh)),
            ))
            .width(Length::Fixed(240.0))
            .into(),
        ));
    col = col.push(card_pad(&c, filters));

    // Run detail panel (when a run is open).
    if let Some(d) = &a.run_detail {
        col = col.push(view_run_detail(&c, d));
    }

    // Workflows.
    let wf_section: El<'a> = section(
        &c,
        "Workflows",
        None,
        state(&c, &a.workflows, |list| {
            if list.is_empty() {
                return empty(
                    &c,
                    "workflow",
                    "No workflows",
                    "This repository has no GitHub Actions workflows under .github/workflows.",
                );
            }
            let mut rows = Column::new().spacing(6).width(Length::Fill);
            for w in list {
                let active = w.state.eq_ignore_ascii_case("active");
                let mut row = Row::new()
                    .spacing(10)
                    .align_y(Alignment::Center)
                    .push(icons::icon("workflow", 15.0, if active { c.success } else { c.text_muted }))
                    .push(
                        Column::new()
                            .spacing(2)
                            .push(h3(&c, w.name.as_str()))
                            .push(small(&c, w.path.as_str()))
                            .width(Length::Fill),
                    )
                    .push(badge(&c, if active { "active".to_string() } else { w.state.clone() }, if active { BadgeKind::Success } else { BadgeKind::Neutral }));
                let updated = rel(&w.updated_at);
                if !updated.is_empty() {
                    row = row.push(small(&c, format!("updated {updated}")));
                }
                row = row.push(btn_sm(&c, "View runs", Some(Message::Actions(ActionsMsg::SelectWorkflow(Some(w.id)))), ButtonKind::Secondary));
                row = row.push(btn_sm(
                    &c,
                    if active { "Disable" } else { "Enable" },
                    Some(Message::Actions(ActionsMsg::ToggleWorkflowEnabled { id: w.id, enable: !active })),
                    ButtonKind::Ghost,
                ));
                rows = rows.push(row);
            }
            rows.into()
        }),
    );
    col = col.push(wf_section);

    // Runs.
    let runs_trailing: Option<El<'a>> = a.runs.ready().map(|(total, list)| {
        if *total > 0 {
            small(&c, format!("{} of {} runs", crate::util::format_number(list.len() as u64), crate::util::format_number(*total)))
        } else {
            small(&c, "0 runs")
        }
    });
    let runs_section: El<'a> = section(
        &c,
        "Workflow runs",
        runs_trailing,
        state(&c, &a.runs, |(total, list)| {
            if list.is_empty() {
                return empty(&c, "workflow", "No workflow runs", "No runs match the selected workflow, status and branch filters.");
            }
            let mut rows = Column::new().spacing(6).width(Length::Fill);
            for run in list {
                rows = rows.push(run_row(&c, run));
            }
            if (list.len() as u64) < *total {
                let label = format!("Load more runs ({} loaded)", crate::util::format_number(list.len() as u64));
                rows = rows.push(
                    container(btn(&c, &label, Some(Message::Actions(ActionsMsg::LoadMoreRuns)), ButtonKind::Secondary))
                        .width(Length::Fill)
                        .align_x(Alignment::Center)
                        .padding([6, 0]),
                );
            } else {
                rows = rows.push(container(small(&c, format!("All {} runs loaded.", crate::util::format_number(*total))))
                    .width(Length::Fill)
                    .align_x(Alignment::Center)
                    .padding([6, 0]));
            }
            rows.into()
        }),
    );
    col = col.push(runs_section);

    col.into()
}

fn run_row<'a>(c: &Colors, run: &WorkflowRun) -> El<'a> {
    let wf = run
        .workflow
        .as_ref()
        .map(|w| w.name.clone())
        .filter(|n| !n.is_empty())
        .or_else(|| run.name.clone())
        .unwrap_or_else(|| run.path.clone());

    let mut title_row = Row::new().spacing(8).align_y(Alignment::Center).push(h3(c, run.display_title.as_str()));
    title_row = title_row.push(small(c, format!("#{}", run.run_number)));

    let mut sub_parts: Vec<String> = vec![wf, run.event.clone()];
    if let Some(b) = run.head_branch.as_deref().filter(|b| !b.is_empty()) {
        sub_parts.push(b.to_string());
    }
    if !run.head_sha.is_empty() {
        sub_parts.push(run.head_sha.chars().take(7).collect());
    }
    if let Some(actor) = run.actor.as_ref() {
        sub_parts.push(format!("by {}", actor.login));
    }
    let mut sub = sub_parts.join(" · ");
    let created = rel(&run.created_at);
    if !created.is_empty() {
        sub = format!("{sub} · {created}");
    }

    let mut right = Row::new().spacing(8).align_y(Alignment::Center).push(status_badge(c, &run.status, &run.conclusion));
    if let Some(attempt) = run.run_attempt.filter(|n| *n > 1) {
        right = right.push(badge(c, format!("attempt {attempt}"), BadgeKind::Neutral));
    }
    right = right.push(icons::icon("chevron-right", 14.0, c.text_muted));

    let line = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(icons::icon("play", 15.0, run_icon_color(c, &run.status, &run.conclusion)))
        .push(Column::new().spacing(2).push(title_row).push(small(c, sub)).width(Length::Fill))
        .push(right);
    row_btn(c, line.into(), Message::Actions(ActionsMsg::OpenRun(run.id)))
}

fn step_badge<'a>(c: &Colors, status: &Option<String>, conclusion: &Option<String>) -> El<'a> {
    if let Some(concl) = conclusion.as_deref().filter(|s| !s.is_empty()) {
        badge(c, pretty(concl), state_kind(concl))
    } else {
        let st = status.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "pending".into());
        badge(c, pretty(&st), state_kind(&st))
    }
}

fn view_run_detail<'a>(c: &Colors, d: &RunDetailState) -> El<'a> {
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let title = match d.run.ready() {
        Some(r) => format!("Run #{} · {}", r.run_number, r.display_title),
        None => format!("Run {}", d.run_id),
    };

    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("play", 16.0, c.accent))
        .push(h2(c, title))
        .push(hfill())
        .push(btn_sm(c, "Refresh", Some(Message::Actions(ActionsMsg::RefreshRun)), ButtonKind::Secondary))
        .push(icon_btn(c, "x", Some(Message::Actions(ActionsMsg::CloseRun)), ButtonKind::Ghost));
    col = col.push(head);

    if let Some(e) = &d.error {
        col = col.push(error_box(c, e.as_str(), Some(Message::Actions(ActionsMsg::RefreshRun))));
    }

    let run_block: El<'a> = state(c, &d.run, |run| run_info(c, run, d.busy));
    col = col.push(run_block);

    // Jobs.
    let jobs_body: El<'a> = state(c, &d.jobs, |jobs| {
        if jobs.is_empty() {
            return empty(c, "workflow", "No jobs", "This run has no jobs to show yet.");
        }
        let mut rows = Column::new().spacing(6).width(Length::Fill);
        let mut selected_steps: Option<(String, &crate::github::types::WorkflowJob)> = None;
        for j in jobs {
            let selected = d.selected_job == Some(j.id);
            if selected {
                selected_steps = Some((j.name.clone(), j));
            }
            let mut sub_parts: Vec<String> = Vec::new();
            if let Some(runner) = j.runner_name.as_deref().filter(|r| !r.is_empty()) {
                sub_parts.push(format!("runner {runner}"));
            }
            if !j.steps.is_empty() {
                sub_parts.push(format!("{} steps", j.steps.len()));
            }
            let started = rel(&j.started_at);
            if !started.is_empty() {
                sub_parts.push(format!("started {started}"));
            }
            let line = Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(status_badge(c, &j.status, &j.conclusion))
                .push(
                    Column::new()
                        .spacing(2)
                        .push(h3(c, j.name.as_str()))
                        .push(small(c, sub_parts.join(" · ")))
                        .width(Length::Fill),
                )
                .push(if selected { icons::icon("check", 14.0, c.accent) } else { icons::icon("chevron-right", 14.0, c.text_muted) });
            rows = rows.push(select_row_btn(c, line.into(), Message::Actions(ActionsMsg::SelectJob(j.id)), selected));
        }
        if let Some((name, job)) = selected_steps {
            if !job.steps.is_empty() {
                let mut steps = Column::new().spacing(4).width(Length::Fill).push(text(format!("Steps · {name}")).size(12).color(c.text_secondary));
                for s in &job.steps {
                    let mut line = Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(small(c, format!("{}.", s.number)))
                        .push(text(s.name.clone()).size(12.5).color(c.text).width(Length::Fill))
                        .push(step_badge(c, &s.status, &s.conclusion));
                    if let (Some(a), Some(b)) = (
                        s.started_at.as_deref().and_then(crate::util::parse_iso),
                        s.completed_at.as_deref().and_then(crate::util::parse_iso),
                    ) {
                        let secs = (b - a).num_seconds().max(0);
                        line = line.push(small(c, format!("{}s", secs)));
                    }
                    steps = steps.push(line);
                }
                let cc = *c;
                rows = rows.push(container(steps).padding([8, 10]).style(move |_t| iced::widget::container::Style {
                    background: Some(iced::Background::Color(cc.input_bg)),
                    border: iced::Border { color: cc.border, width: 1.0, radius: 12.0.into() },
                    ..Default::default()
                }));
            }
        }
        rows.into()
    });
    col = col.push(section(c, "Jobs", None, jobs_body));

    // Logs.
    let logs_trailing: Option<El<'a>> = d
        .jobs
        .ready()
        .and_then(|js| js.iter().find(|j| Some(j.id) == d.selected_job))
        .map(|j| small(c, j.name.as_str()));

    let logs_body: El<'a> = match &d.logs {
        Load::Idle => small(c, "Select a job to load its logs."),
        Load::Loading => loading(c, "Loading logs…"),
        Load::Failed(e) => error_box(c, e.as_str(), None),
        Load::Ready(log_text) => {
            const LIMIT: usize = 200_000;
            let count = log_text.chars().count();
            let (shown, clipped) = if count > LIMIT {
                let start = log_text.char_indices().nth(count - LIMIT).map(|(i, _)| i).unwrap_or(0);
                (format!("… (earlier log output clipped)\n{}", &log_text[start..]), true)
            } else {
                (log_text.clone(), false)
            };
            let _ = clipped;
            let cc = *c;
            let block = container(text(shown).size(12).color(cc.text).font(MONO))
                .width(Length::Fill)
                .padding(10)
                .style(move |_t| iced::widget::container::Style {
                    background: Some(iced::Background::Color(cc.input_bg)),
                    border: iced::Border { color: cc.border, width: 1.0, radius: 12.0.into() },
                    ..Default::default()
                });
            scrollable(block)
                .height(Length::Fixed(320.0))
                .width(Length::Fill)
                .style(move |_t, _s| style::scrollable_style(&cc))
                .into()
        }
    };
    col = col.push(section(c, "Logs", logs_trailing, logs_body));

    card_pad(c, col)
}

fn run_info<'a>(c: &Colors, run: &WorkflowRun, busy: bool) -> El<'a> {
    let active = run.status.as_deref() != Some("completed");
    let wf_name = run
        .workflow
        .as_ref()
        .map(|w| w.name.clone())
        .filter(|n| !n.is_empty())
        .or_else(|| run.name.clone())
        .unwrap_or_else(|| run.path.clone());

    let mut controls = Row::new().spacing(8).align_y(Alignment::Center).push(status_badge(c, &run.status, &run.conclusion));
    if active {
        if let Some(st) = run.status.as_deref() {
            controls = controls.push(badge(c, pretty(st), BadgeKind::Info));
        }
    }
    controls = controls
        .push(btn_sm(
            c,
            "Cancel run",
            if active && !busy { Some(Message::Actions(ActionsMsg::CancelRun)) } else { None },
            ButtonKind::Danger,
        ))
        .push(btn_sm(
            c,
            "Re-run jobs",
            if !active && !busy { Some(Message::Actions(ActionsMsg::RerunRun)) } else { None },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Re-run failed jobs",
            if !active && !busy { Some(Message::Actions(ActionsMsg::RerunFailed)) } else { None },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Open on GitHub",
            Some(Message::Actions(ActionsMsg::OpenInBrowser(run.html_url.clone()))),
            ButtonKind::Secondary,
        ));

    let actor = run.actor.as_ref().map(|u| u.login.clone()).unwrap_or_else(|| "unknown".into());
    let event = run.event.clone();
    let branch = run.head_branch.clone().filter(|b| !b.is_empty()).unwrap_or_else(|| "(detached)".into());
    let head = if run.head_sha.is_empty() { "?".to_string() } else { run.head_sha.chars().take(12).collect() };
    let created = rel(&run.created_at);
    let updated = rel(&run.updated_at);
    let started = rel(&run.run_started_at);
    let attempt = run.run_attempt.map(|n| format!("#{n}")).unwrap_or_else(|| "—".into());
    let path = run.path.clone();

    let meta1 = Row::new()
        .spacing(22)
        .push(kv(c, "Workflow", wf_name))
        .push(kv(c, "Event", event))
        .push(kv(c, "Branch", branch))
        .push(kv(c, "Actor", actor));
    let meta2 = Row::new()
        .spacing(22)
        .push(kv(c, "Head commit", format!("{head} · {}", run.head_sha)))
        .push(kv(c, "Attempt", attempt))
        .push(kv(c, "Created", if created.is_empty() { "—".into() } else { created }))
        .push(kv(c, "Updated", if updated.is_empty() { "—".into() } else { updated }))
        .push(kv(c, "Started", if started.is_empty() { "—".into() } else { started }));

    let mut col = Column::new().spacing(10).width(Length::Fill);
    col = col.push(controls);
    col = col.push(meta1);
    col = col.push(meta2);
    if !path.is_empty() {
        col = col.push(small(c, format!("Workflow file: {path}")));
    }
    if run.workflow.as_ref().map(|w| w.state.as_str()) == Some("disabled_manually") {
        col = col.push(badge(c, "workflow disabled", BadgeKind::Warning));
    }
    col.into()
}
