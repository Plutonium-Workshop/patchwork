//! Cloudflare manager screen: account setup, domains & DNS, Workers, Pages, Tunnels,
//! analytics and token/account management. Uses the official Cloudflare API through the
//! update handlers and never displays saved tokens.

use crate::app::App;
use crate::cloudflare::{
    permission_guidance, proxiable_type, ttl_label, AnalyticsPoint, CloudflareAccount, CloudflareZone, DnsRecord,
    PagesDeployment, PagesProject, WorkerScript, SUPPORTED_DNS_TYPES,
};
use crate::db::CloudflareCredentialRow;
use crate::message::Message;
use crate::state::{
    CloudflareMsg, CloudflareState, CloudflareTab, CommandId, DnsExportForm, DnsForm, DnsImportForm, Load,
};
use crate::theme::Colors;
use crate::ui::common::{self, *};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::util;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Font, Length};

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };
const BOLD: Font = Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT };

const TTL_OPTIONS: &[(&str, &str)] = &[
    ("Auto", "1"),
    ("2 minutes", "120"),
    ("5 minutes", "300"),
    ("10 minutes", "600"),
    ("15 minutes", "900"),
    ("30 minutes", "1800"),
    ("1 hour", "3600"),
    ("2 hours", "7200"),
    ("5 hours", "18000"),
    ("12 hours", "43200"),
    ("1 day", "86400"),
];

fn cmsg(msg: CloudflareMsg) -> Message {
    Message::Cloudflare(msg)
}

fn short_id(id: &str) -> String {
    let clean = id.trim();
    if clean.chars().count() <= 10 {
        clean.to_string()
    } else {
        format!("{}…", clean.chars().take(8).collect::<String>())
    }
}

fn account_title(a: &CloudflareAccount) -> String {
    if a.name.trim().is_empty() {
        a.id.clone()
    } else {
        a.name.clone()
    }
}

fn iso_time(iso: &str) -> String {
    let s = iso.trim();
    if s.is_empty() {
        return "—".into();
    }
    match util::parse_iso(s) {
        Some(dt) => format!("{} ({})", util::format_timestamp_time(dt.timestamp()), util::relative_time_now(dt.timestamp())),
        None => s.to_string(),
    }
}

fn iso_opt_str(iso: &str) -> String {
    iso_time(iso)
}

fn time_opt(iso: Option<&str>) -> String {
    iso.filter(|s| !s.trim().is_empty()).map(iso_time).unwrap_or_else(|| "—".into())
}

fn ensure_url(url: &str) -> String {
    let t = url.trim();
    if t.starts_with("http://") || t.starts_with("https://") {
        t.to_string()
    } else {
        format!("https://{t}")
    }
}

fn ttl_text(ttl: u32) -> String {
    let label = ttl_label(ttl);
    if label == "Custom" {
        format!("{ttl}s")
    } else {
        label.to_string()
    }
}

fn cf_status_kind(status: &str) -> BadgeKind {
    let l = status.trim().to_ascii_lowercase();
    match l.as_str() {
        "active" | "healthy" | "deployed" | "success" | "succeeded" | "enabled" | "online" | "up" | "connected" | "verified" => BadgeKind::Success,
        "pending" | "provisioning" | "in_progress" | "building" | "queued" | "initializing" | "degraded" | "warning" | "moved" => BadgeKind::Warning,
        "error" | "failed" | "failure" | "down" | "inactive" | "deleted" | "disabled" | "canceled" | "cancelled" | "missing" | "deactivated" => BadgeKind::Danger,
        "paused" | "draft" | "idle" | "unknown" => BadgeKind::Purple,
        "" => BadgeKind::Neutral,
        other => state_kind(other),
    }
}

fn cf_badge<'a>(c: &Colors, status: &str) -> El<'a> {
    let label = if status.trim().is_empty() {
        "Unknown".to_string()
    } else {
        status.trim().replace('_', " ")
    };
    badge(c, label, cf_status_kind(status))
}

fn credential_status_label(status: &str) -> &'static str {
    match status.trim().to_ascii_lowercase().as_str() {
        "active" => "Active",
        "error" => "Error",
        "missing" => "Missing credential",
        "" => "Connected",
        _ => "Stored",
    }
}

fn day_label(date: &str) -> String {
    let s = date.trim();
    if s.chars().count() > 10 {
        s.chars().take(10).collect()
    } else {
        s.to_string()
    }
}

// ---------- Layout helpers ----------

fn field<'a>(c: &Colors, label: &str, control: El<'a>, hint: Option<&str>) -> El<'a> {
    let mut col = Column::new().spacing(4).width(Length::Fill).push(small(c, label));
    col = col.push(control);
    if let Some(h) = hint {
        col = col.push(small(c, h));
    }
    col.into()
}

fn notice<'a>(c: &Colors, kind: BadgeKind, message: impl Into<String>) -> El<'a> {
    let fg = badge_fg(c, kind);
    container(
        Row::new()
            .spacing(9)
            .align_y(Alignment::Start)
            .push(icons::icon("info", 15.0, fg))
            .push(text(message.into()).size(12.5).color(c.text).wrapping(Wrapping::Word)),
    )
    .padding(10)
    .width(Length::Fill)
    .style(move |_t| container::Style {
        background: Some(Background::Color(Color { a: 0.10, ..fg })),
        border: Border { color: Color { a: 0.35, ..fg }, width: 1.0, radius: 6.0.into() },
        ..container::Style::default()
    })
    .into()
}

fn row_box<'a>(c: &Colors, content: impl Into<El<'a>>) -> El<'a> {
    let cc = *c;
    container(content.into())
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn pane_card<'a>(c: &Colors, portion: u16, content: impl Into<El<'a>>) -> El<'a> {
    let cc = *c;
    container(content.into())
        .width(Length::FillPortion(portion))
        .padding(14)
        .style(move |_t| style::card_pad(&cc))
        .into()
}

fn selected_style(c: &Colors, active: bool) -> impl Fn(&iced::Theme, button::Status) -> iced::widget::button::Style + 'static {
    let cc = *c;
    move |t, s| {
        let mut st = style::button_style(&cc, ButtonKind::Subtle)(t, s);
        if active {
            st.background = Some(Background::Color(cc.accent_soft));
            st.border = Border { color: cc.accent, width: 1.0, radius: 12.0.into() };
        }
        st
    }
}

fn selectable_row<'a>(c: &Colors, active: bool, content: impl Into<El<'a>>, msg: Message) -> El<'a> {
    button(content.into())
        .width(Length::Fill)
        .padding([8, 10])
        .style(selected_style(c, active))
        .on_press(msg)
        .into()
}

/// Like `common::state`, but the retry button and lifetime follow the load.
fn cf_load<'a, T, F>(c: &Colors, load: &'a Load<T>, retry: Message, f: F) -> El<'a>
where
    F: FnOnce(&'a T) -> El<'a>,
{
    match load {
        Load::Ready(v) => f(v),
        Load::Failed(e) => error_box(c, e, Some(retry)),
        Load::Idle | Load::Loading => loading(c, "Loading…"),
    }
}

fn resource_stat_parts<T>(load: &Load<Vec<T>>, empty_note: &str) -> (String, String, bool) {
    match load {
        Load::Idle | Load::Loading => ("…".into(), "Loading…".into(), false),
        Load::Ready(v) if v.is_empty() => ("0".into(), empty_note.to_string(), false),
        Load::Ready(v) => (v.len().to_string(), "In this account".into(), false),
        Load::Failed(e) => ("—".into(), util::truncate(e, 110), true),
    }
}

fn stat_card<'a>(
    c: &Colors,
    title: &str,
    icon_name: &str,
    value: String,
    detail: String,
    is_error: bool,
    action_label: &str,
    action: Message,
) -> El<'a> {
    let cc = *c;
    container(
        Column::new()
            .spacing(7)
            .width(Length::Fill)
            .push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon(icon_name, 15.0, c.accent))
                    .push(text(title.to_string()).size(12.0).color(c.text_secondary).font(SEMI)),
            )
            .push(text(value).size(24.0).color(c.text).font(BOLD))
            .push(
                text(detail)
                    .size(11.5)
                    .color(if is_error { c.danger } else { c.text_muted })
                    .wrapping(Wrapping::Word),
            )
            .push(btn_sm(c, action_label, Some(action), ButtonKind::Ghost)),
    )
    .padding(14)
    .width(Length::FillPortion(1))
    .style(move |_t| style::card_pad(&cc))
    .into()
}

// =========================================================================
// Root view
// =========================================================================

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let cf = &app.cloudflare;

    let subtitle = match (&cf.credentials, cf.active_id) {
        (Load::Ready(rows), Some(id)) => match rows.iter().find(|r| r.id == id) {
            Some(conn) => {
                let acct = cf
                    .active_account
                    .as_ref()
                    .and_then(|aid| cf.accounts.ready().and_then(|list| list.iter().find(|a| &a.id == aid)))
                    .map(account_title);
                match acct {
                    Some(name) => format!("{} · {}", conn.label, name),
                    None => format!("{} · Cloudflare", conn.label),
                }
            }
            None => "Cloudflare account, DNS, Workers, Pages, Tunnels and analytics".into(),
        },
        _ => "Manage Cloudflare accounts, DNS, Workers, Pages, Tunnels and analytics".into(),
    };

    let actions = vec![icon_btn_tip(
        c,
        "refresh",
        "Refresh Cloudflare",
        Some(cmsg(CloudflareMsg::Refresh)),
        ButtonKind::Ghost,
    )];

    let mut body = Column::new().spacing(14).width(Length::Fill);
    match &cf.credentials {
        Load::Idle | Load::Loading => {
            body = body.push(loading(c, "Loading Cloudflare connections…"));
        }
        Load::Failed(e) => {
            body = body.push(error_box(c, e, Some(cmsg(CloudflareMsg::Refresh))));
        }
        Load::Ready(rows) if rows.is_empty() => {
            body = body.push(setup_panel(app));
        }
        Load::Ready(rows) => {
            if cf.tab != CloudflareTab::Accounts {
                body = body.push(connection_bar(app, rows));
            }
            body = body.push(tab_strip(app));
            if let Some(err) = &cf.action_error {
                body = body.push(error_box(c, err, Some(cmsg(CloudflareMsg::Refresh))));
            }
            let content: El<'_> = if cf.tab == CloudflareTab::Accounts {
                accounts_body(app)
            } else if cf.client.is_none() {
                if cf.loading_connection || cf.accounts.is_loading() {
                    loading(c, "Unlocking stored credential and loading Cloudflare accounts…")
                } else if let Load::Failed(e) = &cf.accounts {
                    Column::new()
                        .spacing(10)
                        .width(Length::Fill)
                        .push(error_box(c, e, Some(cmsg(CloudflareMsg::Refresh))))
                        .push(
                            Row::new()
                                .push(hfill())
                                .push(btn(
                                    c,
                                    "Manage accounts & tokens",
                                    Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Accounts))),
                                    ButtonKind::Secondary,
                                ))
                                .push(hfill()),
                        )
                        .into()
                } else if cf.active_id.is_some() {
                    loading(c, "Loading Cloudflare account…")
                } else {
                    Column::new()
                        .spacing(10)
                        .width(Length::Fill)
                        .push(empty(
                            c,
                            "cloud",
                            "No active Cloudflare connection",
                            "Select or connect an account to manage Cloudflare resources.",
                        ))
                        .push(
                            Row::new()
                                .push(hfill())
                                .push(btn(
                                    c,
                                    "Open accounts & tokens",
                                    Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Accounts))),
                                    ButtonKind::Primary,
                                ))
                                .push(hfill()),
                        )
                        .into()
                }
            } else {
                tab_body(app)
            };
            body = body.push(content);
        }
    }

    page(c, "Cloudflare", Some(&subtitle), actions, body.into())
}

