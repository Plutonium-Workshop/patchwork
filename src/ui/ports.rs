//! Port manager screen: listening ports, command folder, quick dev commands, managed
//! processes and cloudflared quick tunnels.

use crate::app::App;
use crate::message::Message;
use crate::ports::{CloudflareTunnel, PortJob, PortKind, TunnelState, PRESETS};
use crate::state::{CommandId, PortsMsg};
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{container, row, stack, text, Column, Row, Space};
use iced::{Alignment, Color, Length};

/// Ports and tunnels screen.
pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let ports = &app.ports;
    let ui = &app.ports_ui;
    let cloudflared_ready = ports.cloudflared.is_some();
    // Shared reveal progress (0..=1) for output panels that just expanded.
    let reveal = crate::anim::opening(ui.expanded_at, crate::anim::DUR_EXPAND);

    let mut actions: Vec<El<'_>> = vec![btn_icon(
        c,
        "refresh",
        Some("Refresh ports"),
        Some(Message::Ports(PortsMsg::RefreshListeners)),
        ButtonKind::Secondary,
    )];
    if ports.jobs.iter().any(|j| !j.running()) {
        actions.push(btn(
            c,
            "Clear finished",
            Some(Message::Ports(PortsMsg::ClearFinished)),
            ButtonKind::Ghost,
        ));
    }

    let mut col = Column::new().spacing(14).width(Length::Fill);

    // ----- Command folder (kept at the top so it is easy to find) -----
    let cwd = app.ports_cwd();
    let default_cwd = app.ports_default_cwd();
    let has_override = ui.cwd_override.is_some();
    let mut cwd_col = Column::new().spacing(6).width(Length::Fill);
    let cwd_line: El<'_> = match &cwd {
        Some(p) => row![
            small(c, if has_override { "Commands run in this folder:" } else { "Commands run in (open repository):" }),
            mono(c, p.display().to_string(), 12.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        None => row![
            icons::icon("alert", 14.0, c.warning),
            small(c, "No folder selected. Choose a folder so commands know where to run."),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
    };
    let mut dir_actions = Row::new()
        .spacing(6)
        .align_y(Alignment::Center)
        .push(btn_icon(
            c,
            "folder-open",
            Some("Change folder…"),
            Some(Message::Ports(PortsMsg::ChooseDirectory)),
            ButtonKind::Primary,
        ));
    if has_override {
        dir_actions = dir_actions.push(btn(
            c,
            if default_cwd.is_some() { "Use repository folder" } else { "Clear folder" },
            Some(Message::Ports(PortsMsg::ClearDirectory)),
            ButtonKind::Ghost,
        ));
    }
    cwd_col = cwd_col.push(cwd_line).push(dir_actions);
    col = col.push(section(
        c,
        "Command folder",
        Some(small(c, "Quick commands and presets run here")),
        card(c, cwd_col),
    ));

    // ----- Open ports -----
    let show_all = ui.show_all_ports;
    let total_listeners = ports.listeners.len();
    let developer_count = ports.listeners.iter().filter(|l| ports.listener_visible(l, false)).count();
    let visible_listeners: Vec<&crate::ports::Listener> = ports
        .listeners
        .iter()
        .filter(|l| ports.listener_visible(l, show_all))
        .collect();
    let hidden_count = total_listeners - developer_count;
    let listening_subtitle = if show_all {
        format!("{total_listeners} listening")
    } else {
        format!("{developer_count} developer of {total_listeners} listening")
    };
    let filter_bar: El<'_> = row![
        small(
            c,
            if show_all {
                format!("Showing all {total_listeners} listening port(s).")
            } else if hidden_count > 0 {
                format!("Showing {developer_count} developer port(s); {hidden_count} app/service port(s) hidden.")
            } else {
                format!("Showing {developer_count} developer port(s); no hidden ports.")
            },
        ),
        hfill(),
        btn_sm(
            c,
            "Developer ports",
            Some(Message::Ports(PortsMsg::SetShowAllPorts(false))),
            if show_all { ButtonKind::Secondary } else { ButtonKind::Primary },
        ),
        btn_sm(
            c,
            "All ports",
            Some(Message::Ports(PortsMsg::SetShowAllPorts(true))),
            if show_all { ButtonKind::Primary } else { ButtonKind::Secondary },
        ),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into();
    let listeners_body: El<'_> = if total_listeners == 0 {
        empty(
            c,
            "globe",
            "No listening TCP ports found",
            "Start a dev server or another local service, then refresh. Patchwork scans TCP listeners every few seconds.",
        )
    } else if visible_listeners.is_empty() {
        card(
            c,
            Column::new()
                .spacing(0)
                .width(Length::Fill)
                .push(container(filter_bar).padding([8, 10]))
                .push(empty(
                    c,
                    "filter",
                    "No developer ports found",
                    &format!("{hidden_count} app or Windows service port(s) are hidden. Choose All ports to see them, or start a dev server."),
                )),
        )
    } else {
        let mut rows = Column::new().spacing(0).width(Length::Fill);
        rows = rows.push(container(filter_bar).padding([8, 10]));
        rows = rows.push(
            container(
                row![
                    container(small(c, "Port")).width(Length::Fixed(70.0)),
                    container(small(c, "Address")).width(Length::Fixed(170.0)),
                    container(small(c, "Process")).width(Length::Fill),
                    container(small(c, "PID")).width(Length::Fixed(70.0)),
                    Space::new(Length::Fixed(230.0), Length::Shrink),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([4, 8]),
        );
        for l in &visible_listeners {
            let port = l.port;
            let kind = ports.listener_kind(l);
            let job_id = ports
                .jobs
                .iter()
                .find(|j| j.running() && (j.port == Some(port) || j.expected_port == Some(port)))
                .map(|j| j.id);
            let open_url = format!("http://127.0.0.1:{port}");
            let cc = *c;
            let mut process_cell = Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(text(l.process.clone()).size(12.5).color(c.text));
            if show_all {
                process_cell = process_cell.push(port_kind_badge(c, kind));
            }
            // Sharing exposes a local port to the public internet, so it takes two clicks,
            // and it is unavailable until cloudflared has been found.
            let share_action: El<'_> = if !cloudflared_ready {
                btn_sm(c, "Share", None, ButtonKind::Secondary)
            } else if ui.share_confirm == Some(port) {
                row![
                    btn_sm(
                        c,
                        "Confirm public share",
                        Some(Message::Ports(PortsMsg::StartTunnel { port, job_id })),
                        ButtonKind::Danger,
                    ),
                    btn_sm(c, "Cancel", Some(Message::Ports(PortsMsg::CancelShare)), ButtonKind::Ghost),
                ]
                .spacing(4)
                .into()
            } else {
                btn_sm(c, "Share", Some(Message::Ports(PortsMsg::AskShare(port))), ButtonKind::Secondary)
            };
            rows = rows.push(
                container(
                    row![
                        container(text(format!(":{port}")).size(13.0).color(c.accent).font(MONO)).width(Length::Fixed(70.0)),
                        container(mono(c, l.address.clone(), 12.0)).width(Length::Fixed(170.0)),
                        container(process_cell).width(Length::Fill),
                        container(mono(c, l.pid.to_string(), 12.0)).width(Length::Fixed(70.0)),
                        row![
                            btn_sm(c, "Open", Some(Message::OpenUrl(open_url)), ButtonKind::Ghost),
                            share_action,
                        ]
                        .spacing(6)
                        .width(Length::Fixed(230.0)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([6, 8])
                .width(Length::Fill)
                .style(move |_t| container::Style {
                    border: iced::Border { color: cc.border, width: 1.0, radius: 0.0.into() },
                    ..container::Style::default()
                }),
            );
        }
        card(c, rows)
    };
    col = col.push(section(
        c,
        "Open ports",
        Some(small(c, listening_subtitle)),
        listeners_body,
    ));

    // ----- Quick commands -----
    let command_placeholder = if has_override {
        "Command to run in the chosen folder (for example: npm run dev)"
    } else {
        "Command to run in the open repository folder (for example: npm run dev)"
    };
    let run_row = row![
        container(input_submit(
            c,
            command_placeholder,
            &ui.command_input,
            |v| Message::Ports(PortsMsg::CommandChanged(v)),
            Some(Message::Ports(PortsMsg::RunCommand)),
        ))
        .width(Length::Fill),
        btn(c, "Run", Some(Message::Ports(PortsMsg::RunCommand)), ButtonKind::Primary),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let mut presets_col = Column::new().spacing(6).width(Length::Fill);
    for chunk in PRESETS.chunks(4) {
        let mut row = Row::new().spacing(6).align_y(Alignment::Center);
        for p in chunk {
            row = row.push(btn_icon(
                c,
                "play",
                Some(p.label),
                Some(Message::Ports(PortsMsg::RunPreset(p.command.to_string()))),
                ButtonKind::Secondary,
            ));
        }
        presets_col = presets_col.push(row);
    }
    let quick_hint = small(
        c,
        "Commands and presets start in the Command folder at the top of this screen. Use Change folder there to pick a different folder; running processes keep the folder they started in.",
    );
    col = col.push(section(
        c,
        "Quick commands",
        None,
        Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(run_row)
            .push(presets_col)
            .push(quick_hint)
            .into(),
    ));

    // ----- Managed processes -----
    let jobs_body: El<'_> = if ports.jobs.is_empty() {
        empty(
            c,
            "terminal",
            "No commands started yet",
            "Pick a preset or type a command above. Each command runs in its own process tree, shows its output here and can be stopped with one click.",
        )
    } else {
        let mut jobs = Column::new().spacing(10).width(Length::Fill);
        for j in ports.jobs.iter().rev() {
            jobs = jobs.push(job_card(c, j, ui.expanded_job == Some(j.id), reveal));
        }
        jobs.into()
    };
    col = col.push(section(
        c,
        "Managed processes",
        Some(small(c, format!("{} running", ports.jobs.iter().filter(|j| j.running()).count()))),
        jobs_body,
    ));

    // ----- Cloudflare quick tunnels -----
    let tunnel_row = row![
        container(input_submit(
            c,
            "Local port (for example 8000)",
            &ui.tunnel_port,
            |v| Message::Ports(PortsMsg::TunnelPortChanged(v)),
            Some(Message::Ports(PortsMsg::TunnelPortStart)),
        ))
        .width(Length::Fixed(220.0)),
        btn(
            c,
            "Start quick tunnel",
            cloudflared_ready.then_some(Message::Ports(PortsMsg::TunnelPortStart)),
            ButtonKind::Primary,
        ),
        small(c, "Public https://*.trycloudflare.com URL for a local port. No Cloudflare account is needed."),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let tunnels_body: El<'_> = if ports.tunnels.is_empty() {
        Column::new()
            .spacing(10)
            .width(Length::Fill)
            .push(tunnel_row)
            .push(empty(
                c,
                "globe",
                "No tunnels yet",
                "Enter a port above, or press Share on an open port, to expose it through a temporary Cloudflare quick tunnel.",
            ))
            .into()
    } else {
        let mut tunnels = Column::new().spacing(10).width(Length::Fill).push(tunnel_row);
        for t in ports.tunnels.iter().rev() {
            tunnels = tunnels.push(tunnel_card(c, t, ui.expanded_tunnel == Some(t.id), reveal));
        }
        tunnels.into()
    };
    col = col.push(section(
        c,
        "Cloudflare tunnels",
        Some(small(c, format!("{} active", ports.tunnels.iter().filter(|t| matches!(t.state(), TunnelState::Running)).count()))),
        tunnels_body,
    ));

    // ----- cloudflared configuration -----
    let status_line: El<'_> = match &ports.cloudflared {
        Some(path) => row![
            icons::icon("check", 14.0, c.success),
            small(c, "cloudflared found:"),
            mono(c, path.clone(), 12.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
        None => row![
            icons::icon("alert", 14.0, c.warning),
            small(
                c,
                "cloudflared was not found on PATH or in the default install folders. Install it with `winget install Cloudflare.cloudflared` or enter the full path to cloudflared.exe below."
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
    };
    let config_row = row![
        container(input_submit(
            c,
            "Custom cloudflared.exe path (leave empty to use PATH)",
            &ui.cloudflared_input,
            |v| Message::Ports(PortsMsg::CloudflaredPathChanged(v)),
            Some(Message::Ports(PortsMsg::SaveCloudflaredPath)),
        ))
        .width(Length::Fill),
        btn(c, "Save", Some(Message::Ports(PortsMsg::SaveCloudflaredPath)), ButtonKind::Secondary),
        btn(c, "Detect again", Some(Message::Ports(PortsMsg::RefreshCloudflared)), ButtonKind::Ghost),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .width(Length::Fill);
    col = col.push(section(
        c,
        "cloudflared",
        None,
        Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(status_line)
            .push(config_row)
            .push(small(
                c,
                "Tunnels run `cloudflared tunnel --no-autoupdate --url http://127.0.0.1:<port>`. The URL appears here when Cloudflare assigns it.",
            ))
            .into(),
    ));

    // `page` already puts its content inside a vertical scrollable, so the body must keep
    // free height here (a fill-height child inside the scrollable makes iced panic).
    page(
        c,
        "Ports & tunnels",
        Some("Open ports, quick dev commands and cloudflared tunnels for your project"),
        actions,
        col.into(),
    )
}

fn port_kind_badge<'a>(c: &Colors, kind: PortKind) -> El<'a> {
    match kind {
        PortKind::Developer => badge(c, "Dev", BadgeKind::Accent),
        PortKind::Application => badge(c, "App", BadgeKind::Neutral),
        PortKind::System => badge(c, "System", BadgeKind::Neutral),
    }
}

fn job_status_badge<'a>(c: &Colors, j: &PortJob) -> El<'a> {
    if j.error.is_some() {
        badge(c, "Failed", BadgeKind::Danger)
    } else if j.running() {
        badge(c, "Running", BadgeKind::Success)
    } else if j.stopped {
        badge(c, "Stopped", BadgeKind::Neutral)
    } else {
        match j.exited {
            Some(Some(0)) | Some(None) => badge(c, "Exited", BadgeKind::Neutral),
            Some(Some(_)) => badge(c, "Exited with error", BadgeKind::Warning),
            None => badge(c, "Starting", BadgeKind::Info),
        }
    }
}

fn tunnel_url_row<'a>(c: &Colors, url: String) -> El<'a> {
    row![
        text(url.clone()).size(12.5).color(c.accent).font(MONO),
        btn_sm(
            c,
            "Copy",
            Some(Message::Command(CommandId::CopyText("Tunnel URL".into(), url.clone()))),
            ButtonKind::Link,
        ),
        btn_sm(c, "Open", Some(Message::OpenUrl(url)), ButtonKind::Link),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

fn output_box<'a>(c: &Colors, label: &str, text_value: String, reveal: f32) -> El<'a> {
    let cc = *c;
    let shown = if text_value.trim().is_empty() {
        "(no output yet)".to_string()
    } else {
        let mut t = text_value.clone();
        if t.len() > 28_000 {
            let mut cut = 28_000;
            while !t.is_char_boundary(cut) {
                cut -= 1;
            }
            let skipped = t.len() - cut;
            t = format!("… {skipped} earlier bytes not shown\n{}", &t[cut..]);
        }
        t
    };
    let copy = btn_sm(
        c,
        "Copy",
        Some(Message::Command(CommandId::CopyText(format!("{label} output"), text_value))),
        ButtonKind::Link,
    );
    let header = row![small(c, "Output"), hfill(), copy]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill);
    let body = iced::widget::scrollable(
        container(text(shown).size(12.0).color(c.text).font(MONO)).padding(10).width(Length::Fill),
    )
    .height(Length::Fixed(190.0))
    .style(move |_t, _s| style::scrollable_style(&cc));
    let panel: El<'a> = container(Column::new().spacing(4).width(Length::Fill).push(header).push(body))
        .padding(8)
        .width(Length::Fill)
        .style(move |_t| iced::widget::container::Style {
            background: Some(iced::Background::Color(cc.input_bg)),
            border: iced::Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..iced::widget::container::Style::default()
        })
        .into();
    // Gentle fade-in: a veil in the card colour lifts off the panel right after it expands.
    if reveal >= 0.999 {
        return panel;
    }
    let veil = container(Space::new(Length::Fill, Length::Fill)).style(move |_t| iced::widget::container::Style {
        background: Some(iced::Background::Color(Color { a: (1.0 - reveal) * 0.9, ..cc.surface })),
        border: iced::Border { color: Color::TRANSPARENT, width: 0.0, radius: 7.0.into() },
        ..iced::widget::container::Style::default()
    });
    stack(vec![panel, veil.into()]).into()
}

fn job_card<'a>(c: &Colors, j: &PortJob, expanded: bool, reveal: f32) -> El<'a> {
    let id = j.id;
    let running = j.running();
    let mut head = Row::new()
        .spacing(9)
        .align_y(Alignment::Center)
        .push(icons::icon(if running { "play" } else { "stop" }, 15.0, if running { c.accent } else { c.text_muted }))
        .push(
            Column::new()
                .spacing(2)
                .width(Length::Fill)
                .push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(text(j.name.clone()).size(13.0).color(c.text).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT }))
                        .push(job_status_badge(c, j))
                        .push_maybe(j.port.map(|p| badge(c, format!(":{p}"), BadgeKind::Accent)))
                        .push_maybe(j.error.as_ref().map(|e| text(e.clone()).size(12.0).color(c.danger))),
                )
                .push(mono(c, j.command.clone(), 12.0))
                .push(small(c, format!("{}", j.cwd.display()))),
        )
        .push(btn_sm(
            c,
            if expanded { "Hide output" } else { "Output" },
            Some(Message::Ports(PortsMsg::ToggleJob(id))),
            ButtonKind::Ghost,
        ));
    if running {
        head = head.push(btn_sm(c, "Stop", Some(Message::Ports(PortsMsg::StopJob(id))), ButtonKind::Danger));
    } else {
        head = head.push(btn_sm(c, "Remove", Some(Message::Ports(PortsMsg::RemoveJob(id))), ButtonKind::Ghost));
    }
    let mut body = Column::new().spacing(8).width(Length::Fill).push(head);
    if expanded {
        body = body.push(output_box(c, &j.name, j.output(), reveal));
    }
    card_pad(c, body)
}

fn tunnel_badge<'a>(c: &Colors, state: &TunnelState) -> El<'a> {
    match state {
        TunnelState::Starting => badge(c, "Starting", BadgeKind::Info),
        TunnelState::Running => badge(c, "Running", BadgeKind::Success),
        TunnelState::Stopped => badge(c, "Stopped", BadgeKind::Neutral),
        TunnelState::Failed(_) => badge(c, "Failed", BadgeKind::Danger),
    }
}

fn tunnel_card<'a>(c: &Colors, t: &CloudflareTunnel, expanded: bool, reveal: f32) -> El<'a> {
    let id = t.id;
    let state = t.state();
    let active = matches!(state, TunnelState::Starting | TunnelState::Running);
    let mut head = Row::new()
        .spacing(9)
        .align_y(Alignment::Center)
        .push(icons::icon("globe", 15.0, if active { c.accent } else { c.text_muted }))
        .push(
            Column::new()
                .spacing(3)
                .width(Length::Fill)
                .push(
                    Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(text(format!("Port :{}", t.port)).size(13.0).color(c.text).font(iced::Font { weight: iced::font::Weight::Semibold, ..iced::Font::DEFAULT }))
                        .push(tunnel_badge(c, &state))
                        .push_maybe(t.job_id.map(|jid| small(c, format!("from process #{jid}")))),
                )
                .push_maybe(t.url_text().map(|url| tunnel_url_row(c, url)))
                .push_maybe(match &state {
                    TunnelState::Starting => Some(small(c, "Waiting for Cloudflare to assign a public URL…")),
                    TunnelState::Failed(e) => Some(text(e.clone()).size(12.0).color(c.danger).into()),
                    _ => None,
                }),
        )
        .push(btn_sm(
            c,
            if expanded { "Hide log" } else { "Log" },
            Some(Message::Ports(PortsMsg::ToggleTunnel(id))),
            ButtonKind::Ghost,
        ));
    if active {
        head = head.push(btn_sm(c, "Stop", Some(Message::Ports(PortsMsg::StopTunnel(id))), ButtonKind::Danger));
    } else {
        head = head.push(btn_sm(c, "Remove", Some(Message::Ports(PortsMsg::RemoveTunnel(id))), ButtonKind::Ghost));
    }
    let mut body = Column::new().spacing(8).width(Length::Fill).push(head);
    if expanded {
        body = body.push(output_box(c, &format!("Tunnel :{}", t.port), t.output_text(), reveal));
    }
    card_pad(c, body)
}