// =========================================================================
// Header: connection bar, tabs, setup and accounts
// =========================================================================

fn connection_bar<'a>(app: &'a App, rows: &'a [CloudflareCredentialRow]) -> El<'a> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    let mut conn_row = Row::new().spacing(6).align_y(Alignment::Center).push(small(c, "Connection:"));
    for r in rows {
        let active = cf.active_id == Some(r.id);
        let disabled = cf.loading_connection || (active && cf.client.is_some());
        conn_row = conn_row.push(btn_sm(
            c,
            &r.label,
            if disabled {
                None
            } else {
                Some(cmsg(CloudflareMsg::SelectConnection(r.id)))
            },
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    let mut col = Column::new().spacing(8).width(Length::Fill).push(conn_row);
    if let Some(accounts) = cf.accounts.ready() {
        if accounts.len() == 1 {
            let a = &accounts[0];
            col = col.push(
                Row::new()
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .push(small(c, "Cloudflare account:"))
                    .push(text(account_title(a)).size(12.5).color(c.text).font(SEMI))
                    .push(small(c, format!("({})", short_id(&a.id)))),
            );
        } else if accounts.len() > 1 {
            let labels: Vec<String> = accounts.iter().map(account_title).collect();
            let mapping: Vec<(String, String)> = labels.iter().cloned().zip(accounts.iter().map(|a| a.id.clone())).collect();
            let selected = cf
                .active_account
                .as_ref()
                .and_then(|id| mapping.iter().find(|(_, aid)| aid == id).map(|(l, _)| l.clone()));
            let picker = pick(c, labels, selected, "Select Cloudflare account", move |label: String| {
                let id = mapping
                    .iter()
                    .find(|(l, _)| l == &label)
                    .map(|(_, id)| id.clone())
                    .unwrap_or_default();
                cmsg(CloudflareMsg::SelectAccount(id))
            });
            col = col.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(small(c, "Cloudflare account:"))
                    .push(container(picker).width(Length::Fixed(250.0))),
            );
        }
    }
    card_pad(c, col)
}

fn tab_strip<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let current = app.cloudflare.tab;
    let tabs = CloudflareTab::ALL;
    let mut col = Column::new().spacing(2).width(Length::Fill);
    let mut row = Row::new().spacing(2).align_y(Alignment::Center);
    let mut count = 0usize;
    for tab in tabs {
        if count == 4 {
            col = col.push(row);
            row = Row::new().spacing(2).align_y(Alignment::Center);
            count = 0;
        }
        let active = tab == current;
        let cc = *c;
        row = row.push(
            button(
                Row::new()
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .push(icons::icon(tab.icon(), 14.0, if active { c.accent } else { c.text_secondary }))
                    .push(
                        text(tab.label())
                            .size(12.5)
                            .color(if active { c.accent } else { c.text_secondary })
                            .font(SEMI),
                    ),
            )
            .padding([6, 11])
            .style(move |t, s| style::tab_style(&cc, active)(t, s))
            .on_press(cmsg(CloudflareMsg::SetTab(tab))),
        );
        count += 1;
    }
    if count > 0 {
        col = col.push(row);
    }
    col.into()
}

fn setup_panel<'a>(app: &'a App) -> El<'a> {
    Column::new()
        .spacing(14)
        .width(Length::Fill)
        .push(connect_card(
            app,
            "Connect a Cloudflare account",
            "Connect with a Cloudflare API token to manage domains, DNS records, Workers, Pages, Tunnels and analytics from Patchwork.",
        ))
        .push(guidance_panel(&app.colors))
        .into()
}

fn connect_card<'a>(app: &'a App, title: &str, description: &str) -> El<'a> {
    let c = &app.colors;
    let form = &app.cloudflare.connect;
    let token_empty = form.token.trim().is_empty();
    let button_label = if form.busy { "Connecting…" } else { "Connect account" };
    let mut col = Column::new()
        .spacing(10)
        .width(Length::Fill)
        .push(h3(c, title))
        .push(small(c, description))
        .push(field(
            c,
            "Connection label (optional)",
            input(c, "e.g. Personal Cloudflare", &form.label, |v| cmsg(CloudflareMsg::ConnectLabel(v))),
            None,
        ))
        .push(field(
            c,
            "API token",
            input_secret(c, "Cloudflare API token (masked)", &form.token, |v| cmsg(CloudflareMsg::ConnectToken(v))),
            Some("Paste a scoped API token. It is verified with Cloudflare, saved in Windows Credential Manager, and never shown again."),
        ));
    if let Some(err) = &form.error {
        col = col.push(error_box(c, err, None));
    }
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(btn_icon(
                c,
                "shield",
                Some(button_label),
                if form.busy || token_empty {
                    None
                } else {
                    Some(cmsg(CloudflareMsg::ConnectSubmit))
                },
                ButtonKind::Primary,
            ))
            .push(btn_sm(
                c,
                "Open Cloudflare API tokens",
                Some(Message::OpenUrl("https://dash.cloudflare.com/profile/api-tokens".into())),
                ButtonKind::Secondary,
            )),
    );
    card_pad(c, col)
}

fn guidance_panel<'a>(c: &Colors) -> El<'a> {
    let mut rows = Column::new().spacing(8).width(Length::Fill);
    for (scope, why) in permission_guidance() {
        rows = rows.push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Start)
                .push(icons::icon("shield", 14.0, c.accent))
                .push(
                    Column::new()
                        .spacing(1)
                        .width(Length::Fill)
                        .push(text(scope.to_string()).size(12.5).color(c.text).font(SEMI))
                        .push(small(c, why)),
                ),
        );
    }
    card_pad(
        c,
        Column::new()
            .spacing(10)
            .width(Length::Fill)
            .push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon("key", 16.0, c.accent))
                    .push(h3(c, "API token permissions")),
            )
            .push(small(
                c,
                "Create a custom API token with only the permissions you need. Patchwork uses official Cloudflare API endpoints and never asks for your Global API Key or account password.",
            ))
            .push(rows)
            .push(notice(
                c,
                BadgeKind::Info,
                "Security: tokens are sent only to api.cloudflare.com over HTTPS and stored in Windows Credential Manager. Patchwork never writes tokens to repositories, logs, error messages or diagnostics, and never shows a saved token again.",
            )),
    )
}

fn accounts_body<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    match &cf.credentials {
        Load::Ready(rows) => {
            if rows.is_empty() {
                return setup_panel(app);
            }
            let mut list = Column::new().spacing(8).width(Length::Fill);
            for row in rows {
                let active = cf.active_id == Some(row.id);
                let mut head = Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon("cloud", 16.0, if active { c.accent } else { c.text_secondary }))
                    .push(h3(c, row.label.clone()));
                if active {
                    head = head.push(badge(c, "Active", BadgeKind::Accent));
                }
                let status_text = if row.status.trim().is_empty() { "connected" } else { row.status.as_str() };
                head = head.push(badge(c, credential_status_label(&row.status), cf_status_kind(status_text)));
                head = head.push(hfill());
                if !active {
                    head = head.push(btn_sm(
                        c,
                        "Switch",
                        if cf.loading_connection {
                            None
                        } else {
                            Some(cmsg(CloudflareMsg::SelectConnection(row.id)))
                        },
                        ButtonKind::Secondary,
                    ));
                }
                head = head.push(btn_sm(
                    c,
                    "Disconnect",
                    Some(cmsg(CloudflareMsg::Disconnect(row.id))),
                    ButtonKind::Danger,
                ));
                let mut details = Column::new().spacing(3).width(Length::Fill).push(head);
                if !row.account_label.trim().is_empty() {
                    details = details.push(small(c, format!("Cloudflare accounts: {}", row.account_label)));
                }
                let checked = if row.last_checked_at > 0 {
                    util::format_timestamp_time(row.last_checked_at)
                } else {
                    "never".into()
                };
                details = details.push(small(
                    c,
                    format!("Added {} · Last checked {}", util::format_timestamp_time(row.added_at), checked),
                ));
                list = list.push(row_box(c, details));
            }
            Column::new()
                .spacing(14)
                .width(Length::Fill)
                .push(card_pad(
                    c,
                    Column::new()
                        .spacing(10)
                        .width(Length::Fill)
                        .push(h3(c, format!("Connected Cloudflare accounts ({})", rows.len())))
                        .push(small(
                            c,
                            "Switch between stored connections or disconnect one. Tokens stay in Windows Credential Manager and are never shown again.",
                        ))
                        .push(list),
                ))
                .push(connect_card(
                    app,
                    "Connect another Cloudflare account",
                    "Add a separate API token, for example for another Cloudflare login or a read-only token scoped to specific domains.",
                ))
                .push(guidance_panel(c))
                .into()
        }
        Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::Refresh))),
        Load::Idle | Load::Loading => loading(c, "Loading Cloudflare connections…"),
    }
}

fn account_gate<'a>(app: &'a App) -> Option<El<'a>> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    match &cf.accounts {
        Load::Idle | Load::Loading => Some(loading(c, "Loading Cloudflare accounts…")),
        Load::Failed(e) => Some(error_box(c, e, Some(cmsg(CloudflareMsg::Refresh)))),
        Load::Ready(list) if list.is_empty() => Some(empty(
            c,
            "cloud",
            "No Cloudflare accounts available",
            "Cloudflare returned no accounts for this token. Ensure it has Account Settings: Read and access to at least one account, then reconnect with a least-privilege token.",
        )),
        Load::Ready(_) => {
            if cf.active_account.as_deref().map(|s| s.trim().is_empty()).unwrap_or(true) {
                Some(loading(c, "Selecting Cloudflare account…"))
            } else {
                None
            }
        }
    }
}

fn tab_body<'a>(app: &'a App) -> El<'a> {
    match app.cloudflare.tab {
        CloudflareTab::Overview => overview_tab(app),
        CloudflareTab::Accounts => accounts_body(app),
        tab => {
            if let Some(gate) = account_gate(app) {
                return gate;
            }
            match tab {
                CloudflareTab::Dns => dns_tab(app),
                CloudflareTab::Workers => workers_tab(app),
                CloudflareTab::Pages => pages_tab(app),
                CloudflareTab::Tunnels => tunnels_tab(app),
                CloudflareTab::Analytics => analytics_tab(app),
                CloudflareTab::Overview => overview_tab(app),
                CloudflareTab::Accounts => accounts_body(app),
            }
        }
    }
}

// =========================================================================
// Overview
// =========================================================================

fn overview_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    match &cf.accounts {
        Load::Idle | Load::Loading => loading(c, "Loading Cloudflare accounts…"),
        Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::Refresh))),
        Load::Ready(accounts) => {
            if accounts.is_empty() {
                return Column::new()
                    .spacing(12)
                    .width(Length::Fill)
                    .push(empty(
                        c,
                        "cloud",
                        "No Cloudflare accounts available",
                        "Cloudflare returned no accounts for this token. Ensure it has Account Settings: Read and access to at least one account, then reconnect from Accounts & tokens.",
                    ))
                    .push(
                        Row::new()
                            .push(hfill())
                            .push(btn(
                                c,
                                "Accounts & tokens",
                                Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Accounts))),
                                ButtonKind::Secondary,
                            ))
                            .push(hfill()),
                    )
                    .into();
            }
            let active = cf
                .active_account
                .as_ref()
                .and_then(|id| accounts.iter().find(|a| &a.id == id))
                .or_else(|| accounts.first());
            let mut col = Column::new().spacing(12).width(Length::Fill);
            if let Some(acct) = active {
                let conn_label = cf
                    .active_id
                    .and_then(|id| cf.credentials.ready().and_then(|rows| rows.iter().find(|r| r.id == id)))
                    .map(|r| r.label.clone())
                    .unwrap_or_else(|| "Cloudflare".into());
                let kind = acct.kind.clone().filter(|k| !k.trim().is_empty()).unwrap_or_else(|| "Cloudflare".into());
                col = col.push(card_pad(
                    c,
                    Row::new()
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .push(icons::icon("cloud", 28.0, c.accent))
                        .push(
                            Column::new()
                                .spacing(2)
                                .push(h3(c, account_title(acct)))
                                .push(small(c, format!("Account ID {} · {} account", acct.id, kind))),
                        )
                        .push(hfill())
                        .push(badge(c, "Verified", BadgeKind::Success)),
                ));
                let refreshed = cf
                    .last_refreshed
                    .map(util::format_timestamp_time)
                    .unwrap_or_else(|| "—".into());
                col = col.push(card_pad(
                    c,
                    Row::new()
                        .spacing(26)
                        .align_y(Alignment::Start)
                        .push(kv(c, "Connection", conn_label))
                        .push(kv(c, "Token access", format!("{} Cloudflare account(s)", accounts.len())))
                        .push(kv(c, "Last refreshed", refreshed)),
                ));
                let (zv, zd, ze) = resource_stat_parts(&cf.zones, "No domains found");
                let (wv, wd, we) = resource_stat_parts(&cf.workers, "No Workers deployed");
                let (pv, pd, pe) = resource_stat_parts(&cf.pages_projects, "No Pages projects");
                let (tv, td, te) = resource_stat_parts(&cf.tunnels, "No tunnels found");
                col = col.push(
                    Row::new()
                        .spacing(10)
                        .width(Length::Fill)
                        .push(stat_card(c, "Domains", "globe", zv, zd, ze, "Open DNS", cmsg(CloudflareMsg::SetTab(CloudflareTab::Dns))))
                        .push(stat_card(c, "Workers", "zap", wv, wd, we, "Open Workers", cmsg(CloudflareMsg::SetTab(CloudflareTab::Workers))))
                        .push(stat_card(c, "Pages", "file", pv, pd, pe, "Open Pages", cmsg(CloudflareMsg::SetTab(CloudflareTab::Pages))))
                        .push(stat_card(c, "Tunnels", "link", tv, td, te, "Open Tunnels", cmsg(CloudflareMsg::SetTab(CloudflareTab::Tunnels)))),
                );
                let zones_el: El<'_> = match &cf.zones {
                    Load::Idle | Load::Loading => loading(c, "Loading domains…"),
                    Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::Refresh))),
                    Load::Ready(zones) => {
                        if zones.is_empty() {
                            empty(
                                c,
                                "globe",
                                "No domains found",
                                "No zones are available in this Cloudflare account. The token may lack Zone: Read permission or the account has no domains.",
                            )
                        } else {
                            let mut list = Column::new().spacing(6).width(Length::Fill);
                            for z in zones.iter().take(6) {
                                let ns = if z.name_servers.is_empty() {
                                    String::new()
                                } else {
                                    format!("NS {}", util::truncate(&z.name_servers.join(", "), 44))
                                };
                                list = list.push(row_box(
                                    c,
                                    Row::new()
                                        .spacing(8)
                                        .align_y(Alignment::Center)
                                        .push(icons::icon("globe", 14.0, c.text_secondary))
                                        .push(text(z.name.clone()).size(13.0).color(c.text).font(SEMI))
                                        .push(cf_badge(c, &z.status))
                                        .push(hfill())
                                        .push(small(c, ns)),
                                ));
                            }
                            if zones.len() > 6 {
                                Column::new()
                                    .spacing(6)
                                    .width(Length::Fill)
                                    .push(list)
                                    .push(small(c, format!("Showing 6 of {} domains.", zones.len())))
                                    .into()
                            } else {
                                list.into()
                            }
                        }
                    }
                };
                col = col.push(section(
                    c,
                    "Domains",
                    Some(btn_sm(
                        c,
                        "View domains",
                        Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Dns))),
                        ButtonKind::Secondary,
                    )),
                    zones_el,
                ));
                col = col.push(notice(
                    c,
                    BadgeKind::Info,
                    "Missing data usually means the token lacks a permission. Open Accounts & tokens to review the least-privilege token checklist.",
                ));
            }
            col.into()
        }
    }
}

// =========================================================================
// Domains & DNS
// =========================================================================

fn dns_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    let mut zones_col = Column::new()
        .spacing(10)
        .width(Length::Fill)
        .push(h3(c, "Domains"))
        .push(input(c, "Search domains…", &cf.zone_query, |v| cmsg(CloudflareMsg::ZoneQuery(v))));
    let zones_content: El<'_> = match &cf.zones {
        Load::Idle | Load::Loading => loading(c, "Loading domains…"),
        Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Dns)))),
        Load::Ready(zones) => {
            let q = cf.zone_query.trim().to_ascii_lowercase();
            let filtered: Vec<&CloudflareZone> = zones
                .iter()
                .filter(|z| {
                    q.is_empty()
                        || z.name.to_ascii_lowercase().contains(&q)
                        || z.status.to_ascii_lowercase().contains(&q)
                        || z.account_name.to_ascii_lowercase().contains(&q)
                })
                .collect();
            if zones.is_empty() {
                empty(
                    c,
                    "globe",
                    "No domains available",
                    "No zones are available for this Cloudflare account. Check that the token has Zone: Read permission.",
                )
            } else if filtered.is_empty() {
                small(c, "No domains match your search.")
            } else {
                let mut list = Column::new().spacing(4).width(Length::Fill);
                for z in filtered {
                    let active = cf.selected_zone.as_deref() == Some(z.id.as_str());
                    let ns = if z.name_servers.is_empty() {
                        format!("Zone ID {}", short_id(&z.id))
                    } else {
                        format!("NS {}", util::truncate(&z.name_servers.join(", "), 46))
                    };
                    let content = Column::new()
                        .spacing(3)
                        .width(Length::Fill)
                        .push(
                            Row::new()
                                .spacing(6)
                                .align_y(Alignment::Center)
                                .push(text(z.name.clone()).size(12.5).color(c.text).font(SEMI))
                                .push(hfill())
                                .push(cf_badge(c, &z.status)),
                        )
                        .push(small(c, ns));
                    list = list.push(selectable_row(c, active, content, cmsg(CloudflareMsg::SelectZone(z.id.clone()))));
                }
                list.into()
            }
        }
    };
    zones_col = zones_col.push(zones_content);
    let left = pane_card(c, 4, zones_col);
    let right: El<'_> = match &cf.zones {
        Load::Ready(zones) => {
            if zones.is_empty() {
                pane_card(c, 7, empty(c, "globe", "No domains", "Add a domain to Cloudflare or use a token with Zone: Read access."))
            } else if let Some(zone) = cf.selected_zone.as_ref().and_then(|id| zones.iter().find(|z| &z.id == id)) {
                dns_zone_detail(c, cf, zone)
            } else {
                pane_card(c, 7, small(c, "Select a domain on the left to view and manage its DNS records."))
            }
        }
        _ => pane_card(c, 7, small(c, "Select a domain on the left to view and manage its DNS records.")),
    };
    Row::new()
        .spacing(12)
        .width(Length::Fill)
        .align_y(Alignment::Start)
        .push(left)
        .push(right)
        .into()
}

fn dns_zone_detail<'a>(c: &'a Colors, cf: &'a CloudflareState, zone: &'a CloudflareZone) -> El<'a> {
    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("globe", 16.0, c.accent))
        .push(h3(c, zone.name.clone()))
        .push(cf_badge(c, &zone.status));
    if zone.paused {
        head = head.push(badge(c, "Paused", BadgeKind::Warning));
    }
    head = head.push(hfill()).push(btn_sm(
        c,
        "Refresh DNS",
        Some(cmsg(CloudflareMsg::SelectZone(zone.id.clone()))),
        ButtonKind::Ghost,
    ));
    let mut zinfo = Column::new().spacing(4).width(Length::Fill).push(head);
    if !zone.name_servers.is_empty() {
        zinfo = zinfo.push(small(c, format!("Nameservers: {}", util::truncate(&zone.name_servers.join(", "), 110))));
    }
    zinfo = zinfo.push(small(
        c,
        format!(
            "Zone ID {} · {}",
            zone.id,
            if zone.kind.trim().is_empty() { "domain" } else { zone.kind.as_str() }
        ),
    ));

    let mut body = Column::new().spacing(10).width(Length::Fill);
    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(h3(c, "DNS records"));
    if let Load::Ready(records) = &cf.dns_records {
        top = top.push(small(c, format!("{} total", records.len())));
    }
    top = top.push(hfill())
        .push(btn_sm(
            c,
            "Import",
            if cf.dns_form.busy || cf.dns_records.is_loading() || cf.dns_import.busy {
                None
            } else {
                Some(cmsg(CloudflareMsg::DnsImportOpen))
            },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Export",
            if cf.dns_form.busy || cf.dns_records.is_loading() || cf.dns_export.busy {
                None
            } else {
                Some(cmsg(CloudflareMsg::DnsExportOpen))
            },
            ButtonKind::Secondary,
        ))
        .push(btn_icon(
            c,
            "plus",
            Some("New record"),
            if cf.dns_form.busy || cf.dns_records.is_loading() {
                None
            } else {
                Some(cmsg(CloudflareMsg::DnsNew))
            },
            ButtonKind::Primary,
        ));
    body = body.push(top);

    let mut type_opts: Vec<String> = vec!["All".into()];
    for t in SUPPORTED_DNS_TYPES {
        type_opts.push((*t).to_string());
    }
    let type_picker = pick(c, type_opts, Some(cf.dns_type.clone()), "Record type", |v: String| {
        cmsg(CloudflareMsg::DnsTypeFilter(v))
    });
    body = body.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(container(input(
                c,
                "Search records by name, content or type…",
                &cf.dns_query,
                |v| cmsg(CloudflareMsg::DnsQuery(v)),
            )).width(Length::FillPortion(3)))
            .push(container(type_picker).width(Length::FillPortion(1))),
    );
    if matches!(cf.dns_records, Load::Ready(_)) {
        body = body.push(dns_selection_bar(c, cf));
    }
    if cf.dns_export.open {
        body = body.push(dns_export_panel(c, &cf.dns_export, &zone.name));
    }
    if cf.dns_import.open {
        body = body.push(dns_import_panel(c, &cf.dns_import, &zone.name));
    }
    if cf.dns_form.open {
        body = body.push(dns_form(c, &cf.dns_form, &zone.name));
    }

    let records_el: El<'_> = match &cf.dns_records {
        Load::Idle | Load::Loading => loading(c, "Loading DNS records…"),
        Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::SelectZone(zone.id.clone())))),
        Load::Ready(records) => {
            let q = cf.dns_query.trim().to_ascii_lowercase();
            let tf = cf.dns_type.as_str();
            let filtered: Vec<&DnsRecord> = records
                .iter()
                .filter(|r| {
                    let type_ok = tf.is_empty() || tf.eq_ignore_ascii_case("all") || r.rtype.eq_ignore_ascii_case(tf);
                    let search_ok = q.is_empty()
                        || r.name.to_ascii_lowercase().contains(&q)
                        || r.content.to_ascii_lowercase().contains(&q)
                        || r.rtype.to_ascii_lowercase().contains(&q)
                        || r.comment.as_deref().unwrap_or("").to_ascii_lowercase().contains(&q);
                    type_ok && search_ok
                })
                .collect();
            if records.is_empty() {
                empty(
                    c,
                    "globe",
                    "No DNS records yet",
                    "Create an A, AAAA, CNAME, MX, TXT or other record to route traffic for this domain.",
                )
            } else if filtered.is_empty() {
                small(c, "No DNS records match your search and type filter.")
            } else {
                let mut list = Column::new().spacing(6).width(Length::Fill);
                for record in filtered {
                    list = list.push(dns_record_row(c, cf, record));
                }
                list.into()
            }
        }
    };
    body = body.push(records_el);

    let mut col = Column::new().spacing(12).width(Length::Fill);
    col = col.push(card_pad(c, zinfo));
    col = col.push(card_pad(c, body));
    col.into()
}

fn dns_selection_bar<'a>(c: &'a Colors, cf: &'a CloudflareState) -> El<'a> {
    let q = cf.dns_query.trim().to_ascii_lowercase();
    let tf = cf.dns_type.as_str();
    let visible: Vec<&DnsRecord> = cf
        .dns_records
        .ready()
        .map(|records| {
            records
                .iter()
                .filter(|r| {
                    let type_ok = tf.is_empty() || tf.eq_ignore_ascii_case("all") || r.rtype.eq_ignore_ascii_case(tf);
                    let search_ok = q.is_empty()
                        || r.name.to_ascii_lowercase().contains(&q)
                        || r.content.to_ascii_lowercase().contains(&q)
                        || r.rtype.to_ascii_lowercase().contains(&q)
                        || r.comment.as_deref().unwrap_or("").to_ascii_lowercase().contains(&q);
                    type_ok && search_ok
                })
                .collect()
        })
        .unwrap_or_default();
    if visible.is_empty() {
        return Space::new(Length::Shrink, Length::Shrink).into();
    }
    let selected = visible.iter().filter(|r| cf.dns_selected.contains(&r.id)).count();
    let all_selected = selected == visible.len();
    let busy = cf.busy || cf.dns_form.busy || cf.dns_import.busy || cf.dns_records.is_loading();
    let mut bar = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(common::check(
            c,
            &format!("Select all shown ({})", visible.len()),
            all_selected,
            |v| cmsg(CloudflareMsg::DnsSelectAll(v)),
        ));
    if selected > 0 {
        bar = bar.push(badge(c, format!("{selected} selected"), BadgeKind::Accent));
    }
    bar = bar
        .push(hfill())
        .push(btn_sm(
            c,
            "Proxy on",
            if busy || selected == 0 { None } else { Some(cmsg(CloudflareMsg::DnsBulkProxy(true))) },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            "Proxy off",
            if busy || selected == 0 { None } else { Some(cmsg(CloudflareMsg::DnsBulkProxy(false))) },
            ButtonKind::Secondary,
        ))
        .push(btn_sm(
            c,
            &format!("Delete selected{}", if selected > 0 { format!(" ({selected})") } else { String::new() }),
            if busy || selected == 0 { None } else { Some(cmsg(CloudflareMsg::DnsBulkDelete)) },
            ButtonKind::Danger,
        ));
    container(bar)
        .width(Length::Fill)
        .padding([6, 8])
        .style(move |_t| {
            let cc = *c;
            style::elevated(&cc)
        })
        .into()
}

fn dns_export_panel<'a>(c: &'a Colors, f: &'a DnsExportForm, zone_name: &str) -> El<'a> {
    let cc = *c;
    let mut col = Column::new()
        .spacing(8)
        .width(Length::Fill)
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("file", 14.0, c.accent))
                .push(h3(c, "Export DNS records"))
                .push(badge(c, zone_name.to_string(), BadgeKind::Neutral))
                .push(hfill())
                .push(btn_sm(c, "Close", Some(cmsg(CloudflareMsg::DnsExportClose)), ButtonKind::Ghost)),
        )
        .push(small(
            c,
            "BIND zone file data. Copy it or save it as a .txt / .zone file. Proxied records carry a \"; proxied\" comment so Patchwork can import them again.",
        ))
        .push(row_box(
            c,
            text(f.text.clone())
                .size(11.5)
                .color(c.text_secondary)
                .font(common::MONO)
                .wrapping(Wrapping::Word),
        ))
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(hfill())
                .push(btn_sm(
                    c,
                    "Copy",
                    Some(Message::Command(CommandId::CopyText(
                        "DNS zone export".into(),
                        f.text.clone(),
                    ))),
                    ButtonKind::Secondary,
                ))
                .push(btn_sm(
                    c,
                    if f.busy { "Saving…" } else { "Save to file…" },
                    if f.busy { None } else { Some(cmsg(CloudflareMsg::DnsExportSave)) },
                    ButtonKind::Primary,
                )),
        );
    if let Some(err) = &f.error {
        col = col.push(error_box(c, err, None));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn dns_import_panel<'a>(c: &'a Colors, f: &'a DnsImportForm, zone_name: &str) -> El<'a> {
    let cc = *c;
    let mut col = Column::new()
        .spacing(8)
        .width(Length::Fill)
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("upload", 14.0, c.accent))
                .push(h3(c, "Import DNS records"))
                .push(badge(c, zone_name.to_string(), BadgeKind::Neutral))
                .push(hfill())
                .push(btn_sm(
                    c,
                    "Close",
                    if f.busy { None } else { Some(cmsg(CloudflareMsg::DnsImportClose)) },
                    ButtonKind::Ghost,
                )),
        )
        .push(small(
            c,
            "Paste BIND zone data, CSV rows, or a JSON array of records, or choose a file. Records are validated before anything is created in Cloudflare.",
        ));
    if !f.source_name.trim().is_empty() {
        col = col.push(small(c, format!("Loaded from {}", f.source_name)));
    }
    col = col.push(common::textarea(
        c,
        "Paste BIND, CSV or JSON records here…",
        &f.editor,
        170.0,
        |action| cmsg(CloudflareMsg::DnsImportAction(action)),
    ));
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(btn_sm(
                c,
                "Choose file…",
                if f.busy { None } else { Some(cmsg(CloudflareMsg::DnsImportPickFile)) },
                ButtonKind::Secondary,
            ))
            .push(hfill())
            .push(btn_sm(
                c,
                if f.busy {
                    "Importing…".to_string()
                } else {
                    format!("Import {} record{}", f.preview.len(), if f.preview.len() == 1 { "" } else { "s" })
                }
                .as_str(),
                if f.busy || f.preview.is_empty() {
                    None
                } else {
                    Some(cmsg(CloudflareMsg::DnsImportSubmit))
                },
                ButtonKind::Primary,
            )),
    );
    if let Some(err) = &f.error {
        col = col.push(error_box(c, err, None));
    }
    for warning in f.warnings.iter().take(4) {
        col = col.push(notice(c, BadgeKind::Warning, warning.clone()));
    }
    if !f.preview.is_empty() {
        col = col.push(small(
            c,
            format!("Preview: {} valid record(s) ready to import{}. Import creates new records and does not change existing ones.", f.preview.len(), if f.preview.len() > 25 { "; showing the first 25" } else { "" }),
        ));
        let mut list = Column::new().spacing(4).width(Length::Fill);
        for record in f.preview.iter().take(25) {
            let mut line = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(badge(c, record.rtype.clone(), BadgeKind::Accent))
                .push(text(record.name.clone()).size(12.0).color(c.text).font(SEMI))
                .push(text(record.content.clone()).size(11.5).color(c.text_secondary).font(common::MONO).wrapping(Wrapping::Word))
                .push(hfill())
                .push(small(c, format!("TTL {}", if record.ttl == 1 { "Auto".to_string() } else { record.ttl.to_string() })));
            if record.proxied {
                line = line.push(badge(c, "Proxied", BadgeKind::Info));
            }
            list = list.push(line);
        }
        col = col.push(row_box(c, list));
    } else if f.error.is_none() && !f.text.trim().is_empty() {
        col = col.push(small(c, "No valid records were found."));
    }
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

fn dns_record_row<'a>(c: &'a Colors, cf: &'a CloudflareState, record: &'a DnsRecord) -> El<'a> {
    let busy_proxy = cf.busy || cf.dns_form.busy || cf.dns_records.is_loading();
    let selected = cf.dns_selected.contains(&record.id);
    let record_id = record.id.clone();
    let mut top = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(common::check(c, "", selected, move |_| cmsg(CloudflareMsg::DnsToggleSelect(record_id.clone()))))
        .push(badge(c, record.rtype.clone(), BadgeKind::Accent))
        .push(text(record.name.clone()).size(13.0).color(c.text).font(SEMI))
        .push(hfill());
    if record.proxiable {
        top = top.push(if record.proxied {
            badge(c, "Proxied", BadgeKind::Info)
        } else {
            badge(c, "DNS only", BadgeKind::Neutral)
        });
    }
    let mut meta = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(small(c, format!("TTL {}", ttl_text(record.ttl))));
    if let Some(p) = record.priority {
        meta = meta.push(small(c, format!("Priority {p}")));
    }
    if let Some(comment) = record.comment.as_deref().filter(|s| !s.trim().is_empty()) {
        meta = meta.push(small(c, format!("Note: {}", util::truncate(comment, 70))));
    }
    let mut actions = Row::new().spacing(6).align_y(Alignment::Center).push(hfill());
    if record.proxiable {
        actions = actions.push(btn_sm(
            c,
            if record.proxied { "DNS only" } else { "Proxy" },
            if busy_proxy {
                None
            } else {
                Some(cmsg(CloudflareMsg::ToggleDnsProxy { record: record.clone() }))
            },
            ButtonKind::Ghost,
        ));
    }
    actions = actions.push(btn_sm(
        c,
        "Edit",
        if cf.dns_form.busy {
            None
        } else {
            Some(cmsg(CloudflareMsg::DnsEdit(record.id.clone())))
        },
        ButtonKind::Secondary,
    ));
    actions = actions.push(btn_sm(
        c,
        "Delete",
        if cf.busy || cf.dns_form.busy {
            None
        } else {
            Some(cmsg(CloudflareMsg::DeleteDnsRecord(record.id.clone())))
        },
        ButtonKind::Danger,
    ));
    let content = text(record.content.clone())
        .size(12.0)
        .color(c.text_secondary)
        .font(common::MONO)
        .wrapping(Wrapping::Word);
    let col = Column::new()
        .spacing(5)
        .width(Length::Fill)
        .push(top)
        .push(content)
        .push(meta)
        .push(actions);
    row_box(c, col)
}

fn ttl_pick<'a>(c: &'a Colors, ttl: &str) -> El<'a> {
    let ttl_trim = ttl.trim();
    let mut labels: Vec<String> = TTL_OPTIONS.iter().map(|(l, _)| (*l).to_string()).collect();
    let mut selected = TTL_OPTIONS
        .iter()
        .find(|(_, v)| *v == ttl_trim)
        .map(|(l, _)| (*l).to_string());
    if selected.is_none() && !ttl_trim.is_empty() {
        let custom = format!("{ttl_trim} seconds (custom)");
        labels.push(custom.clone());
        selected = Some(custom);
    }
    pick(c, labels, selected, "TTL", |label: String| {
        let value = TTL_OPTIONS
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, v)| (*v).to_string())
            .unwrap_or_else(|| label.trim_end_matches(" seconds (custom)").to_string());
        cmsg(CloudflareMsg::DnsTtl(value))
    })
}

fn dns_form<'a>(c: &'a Colors, f: &'a DnsForm, zone_name: &str) -> El<'a> {
    let cc = *c;
    let editing = f.editing_id.is_some();
    let title = if editing { "Edit DNS record" } else { "New DNS record" };
    let rt = f.rtype.trim().to_ascii_uppercase();
    let proxiable = proxiable_type(&rt);
    let zone_display = if f.zone_name.trim().is_empty() { zone_name.to_string() } else { f.zone_name.clone() };
    let mut col = Column::new()
        .spacing(10)
        .width(Length::Fill)
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("edit", 14.0, c.accent))
                .push(h3(c, title))
                .push(badge(c, zone_display, BadgeKind::Neutral))
                .push(hfill())
                .push(btn_sm(
                    c,
                    "Close",
                    if f.busy { None } else { Some(cmsg(CloudflareMsg::DnsCancel)) },
                    ButtonKind::Ghost,
                )),
        );
    let rt_opts: Vec<String> = SUPPORTED_DNS_TYPES.iter().map(|s| s.to_string()).collect();
    let name_field = field(
        c,
        "Name",
        input(c, "@ or subdomain", &f.name, |v| cmsg(CloudflareMsg::DnsName(v))),
        Some("Use @ for the zone apex, or a hostname such as www."),
    );
    let type_field = field(
        c,
        "Type",
        container(pick(c, rt_opts, Some(f.rtype.clone()), "Type", |v: String| {
            cmsg(CloudflareMsg::DnsRtype(v))
        }))
        .width(Length::Fill)
        .into(),
        None,
    );
    col = col.push(
        Row::new()
            .spacing(10)
            .align_y(Alignment::Start)
            .push(container(name_field).width(Length::FillPortion(3)))
            .push(container(type_field).width(Length::FillPortion(1))),
    );
    let content_placeholder = match rt.as_str() {
        "A" => "203.0.113.10",
        "AAAA" => "2001:db8::1",
        "CNAME" | "NS" | "PTR" | "MX" => "target.example.com",
        "TXT" | "SPF" => "v=spf1 include:_spf.example.com ~all",
        "SRV" => "service target and port",
        "CAA" => "0 issue \"letsencrypt.org\"",
        _ => "Record content",
    };
    col = col.push(field(
        c,
        "Content",
        input(c, content_placeholder, &f.content, |v| cmsg(CloudflareMsg::DnsContent(v))),
        None,
    ));
    let ttl_control: El<'a> = if proxiable && f.proxied {
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(badge(c, "Auto (1 second)", BadgeKind::Neutral))
            .push(small(c, "Proxied records always use Auto TTL."))
            .into()
    } else {
        ttl_pick(c, &f.ttl)
    };
    let mut options_row = Row::new()
        .spacing(10)
        .align_y(Alignment::Start)
        .push(container(field(c, "TTL", ttl_control, None)).width(Length::FillPortion(2)));
    if matches!(rt.as_str(), "MX" | "SRV") {
        options_row = options_row.push(
            container(field(
                c,
                "Priority",
                input(c, "10", &f.priority, |v| cmsg(CloudflareMsg::DnsPriority(v))),
                Some("Required for MX and SRV records."),
            ))
            .width(Length::FillPortion(1)),
        );
    }
    col = col.push(options_row);
    let proxy_control: El<'a> = if proxiable {
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(toggle(c, f.proxied, |v| cmsg(CloudflareMsg::DnsProxied(v))))
            .push(
                Column::new()
                    .spacing(1)
                    .push(text("Proxy through Cloudflare".to_string()).size(13.0).color(c.text))
                    .push(small(
                        c,
                        "Proxied traffic is routed through Cloudflare with its DDoS protection and CDN.",
                    )),
            )
            .into()
    } else {
        small(c, "Proxy is only available for A, AAAA and CNAME records.").into()
    };
    col = col.push(proxy_control);
    col = col.push(field(
        c,
        "Comment (optional)",
        input(c, "Optional note for this record", &f.comment, |v| {
            cmsg(CloudflareMsg::DnsComment(v))
        }),
        None,
    ));
    if let Some(err) = &f.error {
        col = col.push(error_box(c, err, None));
    }
    let save_label = if f.busy {
        "Saving…"
    } else if editing {
        "Save changes"
    } else {
        "Create record"
    };
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(hfill())
            .push(btn_sm(
                c,
                "Cancel",
                if f.busy { None } else { Some(cmsg(CloudflareMsg::DnsCancel)) },
                ButtonKind::Secondary,
            ))
            .push(btn_sm(
                c,
                save_label,
                if f.busy { None } else { Some(cmsg(CloudflareMsg::DnsSubmit)) },
                ButtonKind::Primary,
            )),
    );
    container(col)
        .padding(12)
        .width(Length::Fill)
        .style(move |_t| style::elevated(&cc))
        .into()
}

// =========================================================================
// Workers
// =========================================================================

fn workers_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    let toolbar = card_pad(
        c,
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("zap", 16.0, c.accent))
            .push(h3(c, "Workers"))
            .push(small(c, "Deployed scripts and deployment history"))
            .push(hfill())
            .push(container(input(c, "Search Workers…", &cf.worker_query, |v| {
                cmsg(CloudflareMsg::WorkersQuery(v))
            }))
            .width(Length::Fixed(220.0))),
    );
    let content: El<'_> = match &cf.workers {
        Load::Idle | Load::Loading => loading(c, "Loading Workers…"),
        Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Workers)))),
        Load::Ready(workers) => {
            let q = cf.worker_query.trim().to_ascii_lowercase();
            let filtered: Vec<&WorkerScript> = workers
                .iter()
                .filter(|w| {
                    q.is_empty() || w.name.to_ascii_lowercase().contains(&q) || w.id.to_ascii_lowercase().contains(&q)
                })
                .collect();
            if workers.is_empty() {
                empty(
                    c,
                    "zap",
                    "No Workers deployed",
                    "This Cloudflare account has no Workers scripts. Deploy a Worker with Wrangler or the Cloudflare dashboard and refresh.",
                )
            } else {
                let mut left = Column::new()
                    .spacing(8)
                    .width(Length::Fill)
                    .push(small(c, format!("{} Worker(s)", filtered.len())));
                if filtered.is_empty() {
                    left = left.push(small(c, "No Workers match your search."));
                } else {
                    let mut list = Column::new().spacing(4).width(Length::Fill);
                    for w in &filtered {
                        let active = cf.selected_worker.as_deref() == Some(w.name.as_str());
                        let item = Column::new()
                            .spacing(2)
                            .width(Length::Fill)
                            .push(text(w.name.clone()).size(13.0).color(c.text).font(SEMI))
                            .push(small(c, format!("Modified {}", iso_opt_str(&w.modified_on))));
                        list = list.push(selectable_row(c, active, item, cmsg(CloudflareMsg::SelectWorker(w.name.clone()))));
                    }
                    left = left.push(list);
                }
                let left_pane = pane_card(c, 4, left);
                let detail: El<'_> = if let Some(w) = cf
                    .selected_worker
                    .as_ref()
                    .and_then(|name| workers.iter().find(|w| &w.name == name))
                {
                    worker_detail(c, cf, w)
                } else {
                    pane_card(
                        c,
                        7,
                        Column::new()
                            .spacing(8)
                            .align_x(Alignment::Center)
                            .padding(10)
                            .push(icons::icon("zap", 26.0, c.text_muted))
                            .push(h3(c, "Select a Worker"))
                            .push(small(c, "Choose a Worker on the left to inspect its metadata and deployment history.")),
                    )
                };
                Row::new()
                    .spacing(12)
                    .width(Length::Fill)
                    .align_y(Alignment::Start)
                    .push(left_pane)
                    .push(detail)
                    .into()
            }
        }
    };
    Column::new().spacing(12).width(Length::Fill).push(toolbar).push(content).into()
}

fn worker_detail<'a>(c: &'a Colors, cf: &'a CloudflareState, w: &'a WorkerScript) -> El<'a> {
    let mut col = Column::new().spacing(12).width(Length::Fill);
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("zap", 16.0, c.accent))
            .push(h3(c, w.name.clone()))
            .push(hfill())
            .push(btn_sm(
                c,
                "Delete Worker",
                if cf.busy { None } else { Some(cmsg(CloudflareMsg::DeleteWorker(w.name.clone()))) },
                ButtonKind::Danger,
            )),
    );
    let mut meta = Column::new().spacing(4).width(Length::Fill);
    meta = meta.push(small(
        c,
        format!("Worker ID {}", if w.id.trim().is_empty() { w.name.as_str() } else { w.id.as_str() }),
    ));
    meta = meta.push(small(c, format!("Created {}", iso_opt_str(&w.created_on))));
    meta = meta.push(small(c, format!("Last modified {}", iso_opt_str(&w.modified_on))));
    if !w.etag.trim().is_empty() {
        meta = meta.push(small(c, format!("ETag {}", util::truncate(w.etag.trim(), 40))));
    }
    col = col.push(row_box(c, meta));
    col = col.push(small(
        c,
        "Viewing and deleting Workers is supported here. Uploading or editing Worker code requires Wrangler or the Cloudflare dashboard.",
    ));
    col = col.push(h3(c, "Deployments"));
    let deps: El<'_> = cf_load(
        c,
        &cf.worker_deployments,
        cmsg(CloudflareMsg::SelectWorker(w.name.clone())),
        |deps| {
            if deps.is_empty() {
                small(c, "Cloudflare returned no deployments for this Worker.")
            } else {
                let mut list = Column::new().spacing(6).width(Length::Fill);
                for d in deps {
                    let mut line = Row::new()
                        .spacing(7)
                        .align_y(Alignment::Center)
                        .push(icons::icon("layers", 13.0, c.text_secondary))
                        .push(
                            text(format!(
                                "Deployment {}",
                                if d.id.is_empty() { "—".to_string() } else { util::truncate(&d.id, 24) }
                            ))
                            .size(12.5)
                            .color(c.text)
                            .font(SEMI),
                        );
                    if !d.strategy.trim().is_empty() {
                        line = line.push(badge(c, d.strategy.clone(), BadgeKind::Neutral));
                    }
                    if !d.source.trim().is_empty() {
                        line = line.push(badge(c, d.source.clone(), BadgeKind::Neutral));
                    }
                    line = line.push(hfill()).push(small(c, iso_opt_str(&d.created_on)));
                    let mut block = Column::new().spacing(3).width(Length::Fill).push(line);
                    if let Some(msg) = d.message.as_deref().filter(|s| !s.trim().is_empty()) {
                        block = block.push(small(c, format!("Message: {msg}")));
                    }
                    let author = [d.author_name.clone(), d.author_email.clone()]
                        .into_iter()
                        .flatten()
                        .filter(|s| !s.trim().is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    if !author.is_empty() {
                        block = block.push(small(c, format!("By {author}")));
                    }
                    list = list.push(row_box(c, block));
                }
                list.into()
            }
        },
    );
    col = col.push(deps);
    pane_card(c, 7, col)
}

// =========================================================================
// Pages
// =========================================================================

fn pages_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    let toolbar = card_pad(
        c,
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("file", 16.0, c.accent))
            .push(h3(c, "Pages"))
            .push(small(c, "Projects, deployments and deployed sites"))
            .push(hfill())
            .push(container(input(c, "Search Pages projects…", &cf.pages_query, |v| {
                cmsg(CloudflareMsg::PagesQuery(v))
            }))
            .width(Length::Fixed(220.0))),
    );
    let content: El<'_> = match &cf.pages_projects {
        Load::Idle | Load::Loading => loading(c, "Loading Pages projects…"),
        Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Pages)))),
        Load::Ready(projects) => {
            let q = cf.pages_query.trim().to_ascii_lowercase();
            let filtered: Vec<&PagesProject> = projects
                .iter()
                .filter(|p| {
                    q.is_empty()
                        || p.name.to_ascii_lowercase().contains(&q)
                        || p.production_branch.to_ascii_lowercase().contains(&q)
                        || p.subdomain.to_ascii_lowercase().contains(&q)
                })
                .collect();
            if projects.is_empty() {
                empty(
                    c,
                    "file",
                    "No Pages projects",
                    "This Cloudflare account has no Pages projects. Connect a Git repository or use Direct Upload in Cloudflare, then refresh.",
                )
            } else {
                let mut left = Column::new()
                    .spacing(8)
                    .width(Length::Fill)
                    .push(small(c, format!("{} project(s)", filtered.len())));
                if filtered.is_empty() {
                    left = left.push(small(c, "No Pages projects match your search."));
                } else {
                    let mut list = Column::new().spacing(4).width(Length::Fill);
                    for p in &filtered {
                        let active = cf.selected_pages.as_deref() == Some(p.name.as_str());
                        let mut item = Column::new()
                            .spacing(3)
                            .width(Length::Fill)
                            .push(text(p.name.clone()).size(13.0).color(c.text).font(SEMI));
                        let mut line = Row::new().spacing(6).align_y(Alignment::Center);
                        if !p.production_branch.trim().is_empty() {
                            line = line.push(small(c, format!("Branch: {}", p.production_branch)));
                        }
                        if let Some(dep) = &p.latest_deployment {
                            let status = if dep.latest_stage_status.trim().is_empty() {
                                "unknown"
                            } else {
                                dep.latest_stage_status.as_str()
                            };
                            line = line.push(cf_badge(c, status));
                        } else {
                            line = line.push(small(c, "No deployments"));
                        }
                        item = item.push(line);
                        list = list.push(selectable_row(c, active, item, cmsg(CloudflareMsg::SelectPages(p.name.clone()))));
                    }
                    left = left.push(list);
                }
                let left_pane = pane_card(c, 4, left);
                let detail: El<'_> = if let Some(p) = cf
                    .selected_pages
                    .as_ref()
                    .and_then(|name| projects.iter().find(|p| &p.name == name))
                {
                    pages_detail(c, cf, p)
                } else {
                    pane_card(
                        c,
                        7,
                        Column::new()
                            .spacing(8)
                            .align_x(Alignment::Center)
                            .padding(10)
                            .push(icons::icon("file", 26.0, c.text_muted))
                            .push(h3(c, "Select a Pages project"))
                            .push(small(c, "Choose a Pages project on the left to inspect its deployments and website links.")),
                    )
                };
                Row::new()
                    .spacing(12)
                    .width(Length::Fill)
                    .align_y(Alignment::Start)
                    .push(left_pane)
                    .push(detail)
                    .into()
            }
        }
    };
    Column::new().spacing(12).width(Length::Fill).push(toolbar).push(content).into()
}

fn pages_detail<'a>(c: &'a Colors, cf: &'a CloudflareState, p: &'a PagesProject) -> El<'a> {
    let mut col = Column::new().spacing(12).width(Length::Fill);
    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("file", 16.0, c.accent))
        .push(h3(c, p.name.clone()))
        .push(hfill())
        .push(btn_sm(
            c,
            "Delete project",
            if cf.busy { None } else { Some(cmsg(CloudflareMsg::DeletePagesProject(p.name.clone()))) },
            ButtonKind::Danger,
        ));
    if !p.production_branch.trim().is_empty() {
        head = head.push(badge(c, format!("branch {}", p.production_branch), BadgeKind::Neutral));
    }
    col = col.push(head);
    let mut info = Column::new().spacing(6).width(Length::Fill);
    info = info.push(small(c, format!("Created {}", iso_opt_str(&p.created_on))));
    if !p.subdomain.trim().is_empty() {
        let url = ensure_url(&p.subdomain);
        info = info.push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(small(c, "Site:"))
                .push(text(url.clone()).size(12.0).color(c.accent).font(common::MONO))
                .push(btn_sm(c, "Open", Some(Message::OpenUrl(url)), ButtonKind::Secondary)),
        );
    }
    if p.domains.is_empty() {
        info = info.push(small(c, "Custom domains: none"));
    } else {
        for d in &p.domains {
            let url = ensure_url(d);
            info = info.push(
                Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(small(c, "Custom domain:"))
                    .push(text(d.clone()).size(12.0).color(c.text).font(SEMI))
                    .push(btn_sm(c, "Open", Some(Message::OpenUrl(url)), ButtonKind::Secondary)),
            );
        }
    }
    if let Some(dep) = &p.latest_deployment {
        let status = if dep.latest_stage_status.trim().is_empty() { "unknown" } else { dep.latest_stage_status.as_str() };
        info = info.push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(small(c, "Latest deployment:"))
                .push(cf_badge(c, status))
                .push(small(c, if dep.created_on.trim().is_empty() { "—".into() } else { iso_opt_str(&dep.created_on) })),
        );
    }
    col = col.push(row_box(c, info));
    col = col.push(h3(c, "Deployments"));
    let deps: El<'_> = cf_load(
        c,
        &cf.pages_deployments,
        cmsg(CloudflareMsg::SelectPages(p.name.clone())),
        |deps| {
            if deps.is_empty() {
                small(c, "Cloudflare returned no deployments for this project.")
            } else {
                let mut list = Column::new().spacing(6).width(Length::Fill);
                for dep in deps {
                    list = list.push(pages_deployment_row(c, cf, p, dep));
                }
                list.into()
            }
        },
    );
    col = col.push(deps);
    col = col.push(small(
        c,
        "Retry asks Cloudflare to rebuild the deployment. Deleting a project is permanent and removes its deployments.",
    ));
    pane_card(c, 7, col)
}

fn pages_deployment_row<'a>(
    c: &'a Colors,
    cf: &'a CloudflareState,
    project: &'a PagesProject,
    dep: &'a PagesDeployment,
) -> El<'a> {
    let stage_status = if dep.latest_stage_status.trim().is_empty() { "unknown" } else { dep.latest_stage_status.as_str() };
    let is_current = project
        .latest_deployment
        .as_ref()
        .map(|d| !d.id.trim().is_empty() && d.id == dep.id)
        .unwrap_or(false);
    let rollback_eligible = !dep.id.trim().is_empty()
        && !is_current
        && (dep.environment.trim().is_empty() || dep.environment.eq_ignore_ascii_case("production"))
        && dep.latest_stage_status.eq_ignore_ascii_case("success");
    let mut top = Row::new()
        .spacing(7)
        .align_y(Alignment::Center)
        .push(if dep.environment.trim().is_empty() {
            badge(c, "deployment", BadgeKind::Neutral)
        } else {
            badge(c, dep.environment.clone(), BadgeKind::Accent)
        })
        .push(cf_badge(c, stage_status));
    if is_current {
        top = top.push(badge(c, "Current", BadgeKind::Success));
    }
    if let Some(branch) = dep.branch.as_deref().filter(|s| !s.trim().is_empty()) {
        top = top.push(small(c, format!("branch {branch}")));
    }
    top = top.push(hfill()).push(small(c, format!("#{}", if dep.short_id.trim().is_empty() { util::truncate(&dep.id, 12) } else { dep.short_id.clone() })));
    let mut block = Column::new().spacing(4).width(Length::Fill).push(top);
    if let Some(msg) = dep.commit_message.as_deref().filter(|s| !s.trim().is_empty()) {
        block = block.push(small(c, util::truncate(msg, 120)));
    }
    if let Some(hash) = dep.commit_hash.as_deref().filter(|s| !s.trim().is_empty()) {
        block = block.push(small(c, format!("Commit {}", util::truncate(hash, 12))));
    }
    let mut actions = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(small(c, iso_opt_str(&dep.created_on)))
        .push(hfill());
    if !dep.url.trim().is_empty() {
        actions = actions.push(btn_sm(
            c,
            "Open site",
            Some(Message::OpenUrl(ensure_url(&dep.url))),
            ButtonKind::Secondary,
        ));
    }
    if !dep.id.trim().is_empty() {
        actions = actions.push(btn_sm(
            c,
            "Retry",
            if cf.busy {
                None
            } else {
                Some(cmsg(CloudflareMsg::RetryPagesDeployment {
                    project: project.name.clone(),
                    deployment_id: dep.id.clone(),
                }))
            },
            ButtonKind::Ghost,
        ));
    }
    if rollback_eligible {
        actions = actions.push(btn_sm(
            c,
            "Rollback",
            if cf.busy {
                None
            } else {
                Some(cmsg(CloudflareMsg::RollbackPagesDeployment {
                    project: project.name.clone(),
                    deployment_id: dep.id.clone(),
                }))
            },
            ButtonKind::Secondary,
        ));
    }
    block = block.push(actions);
    row_box(c, block)
}

// =========================================================================
// Tunnels
// =========================================================================

fn tunnels_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    let toolbar = card_pad(
        c,
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("link", 16.0, c.accent))
            .push(h3(c, "Tunnels"))
            .push(small(c, "Cloudflare Tunnels, connection status and configuration"))
            .push(hfill())
            .push(container(input(c, "Search tunnels…", &cf.tunnel_query, |v| {
                cmsg(CloudflareMsg::TunnelsQuery(v))
            }))
            .width(Length::Fixed(220.0))),
    );
    let content: El<'_> = match &cf.tunnels {
        Load::Idle | Load::Loading => loading(c, "Loading Tunnels…"),
        Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Tunnels)))),
        Load::Ready(tunnels) => {
            let q = cf.tunnel_query.trim().to_ascii_lowercase();
            let filtered: Vec<&crate::cloudflare::CloudflareTunnel> = tunnels
                .iter()
                .filter(|t| q.is_empty() || t.name.to_ascii_lowercase().contains(&q) || t.id.to_ascii_lowercase().contains(&q))
                .collect();
            if tunnels.is_empty() {
                empty(
                    c,
                    "link",
                    "No Tunnels found",
                    "This Cloudflare account has no active Tunnels. Create one with cloudflared or the Cloudflare dashboard, then refresh.",
                )
            } else {
                let mut left = Column::new()
                    .spacing(8)
                    .width(Length::Fill)
                    .push(small(c, format!("{} tunnel(s)", filtered.len())));
                if filtered.is_empty() {
                    left = left.push(small(c, "No Tunnels match your search."));
                } else {
                    let mut list = Column::new().spacing(4).width(Length::Fill);
                    for t in &filtered {
                        let active = cf.selected_tunnel.as_deref() == Some(t.id.as_str());
                        let item = Column::new()
                            .spacing(3)
                            .width(Length::Fill)
                            .push(
                                Row::new()
                                    .spacing(6)
                                    .align_y(Alignment::Center)
                                    .push(text(t.name.clone()).size(13.0).color(c.text).font(SEMI))
                                    .push(hfill())
                                    .push(cf_badge(c, if t.status.trim().is_empty() { "unknown" } else { &t.status })),
                            )
                            .push(small(c, format!("{} connection(s) · {}", t.connections.len(), time_opt(t.created_at.as_deref()))));
                        list = list.push(selectable_row(c, active, item, cmsg(CloudflareMsg::SelectTunnel(t.id.clone()))));
                    }
                    left = left.push(list);
                }
                let left_pane = pane_card(c, 4, left);
                let detail: El<'_> = if let Some(t) = cf
                    .selected_tunnel
                    .as_ref()
                    .and_then(|id| tunnels.iter().find(|t| &t.id == id))
                {
                    tunnel_detail(c, cf, t)
                } else {
                    pane_card(
                        c,
                        7,
                        Column::new()
                            .spacing(8)
                            .align_x(Alignment::Center)
                            .padding(10)
                            .push(icons::icon("link", 26.0, c.text_muted))
                            .push(h3(c, "Select a Tunnel"))
                            .push(small(c, "Choose a Tunnel on the left to inspect its connections and remote configuration.")),
                    )
                };
                let split = Row::new()
                    .spacing(12)
                    .width(Length::Fill)
                    .align_y(Alignment::Start)
                    .push(left_pane)
                    .push(detail);
                Column::new()
                    .spacing(12)
                    .width(Length::Fill)
                    .push(tunnel_routes_overview(c, cf))
                    .push(split)
                    .into()
            }
        }
    };
    Column::new().spacing(12).width(Length::Fill).push(toolbar).push(content).into()
}

fn tunnel_routes_overview<'a>(c: &'a Colors, cf: &'a CloudflareState) -> El<'a> {
    let mut col = Column::new()
        .spacing(8)
        .width(Length::Fill)
        .push(
            Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("link", 15.0, c.accent))
                .push(h3(c, "Routes overview"))
                .push(small(c, "Ingress hostnames and services for every tunnel"))
                .push(hfill())
                .push(btn_sm(
                    c,
                    if cf.tunnel_routes.is_loading() { "Loading…" } else { "Refresh routes" },
                    if cf.tunnel_routes.is_loading() {
                        None
                    } else {
                        Some(cmsg(CloudflareMsg::TunnelRoutesRefresh))
                    },
                    ButtonKind::Secondary,
                )),
        );
    match &cf.tunnel_routes {
        Load::Idle | Load::Loading => col = col.push(loading(c, "Loading tunnel routes…")),
        Load::Failed(e) => {
            col = col.push(error_box(c, e, Some(cmsg(CloudflareMsg::TunnelRoutesRefresh))));
        }
        Load::Ready(groups) => {
            let total: usize = groups.iter().map(|g| g.routes.len()).sum();
            if groups.is_empty() || (total == 0 && groups.iter().all(|g| g.error.is_none())) {
                col = col.push(small(
                    c,
                    "No ingress routes are configured for these tunnels. Add hostname → service rules in the tunnel configuration.",
                ));
            } else {
                let mut list = Column::new().spacing(8).width(Length::Fill);
                for group in groups {
                    let mut block = Column::new().spacing(4).width(Length::Fill).push(
                        Row::new()
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .push(icons::icon("link", 13.0, c.text_secondary))
                            .push(text(group.tunnel_name.clone()).size(12.5).color(c.text).font(SEMI))
                            .push(small(c, format!("{} route(s)", group.routes.len()))),
                    );
                    if let Some(err) = &group.error {
                        block = block.push(small(c, format!("Could not load routes: {err}")));
                    } else if group.routes.is_empty() {
                        block = block.push(small(c, "No ingress routes configured for this tunnel."));
                    } else {
                        for route in &group.routes {
                            let host = if route.catch_all {
                                "(catch-all)".to_string()
                            } else if route.hostname.is_empty() {
                                "(any hostname)".to_string()
                            } else {
                                route.hostname.clone()
                            };
                            let mut line = Row::new()
                                .spacing(8)
                                .align_y(Alignment::Center)
                                .push(text(host).size(12.0).color(c.text).font(common::MONO));
                            if !route.path.trim().is_empty() {
                                line = line.push(text(route.path.clone()).size(11.5).color(c.text_muted).font(common::MONO));
                            }
                            line = line
                                .push(text("→".to_string()).size(12.0).color(c.text_muted))
                                .push(
                                    text(if route.service.is_empty() { "—".to_string() } else { route.service.clone() })
                                        .size(12.0)
                                        .color(c.accent)
                                        .font(common::MONO),
                                )
                                .push(hfill());
                            if route.catch_all {
                                line = line.push(badge(c, "catch-all", BadgeKind::Neutral));
                            }
                            block = block.push(line);
                        }
                    }
                    list = list.push(row_box(c, block));
                }
                col = col.push(list);
            }
        }
    }
    card_pad(c, col)
}

fn tunnel_detail<'a>(c: &'a Colors, cf: &'a CloudflareState, t: &'a crate::cloudflare::CloudflareTunnel) -> El<'a> {
    let mut col = Column::new().spacing(12).width(Length::Fill);
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("link", 16.0, c.accent))
            .push(h3(c, t.name.clone()))
            .push(cf_badge(c, if t.status.trim().is_empty() { "unknown" } else { &t.status }))
            .push(hfill())
            .push(btn_sm(
                c,
                "Copy ID",
                Some(Message::Command(CommandId::CopyText("tunnel ID".into(), t.id.clone()))),
                ButtonKind::Ghost,
            ))
            .push(btn_sm(
                c,
                "Delete tunnel",
                if cf.busy {
                    None
                } else {
                    Some(cmsg(CloudflareMsg::DeleteTunnel { id: t.id.clone(), name: t.name.clone() }))
                },
                ButtonKind::Danger,
            )),
    );
    let mut info = Column::new().spacing(4).width(Length::Fill);
    info = info.push(small(c, format!("Tunnel ID {}", t.id)));
    info = info.push(small(c, format!("Created {}", time_opt(t.created_at.as_deref()))));
    info = info.push(small(c, format!("Connections: {}", t.connections.len())));
    col = col.push(row_box(c, info));
    col = col.push(h3(c, "Connections"));
    if t.connections.is_empty() {
        col = col.push(small(c, "No active connector connections are reported for this tunnel."));
    } else {
        let mut list = Column::new().spacing(6).width(Length::Fill);
        for conn in &t.connections {
            let mut line = Row::new()
                .spacing(8)
                .align_y(Alignment::Center)
                .push(icons::icon("dot", 13.0, c.success))
                .push(text(format!(
                    "cloudflared {}",
                    if conn.client_version.trim().is_empty() { "unknown version" } else { conn.client_version.as_str() }
                )).size(12.5).color(c.text).font(SEMI));
            if let Some(ip) = conn.origin_ip.as_deref().filter(|s| !s.trim().is_empty()) {
                line = line.push(small(c, format!("origin {ip}")));
            }
            line = line.push(hfill()).push(small(c, time_opt(conn.opened_at.as_deref())));
            let mut block = Column::new().spacing(2).width(Length::Fill).push(line);
            if !conn.client_id.trim().is_empty() {
                block = block.push(small(c, format!("Client ID {}", util::truncate(&conn.client_id, 28))));
            }
            list = list.push(row_box(c, block));
        }
        col = col.push(list);
    }
    col = col.push(h3(c, "Configuration"));
    let cfg: El<'_> = cf_load(
        c,
        &cf.tunnel_config,
        cmsg(CloudflareMsg::SelectTunnel(t.id.clone())),
        |value| render_tunnel_config(c, value),
    );
    col = col.push(cfg);
    pane_card(c, 7, col)
}

fn render_tunnel_config<'a>(c: &'a Colors, value: &'a serde_json::Value) -> El<'a> {
    if value.is_null() {
        return small(c, "Cloudflare returned no remote configuration for this tunnel.").into();
    }
    let mut col = Column::new().spacing(10).width(Length::Fill);
    let ingress = value
        .get("config")
        .and_then(|v| v.get("ingress"))
        .and_then(|v| v.as_array())
        .or_else(|| value.get("ingress").and_then(|v| v.as_array()));
    if let Some(rules) = ingress {
        if rules.is_empty() {
            col = col.push(small(c, "The tunnel configuration has no ingress rules."));
        } else {
            let mut list = Column::new().spacing(6).width(Length::Fill);
            for rule in rules {
                let hostname = rule
                    .get("hostname")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or("(catch-all)")
                    .to_string();
                let service = rule.get("service").and_then(|v| v.as_str()).unwrap_or("—").to_string();
                let path = rule.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let mut line = Row::new()
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .push(icons::icon("link", 13.0, c.text_secondary))
                    .push(text(hostname).size(12.5).color(c.text).font(common::MONO))
                    .push(text("→").size(12.5).color(c.text_muted))
                    .push(text(service).size(12.5).color(c.accent).font(common::MONO))
                    .push(hfill());
                if !path.is_empty() {
                    line = line.push(badge(c, format!("path {path}"), BadgeKind::Neutral));
                }
                list = list.push(row_box(c, line));
            }
            col = col.push(list);
        }
    } else {
        col = col.push(small(c, "No ingress rules were included in the configuration response."));
    }
    col = col.push(small(c, "Raw configuration"));
    let pretty = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
    col = col.push(row_box(
        c,
        text(pretty)
            .size(11.5)
            .color(c.text_secondary)
            .font(common::MONO)
            .wrapping(Wrapping::Word),
    ));
    col.into()
}

// =========================================================================
// Analytics
// =========================================================================

fn analytics_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cf = &app.cloudflare;
    let mut col = Column::new().spacing(12).width(Length::Fill);

    let mut controls = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("chart", 16.0, c.accent))
        .push(h3(c, "Analytics"));
    const ALL_ZONES: &str = "__all_zones__";
    if let Load::Ready(zones) = &cf.zones {
        if !zones.is_empty() {
            let mut labels: Vec<String> = vec!["All domains (account summary)".to_string()];
            let mut mapping: Vec<(String, String)> = vec![("All domains (account summary)".to_string(), ALL_ZONES.to_string())];
            for z in zones {
                labels.push(z.name.clone());
                mapping.push((z.name.clone(), z.id.clone()));
            }
            let selected = cf
                .analytics_zone
                .as_ref()
                .and_then(|id| mapping.iter().find(|(_, zid)| zid == id).map(|(l, _)| l.clone()));
            let picker = pick(c, labels, selected, "Select domain", move |label: String| {
                let id = mapping
                    .iter()
                    .find(|(l, _)| l == &label)
                    .map(|(_, id)| id.clone())
                    .unwrap_or_default();
                cmsg(CloudflareMsg::AnalyticsZone(id))
            });
            controls = controls.push(container(picker).width(Length::Fixed(230.0)));
        }
    }
    controls = controls.push(hfill());
    for days in [7u32, 14, 30, 90] {
        let active = cf.analytics_days == days;
        controls = controls.push(btn_sm(
            c,
            &format!("{days} days"),
            Some(cmsg(CloudflareMsg::AnalyticsDays(days))),
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    col = col.push(card_pad(c, controls));

    let content: El<'_> = match &cf.zones {
        Load::Idle | Load::Loading => loading(c, "Loading domains…"),
        Load::Failed(e) => error_box(c, e, Some(cmsg(CloudflareMsg::SetTab(CloudflareTab::Analytics)))),
        Load::Ready(zones) if zones.is_empty() => empty(
            c,
            "chart",
            "No domains for analytics",
            "No zones are available in this Cloudflare account. Analytics needs a domain and a token with Zone: Read and Analytics: Read permissions.",
        ),
        Load::Ready(zones) => {
            let zone_id = cf
                .analytics_zone
                .clone()
                .filter(|id| id == ALL_ZONES || zones.iter().any(|z| &z.id == id));
            match zone_id {
                None => empty(
                    c,
                    "chart",
                    "Select a domain",
                    "Choose a domain above to load daily HTTP analytics from Cloudflare.",
                ),
                Some(zone_id) => {
                    let zone_name = if zone_id == ALL_ZONES {
                        format!("all {} domain(s) (account summary)", zones.len())
                    } else {
                        zones
                            .iter()
                            .find(|z| z.id == zone_id)
                            .map(|z| z.name.clone())
                            .unwrap_or_else(|| zone_id.clone())
                    };
                    cf_load(
                        c,
                        &cf.analytics,
                        cmsg(CloudflareMsg::AnalyticsZone(zone_id.clone())),
                        move |range| analytics_data(c, range, &zone_name),
                    )
                }
            }
        }
    };
    col = col.push(content);
    col.into()
}

fn analytics_data<'a>(c: &'a Colors, range: &'a crate::cloudflare::AnalyticsRange, zone_name: &str) -> El<'a> {
    if range.points.is_empty() {
        return empty(
            c,
            "chart",
            "No analytics data",
            "Cloudflare returned no daily HTTP analytics for this domain and time range. This dataset may not be available on the current plan or the zone may have no traffic yet.",
        );
    }
    let mut col = Column::new().spacing(12).width(Length::Fill);
    col = col.push(small(
        c,
        format!("Daily HTTP analytics for {zone_name} · last {} days", range.days),
    ));
    col = col.push(
        Row::new()
            .spacing(10)
            .width(Length::Fill)
            .push(metric_card(c, "Total requests", util::format_number(range.total_requests), "Requests in range"))
            .push(metric_card(c, "Bandwidth", util::format_bytes(range.total_bytes), "Bytes served in range"))
            .push(metric_card(
                c,
                "Cached requests",
                util::format_number(range.cached_requests),
                &format!("{:.1}% cache hit ratio", range.cache_hit_percent()),
            ))
            .push(metric_card(c, "Threats", util::format_number(range.total_threats), "Threats observed")),
    );

    let req_chart = trend_chart(c, &range.points, |p| p.requests, c.accent);
    col = col.push(card_pad(
        c,
        Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(h3(c, "Requests over time"))
            .push(small(c, "Daily requests reported by Cloudflare"))
            .push(req_chart),
    ));
    let bw_chart = trend_chart(c, &range.points, |p| p.bytes, c.info);
    col = col.push(card_pad(
        c,
        Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(h3(c, "Bandwidth over time"))
            .push(small(c, "Daily bytes served (relative bars; hover-free summary below)"))
            .push(bw_chart),
    ));

    let mut rows = Column::new().spacing(4).width(Length::Fill);
    rows = rows.push(
        Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(cell(c, "Date", 3, false, true))
            .push(cell(c, "Requests", 2, true, true))
            .push(cell(c, "Bandwidth", 2, true, true))
            .push(cell(c, "Cached", 2, true, true))
            .push(cell(c, "Threats", 1, true, true)),
    );
    for p in range.points.iter().rev().take(14) {
        rows = rows.push(
            Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(cell(c, day_label(&p.date), 3, false, false))
                .push(cell(c, util::format_number(p.requests), 2, true, false))
                .push(cell(c, util::format_bytes(p.bytes), 2, true, false))
                .push(cell(c, util::format_number(p.cached_requests), 2, true, false))
                .push(cell(c, util::format_number(p.threats), 1, true, false)),
        );
    }
    if range.points.len() > 14 {
        rows = rows.push(small(c, format!("Showing the latest 14 of {} days.", range.points.len())));
    }
    col = col.push(card_pad(
        c,
        Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(h3(c, "Daily breakdown"))
            .push(rows),
    ));
    col = col.push(small(
        c,
        "Source: Cloudflare zone HTTP analytics (GraphQL httpRequests1dGroups). Values are daily totals returned by Cloudflare; no data is estimated.",
    ));
    col.into()
}

fn metric_card<'a>(c: &'a Colors, title: &str, value: String, detail: &str) -> El<'a> {
    let cc = *c;
    container(
        Column::new()
            .spacing(4)
            .width(Length::Fill)
            .push(small(c, title))
            .push(text(value).size(20.0).color(c.text).font(BOLD))
            .push(small(c, detail)),
    )
    .padding(12)
    .width(Length::FillPortion(1))
    .style(move |_t| style::elevated(&cc))
    .into()
}

fn cell<'a>(c: &'a Colors, value: impl Into<String>, portion: u16, align_end: bool, header: bool) -> El<'a> {
    let txt = if header {
        text(value.into()).size(11.0).color(c.text_muted).font(SEMI)
    } else {
        text(value.into()).size(12.0).color(c.text)
    };
    container(txt)
        .width(Length::FillPortion(portion))
        .align_x(if align_end { Alignment::End } else { Alignment::Start })
        .into()
}

fn trend_chart<'a>(c: &'a Colors, points: &'a [AnalyticsPoint], metric: fn(&AnalyticsPoint) -> u64, color: Color) -> El<'a> {
    if points.is_empty() {
        return small(c, "No daily data available.").into();
    }
    let max = points.iter().map(metric).max().unwrap_or(0).max(1);
    let mut bars = Row::new()
        .spacing(2)
        .align_y(Alignment::End)
        .width(Length::Fill)
        .height(Length::Fixed(140.0));
    for p in points {
        let value = metric(p);
        let h: f32 = ((value as f64 / max as f64) * 124.0).max(if value == 0 { 1.0 } else { 3.0 }) as f32;
        let alpha = if value == 0 {
            0.22
        } else {
            (0.45 + 0.55 * (value as f64 / max as f64)).min(1.0)
        } as f32;
        let fill = Color { a: alpha, ..color };
        let bar = container(Space::new(Length::Fill, Length::Fixed(h)))
            .width(Length::FillPortion(1))
            .height(Length::Fixed(h))
            .style(move |_t| container::Style {
                background: Some(Background::Color(fill)),
                border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 2.0.into() },
                ..container::Style::default()
            });
        bars = bars.push(bar);
    }
    let first = points.first().map(|p| day_label(&p.date)).unwrap_or_default();
    let mid = points.get(points.len() / 2).map(|p| day_label(&p.date)).unwrap_or_default();
    let last = points.last().map(|p| day_label(&p.date)).unwrap_or_default();
    let labels = Row::new()
        .spacing(0)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(small(c, first))
        .push(hfill())
        .push(small(c, mid))
        .push(hfill())
        .push(small(c, last));
    Column::new()
        .spacing(6)
        .width(Length::Fill)
        .push(container(bars).width(Length::Fill))
        .push(labels)
        .into()
}

// Keep the import used when the screen is compiled without the optional sections above.
#[allow(dead_code)]
fn _account_ref(_a: Option<&CloudflareAccount>) {}
