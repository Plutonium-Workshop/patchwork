//! Settings screen: appearance, layout, editor, Git, terminal, notifications, shortcuts,
//! accounts, updates and an about/data section. Every control saves through `SettingsMsg`.

use crate::app::App;
use crate::config::{
    shortcut_description, AccentChoice, MergeMethod, PullStrategy, Settings, ThemeChoice,
    DEFAULT_SHORTCUTS,
};
use crate::message::Message;
use crate::state::{CommandId, Route, SettingsMsg, SettingsSection, TutorialMsg};
use crate::theme::Colors;
use crate::ui::common::{self, *};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::util;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, Space};
use iced::{Alignment, Background, Border, Color, Font, Length};

const SEMI: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let cc = *c;

    let content = match app.settings_ui.section {
        SettingsSection::Appearance => appearance(app),
        SettingsSection::Layout => layout_section(app),
        SettingsSection::Editor => editor_section(app),
        SettingsSection::Git => git_section(app),
        SettingsSection::Terminal => terminal_section(app),
        SettingsSection::Notifications => notifications_section(app),
        SettingsSection::Behaviour => behaviour_section(app),
        SettingsSection::Shortcuts => shortcuts_section(app),
        SettingsSection::Accounts => accounts_section(app),
        SettingsSection::Updates => updates_section(app),
        SettingsSection::About => about_section(app),
    };

    let mut nav = iced::widget::Column::new().spacing(2).width(Length::Fill).padding([8, 8]);
    for section in SettingsSection::ALL {
        nav = nav.push(nav_item(app, section));
    }

    let header = iced::widget::Column::new()
        .spacing(2)
        .width(Length::Fill)
        .push(h1(c, "Settings"))
        .push(text("Tune Patchwork to the way you work".to_string()).size(12.5).color(c.text_secondary));

    let left = container(common::scroll(c, nav))
        .width(Length::Fixed(220.0))
        .height(Length::Fill);
    let divider = iced::widget::vertical_rule(1).style(move |_t| style::rule_style(&cc));
    let body = container(iced::widget::Column::new().width(Length::Fill).push(content))
        .padding(iced::Padding { top: 8.0, right: 24.0, bottom: 24.0, left: 24.0 })
        .width(Length::Fill);
    let right = container(common::scroll(c, body))
        .width(Length::Fill)
        .height(Length::Fill);

    let col = iced::widget::Column::new()
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(container(header).padding(iced::Padding { top: 18.0, right: 24.0, bottom: 10.0, left: 24.0 }).width(Length::Fill))
        .push(
            iced::widget::Row::new()
                .width(Length::Fill)
                .height(Length::Fill)
                .push(left)
                .push(divider)
                .push(right),
        );
    container(col)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_t| style::app_bg(&cc))
        .into()
}

fn nav_item<'a>(app: &'a App, section: SettingsSection) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let active = app.settings_ui.section == section;
    button(
        iced::widget::Row::new()
            .spacing(10)
            .align_y(Alignment::Center)
            .push(icons::icon(
                section.icon(),
                17.0,
                if active { c.accent } else { c.text_secondary },
            ))
            .push(
                text(section.label())
                    .size(13.0)
                    .color(if active { c.accent } else { c.text_secondary })
                    .font(SEMI),
            ),
    )
    .width(Length::Fill)
    .padding([7, 10])
    .style(move |_t, s| style::nav_item(&cc, active)(_t, s))
    .on_press(Message::SettingsUi(SettingsMsg::SetSection(section)))
    .into()
}

// ---------- Small local helpers ----------

fn smsg(msg: SettingsMsg) -> Message {
    Message::SettingsUi(msg)
}

/// Card with a title, optional explanation and a list of rows/blocks.
fn panel<'a>(c: &Colors, title: &str, desc: Option<&str>, rows: Vec<El<'a>>) -> El<'a> {
    let mut col = iced::widget::Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(h3(c, title));
    if let Some(d) = desc {
        col = col.push(small(c, d));
    }
    for r in rows {
        col = col.push(r);
    }
    card_pad(c, col)
}

/// Setting row: label and description on the left, control on the right.
fn row_ctl<'a>(c: &Colors, label: &str, desc: Option<&str>, ctl: El<'a>) -> El<'a> {
    let mut left = iced::widget::Column::new()
        .spacing(2)
        .width(Length::Fill)
        .push(text(label.to_string()).size(13.5).color(c.text).font(SEMI));
    if let Some(d) = desc {
        left = left.push(small(c, d));
    }
    iced::widget::Row::new()
        .spacing(14)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(left)
        .push(ctl)
        .into()
}

/// Setting block with the control placed under the label (for wide controls).
fn row_stack<'a>(c: &Colors, label: &str, desc: Option<&str>, ctl: El<'a>) -> El<'a> {
    let mut col = iced::widget::Column::new()
        .spacing(5)
        .width(Length::Fill)
        .push(text(label.to_string()).size(13.5).color(c.text).font(SEMI));
    if let Some(d) = desc {
        col = col.push(small(c, d));
    }
    col.push(ctl).into()
}

fn choice_row<'a>(c: &Colors, opts: Vec<(&'static str, bool, Message)>) -> El<'a> {
    let mut row = iced::widget::Row::new().spacing(4).align_y(Alignment::Center);
    for (label, active, msg) in opts {
        row = row.push(btn_sm(
            c,
            label,
            Some(msg),
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    row.into()
}

fn swatch<'a>(color: Color, size: f32) -> El<'a> {
    container(Space::new(Length::Fixed(size), Length::Fixed(size)))
        .padding(0)
        .style(move |_t| iced::widget::container::Style {
            background: Some(Background::Color(color)),
            border: Border { color: Color { a: 0.35, ..Color::BLACK }, width: 1.0, radius: 3.0.into() },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// Selectable card/button (used for theme and accent swatches).
fn select_card<'a>(c: &Colors, active: bool, height: f32, content: El<'a>, msg: Message) -> El<'a> {
    let cc = *c;
    button(container(content).width(Length::Fill).height(Length::Fill).align_y(Alignment::Center))
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .padding([8, 10])
        .style(move |_t, status| {
            let bg = match status {
                button::Status::Hovered => cc.hover,
                button::Status::Pressed => cc.active,
                _ => cc.elevated,
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: cc.text,
                border: Border {
                    color: if active { cc.accent } else { cc.border },
                    width: if active { 1.5 } else { 1.0 },
                    radius: 7.0.into(),
                },
                shadow: iced::Shadow::default(),
            }
        })
        .on_press(msg)
        .into()
}

fn stepper<'a>(c: &Colors, display: String, dec: Option<Message>, inc: Option<Message>, width: f32) -> El<'a> {
    iced::widget::Row::new()
        .spacing(4)
        .align_y(Alignment::Center)
        .push(icon_btn(c, "minus", dec, ButtonKind::Secondary))
        .push(container(text(display).size(13.0).color(c.text).font(MONO)).center_x(width))
        .push(icon_btn(c, "plus", inc, ButtonKind::Secondary))
        .into()
}

/// Boxed sub-surface inside a card.
fn subbox<'a>(c: &Colors, content: impl Into<El<'a>>) -> El<'a> {
    let cc = *c;
    container(content)
        .width(Length::Fill)
        .padding(10)
        .style(move |_t| iced::widget::container::Style {
            background: Some(Background::Color(cc.input_bg)),
            border: Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..iced::widget::container::Style::default()
        })
        .into()
}

/// Tinted notice strip with an optional trailing action.
fn notice<'a>(c: &Colors, kind: BadgeKind, msg: impl Into<String>, action: Option<El<'a>>) -> El<'a> {
    let fg = common::badge_fg(c, kind);
    let mut row = iced::widget::Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(icons::icon("info", 16.0, fg))
        .push(text(msg.into()).size(13.0).color(c.text).wrapping(Wrapping::Word));
    if let Some(a) = action {
        row = row.push(hfill()).push(a);
    }
    container(row)
        .padding(12)
        .width(Length::Fill)
        .style(move |_t| iced::widget::container::Style {
            background: Some(Background::Color(Color { a: 0.12, ..fg })),
            border: Border { color: Color { a: 0.45, ..fg }, width: 1.0, radius: 7.0.into() },
            ..iced::widget::container::Style::default()
        })
        .into()
}

fn mono_box<'a>(c: &Colors, value: &str) -> El<'a> {
    subbox(c, text(value.to_string()).size(12.5).color(c.text).font(MONO))
}

fn file_url(path: &std::path::Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{s}")
    } else {
        format!("file:///{s}")
    }
}

fn dur_label(secs: u64) -> String {
    if secs >= 120 && secs % 60 == 0 {
        format!("{} min", secs / 60)
    } else if secs >= 120 {
        format!("{} min {} s", secs / 60, secs % 60)
    } else {
        format!("{secs} sec")
    }
}

// ---------- Appearance ----------

fn appearance<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let s = &app.settings;

    let mut grid = iced::widget::Column::new().spacing(8).width(Length::Fill);
    for chunk in ThemeChoice::ALL.chunks(3) {
        let mut row = iced::widget::Row::new().spacing(8).width(Length::Fill);
        for &t in chunk {
            let preview = Colors::build(&Settings { theme: t, ..s.clone() }, app.system_dark);
            let active = s.theme == t;
            let swatches = iced::widget::Row::new()
                .spacing(4)
                .align_y(Alignment::Center)
                .push(swatch(preview.bg, 14.0))
                .push(swatch(preview.surface, 14.0))
                .push(swatch(preview.elevated, 14.0))
                .push(swatch(preview.accent, 14.0));
            let label_row = iced::widget::Row::new()
                .spacing(6)
                .align_y(Alignment::Center)
                .push(text(t.label()).size(13.0).color(c.text).font(SEMI))
                .push(hfill());
            let content: El<'a> = iced::widget::Column::new()
                .spacing(8)
                .width(Length::Fill)
                .push(swatches)
                .push(label_row)
                .into();
            row = row.push(
                container(select_card(c, active, 88.0, content, smsg(SettingsMsg::SetTheme(t))))
                    .width(Length::Fill),
            );
        }
        for _ in chunk.len()..3 {
            row = row.push(container(Space::new(Length::Fill, Length::Shrink)).width(Length::Fill));
        }
        grid = grid.push(row);
    }
    let theme_panel = panel(
        c,
        "Theme",
        Some("Pick the color theme. Follow Windows tracks the system light or dark mode while Patchwork is running."),
        vec![grid.into()],
    );

    let mut accents = iced::widget::Row::new().spacing(8).width(Length::Fill);
    for &a in &AccentChoice::ALL {
        let preview = Colors::build(&Settings { accent: a, ..s.clone() }, app.system_dark);
        let active = s.accent == a;
        let content_row = iced::widget::Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .push(swatch(preview.accent, 16.0))
            .push(text(a.label()).size(13.0).color(c.text).font(SEMI))
            .push(hfill());
        let content: El<'a> = content_row.into();
        accents = accents.push(
            container(select_card(c, active, 44.0, content, smsg(SettingsMsg::SetAccent(a))))
                .width(Length::Fill),
        );
    }
    let accent_panel = panel(
        c,
        "Accent color",
        Some("The accent is used for primary buttons, links, selection highlights and focus rings. Mint matches the Patchwork logo."),
        vec![accents.into()],
    );

    card_column(vec![theme_panel, accent_panel])
}

fn card_column<'a>(panels: Vec<El<'a>>) -> El<'a> {
    let mut col = iced::widget::Column::new().spacing(14).width(Length::Fill);
    for p in panels {
        col = col.push(p);
    }
    col.into()
}

// ---------- Layout ----------

fn layout_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let s = &app.settings;
    let dec = if s.sidebar_width > 180.0 {
        Some(smsg(SettingsMsg::SetSidebarWidth((s.sidebar_width - 10.0).max(180.0))))
    } else {
        None
    };
    let inc = if s.sidebar_width < 420.0 {
        Some(smsg(SettingsMsg::SetSidebarWidth((s.sidebar_width + 10.0).min(420.0))))
    } else {
        None
    };
    card_column(vec![panel(
        c,
        "Sidebar",
        Some("The sidebar holds navigation, local repositories and workspaces."),
        vec![
            row_ctl(
                c,
                "Show sidebar",
                Some("Turn the primary navigation sidebar on or off. The Ctrl+B shortcut toggles it from anywhere."),
                toggle(c, app.sidebar_visible, |b| smsg(SettingsMsg::SetSidebarVisible(b))),
            ),
            row_ctl(
                c,
                "Sidebar width",
                Some("Width in pixels, from 180 to 420. The width is saved for the next launch."),
                stepper(c, format!("{:.0} px", s.sidebar_width), dec, inc, 78.0),
            ),
        ],
    )])
}

// ---------- Editor ----------

fn editor_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let s = &app.settings;

    let f = s.editor_font_size;
    let font_dec = if f > 10.0 { Some(smsg(SettingsMsg::SetEditorFontSize((f - 1.0).clamp(10.0, 28.0)))) } else { None };
    let font_inc = if f < 28.0 { Some(smsg(SettingsMsg::SetEditorFontSize((f + 1.0).clamp(10.0, 28.0)))) } else { None };

    let tab = s.editor_tab_size;
    let tab_dec = if tab > 1 { Some(smsg(SettingsMsg::SetEditorTabSize(tab - 1))) } else { None };
    let tab_inc = if tab < 8 { Some(smsg(SettingsMsg::SetEditorTabSize(tab + 1))) } else { None };

    card_column(vec![panel(
        c,
        "Built-in editor",
        Some("Settings for the lightweight file editor used for local and remote files."),
        vec![
            row_ctl(
                c,
                "Font size",
                Some("Text size in the editor, from 10 to 28 points. Applies the next time the editor draws."),
                stepper(c, format!("{:.0} pt", f), font_dec, font_inc, 70.0),
            ),
            row_ctl(
                c,
                "Tab size",
                Some("Number of spaces for each indentation level, from 1 to 8."),
                stepper(c, format!("{tab} spaces"), tab_dec, tab_inc, 78.0),
            ),
            row_ctl(
                c,
                "Word wrap",
                Some("Soft-wrap long lines at the edge of the editor pane."),
                toggle(c, s.editor_word_wrap, |b| smsg(SettingsMsg::SetEditorWordWrap(b))),
            ),
            row_ctl(
                c,
                "Line numbers",
                Some("Show line numbers in the code preview gutter."),
                toggle(c, s.editor_show_line_numbers, |b| smsg(SettingsMsg::SetEditorLineNumbers(b))),
            ),
        ],
    )])
}

// ---------- Git ----------

fn git_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let s = &app.settings;

    let branch_input = container(common::input(c, "main", &s.default_branch, |v| {
        smsg(SettingsMsg::SetDefaultBranch(v))
    }))
    .width(Length::Fixed(220.0));

    let pull_opts: Vec<(&'static str, bool, Message)> = PullStrategy::ALL
        .iter()
        .map(|&p| (p.label(), s.pull_strategy == p, smsg(SettingsMsg::SetPullStrategy(p))))
        .collect();
    let merge_opts: Vec<(&'static str, bool, Message)> = MergeMethod::ALL
        .iter()
        .map(|&m| (m.label(), s.merge_method == m, smsg(SettingsMsg::SetMergeMethod(m))))
        .collect();

    let clone_row = iced::widget::Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(
            container(common::input_submit(
                c,
                "Path to your GitHub folder",
                &app.settings_ui.clone_dir_input,
                |v| smsg(SettingsMsg::CloneDirInput(v)),
                Some(smsg(SettingsMsg::SetCloneDir(app.settings_ui.clone_dir_input.clone()))),
            ))
            .width(Length::Fill),
        )
        .push(btn_icon(
            c,
            "folder-open",
            Some("Browse…"),
            Some(smsg(SettingsMsg::BrowseCloneDir)),
            ButtonKind::Secondary,
        ));

    let default_dir = crate::config::default_clone_dir();
    let clone_custom = !s.clone_dir.trim().eq_ignore_ascii_case(&default_dir);
    let clone_note: El<'a> = if clone_custom {
        iced::widget::Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(btn_sm(
                c,
                "Use default folder",
                Some(smsg(SettingsMsg::SetCloneDir(default_dir.clone()))),
                ButtonKind::Link,
            ))
            .push(small(c, format!("Default: {default_dir}")))
            .into()
    } else {
        small(
            c,
            format!("Repositories directly inside this folder are added to Local. Default: {default_dir}"),
        )
        .into()
    };
    let folder_missing = !std::path::Path::new(s.clone_dir.trim()).is_dir();
    let mut clone_rows: Vec<El<'a>> = vec![clone_row.into(), clone_note];
    if folder_missing {
        clone_rows.push(small(c, "This folder does not exist yet.").into());
    }

    // External editor: detected commands plus a single-word command field.
    let mut ed_row = iced::widget::Row::new().spacing(6).align_y(Alignment::Center);
    let auto_active = s.external_editor.trim().is_empty();
    ed_row = ed_row.push(btn_sm(
        c,
        "Auto-detect",
        Some(smsg(SettingsMsg::SetExternalEditor(String::new()))),
        if auto_active { ButtonKind::Primary } else { ButtonKind::Secondary },
    ));
    let mut detected: Vec<&str> = Vec::new();
    for name in ["code", "cursor", "subl", "idea64", "notepad++", "zed"] {
        if util::find_executable(name).is_some() {
            detected.push(name);
            let active = s.external_editor.eq_ignore_ascii_case(name);
            ed_row = ed_row.push(btn_sm(
                c,
                name,
                Some(smsg(SettingsMsg::SetExternalEditor(name.to_string()))),
                if active { ButtonKind::Primary } else { ButtonKind::Secondary },
            ));
        }
    }
    let ed_input = container(common::input(
        c,
        "Executable name on PATH (for example code)",
        &s.external_editor,
        |v| smsg(SettingsMsg::SetExternalEditor(v)),
    ))
    .width(Length::Fixed(320.0));
    let ed_note = if detected.is_empty() {
        "No common editor command (code, cursor, subl, idea64, notepad++, zed) was found on PATH. With Auto-detect, Patchwork tries VS Code, Cursor, Sublime Text and IntelliJ, then Notepad."
            .to_string()
    } else {
        format!(
            "Detected on PATH: {}. The custom command is saved as one executable name or path; spaces are trimmed, so use an editor that is on PATH or a path without spaces.",
            detected.join(", ")
        )
    };

    let identity = iced::widget::Column::new()
        .spacing(10)
        .width(Length::Fill)
        .push(
            iced::widget::Row::new()
                .spacing(12)
                .align_y(Alignment::Center)
                .push(container(common::input(c, "Name used for commits", &s.git_identity_name, |v| {
                    smsg(SettingsMsg::SetGitIdentityName(v))
                })).width(Length::Fixed(260.0)))
                .push(container(common::input(c, "Email used for commits", &s.git_identity_email, |v| {
                    smsg(SettingsMsg::SetGitIdentityEmail(v))
                })).width(Length::Fixed(300.0))),
        )
        .push(small(
            c,
            "When both fields are set, Patchwork uses them as the author and committer for commits created in the app. Repository and global Git configuration stay untouched. Clear both fields to use your Git configuration again.",
        ))
        .push(
            iced::widget::Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(btn_sm(
                    c,
                    "Open Local Changes",
                    Some(Message::Nav(Route::Local)),
                    ButtonKind::Secondary,
                ))
                .push(small(
                    c,
                    "Repository and global Git identity are edited in Local Changes → Identity.",
                )),
        );

    card_column(vec![
        panel(
            c,
            "Branches and merges",
            Some("Defaults used when Patchwork creates repositories, branches and pull requests."),
            vec![
                row_ctl(
                    c,
                    "Default branch",
                    Some("Branch name used for new repositories and the first commit."),
                    branch_input.into(),
                ),
                row_stack(
                    c,
                    "Pull strategy",
                    Some("How Pull integrates upstream changes into your local branch."),
                    choice_row(c, pull_opts),
                ),
                row_stack(
                    c,
                    "Merge method for pull requests",
                    Some("Preselected merge method in the pull request merge box."),
                    choice_row(c, merge_opts),
                ),
                row_ctl(
                    c,
                    "Confirm before discarding changes",
                    Some("Ask for confirmation before uncommitted changes in a file are thrown away."),
                    toggle(c, s.confirm_discard, |b| smsg(SettingsMsg::SetConfirmDiscard(b))),
                ),
            ],
        ),
        panel(
            c,
            "GitHub folder",
            Some("Folder Patchwork scans for Git repositories and suggests when you clone. Defaults to Documents\\GitHub in your user profile; type a path or choose Browse."),
            clone_rows,
        ),
        panel(
            c,
            "External editor",
            Some("Program started by \"Open repository in editor\" in Local Changes."),
            vec![
                row_stack(c, "Editor command", None, ed_row.into()),
                ed_input.into(),
                small(c, ed_note),
            ],
        ),
        panel(
            c,
            "Git identity",
            Some("Saved author identity used for commits created in Patchwork."),
            vec![identity.into()],
        ),
    ])
}

// ---------- Terminal ----------

fn terminal_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let s = &app.settings;
    let shells = crate::terminal::available_shells();
    let current = s.terminal_shell.trim().to_string();

    let mut row = iced::widget::Row::new().spacing(6).align_y(Alignment::Center);
    row = row.push(btn_sm(
        c,
        "Auto-detect",
        Some(smsg(SettingsMsg::SetTerminalShell(String::new()))),
        if current.is_empty() { ButtonKind::Primary } else { ButtonKind::Secondary },
    ));
    let mut matched = current.is_empty();
    for spec in &shells {
        let active = !current.is_empty()
            && (spec.program.eq_ignore_ascii_case(&current) || spec.label.eq_ignore_ascii_case(&current));
        if active {
            matched = true;
        }
        row = row.push(btn_sm(
            c,
            &spec.label,
            Some(smsg(SettingsMsg::SetTerminalShell(spec.program.clone()))),
            if active { ButtonKind::Primary } else { ButtonKind::Secondary },
        ));
    }
    let detected_line = if shells.is_empty() {
        "No shells were detected on this machine. Auto-detect falls back to PowerShell or Command Prompt from their standard Windows locations.".to_string()
    } else {
        format!(
            "Detected on this machine: {}.",
            shells
                .iter()
                .map(|sh| format!("{} ({})", sh.label, sh.program))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    let resolved = crate::terminal::resolve_shell(&s.terminal_shell, None);
    let mut shell_rows: Vec<El<'a>> = vec![
        row_stack(c, "Shell", Some("Shell used for new terminal sessions. Existing sessions keep their shell."), row.into()),
        small(c, detected_line),
        small(c, format!("Next new session will start: {} ({}).", resolved.label, resolved.program)),
    ];
    if !matched {
        shell_rows.push(small(c, format!("Saved setting: {current}")));
    }

    let f = s.terminal_font_size;
    let dec = if f > 9.0 { Some(smsg(SettingsMsg::SetTerminalFontSize((f - 1.0).clamp(9.0, 26.0)))) } else { None };
    let inc = if f < 26.0 { Some(smsg(SettingsMsg::SetTerminalFontSize((f + 1.0).clamp(9.0, 26.0)))) } else { None };

    card_column(vec![
        panel(c, "Shell", Some("Choose which command-line shell the integrated terminal starts."), shell_rows),
        panel(
            c,
            "Display",
            None,
            vec![row_ctl(
                c,
                "Terminal font size",
                Some("Text size in the integrated terminal, from 9 to 26 points."),
                stepper(c, format!("{:.0} pt", f), dec, inc, 70.0),
            )],
        ),
    ])
}

// ---------- Notifications & sync ----------

fn notifications_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let s = &app.settings;

    let poll = s.notification_poll_secs;
    let poll_dec = if poll > 30 { Some(smsg(SettingsMsg::SetNotificationPoll(poll.saturating_sub(30).max(30)))) } else { None };
    let poll_inc = if poll < 3600 { Some(smsg(SettingsMsg::SetNotificationPoll((poll + 30).min(3600)))) } else { None };

    let fetch = s.auto_fetch_minutes;
    let fetch_dec = if fetch > 0 { Some(smsg(SettingsMsg::SetAutoFetch(fetch.saturating_sub(5)))) } else { None };
    let fetch_inc = if fetch < 240 { Some(smsg(SettingsMsg::SetAutoFetch((fetch + 5).min(240)))) } else { None };
    let fetch_label = if fetch == 0 { "Off".to_string() } else { format!("Every {fetch} min") };

    card_column(vec![
        panel(
            c,
            "Notifications",
            Some("Patchwork polls your GitHub notification inbox while you are signed in."),
            vec![
                row_ctl(
                    c,
                    "Enable notifications",
                    Some("Check the GitHub notifications inbox in the background. New unread items raise a Windows notification."),
                    toggle(c, s.notifications_enabled, |b| smsg(SettingsMsg::SetNotificationsEnabled(b))),
                ),
                row_ctl(
                    c,
                    "Poll interval",
                    Some("Seconds between inbox checks, from 30 seconds to 60 minutes. Changes apply from the next tick."),
                    stepper(c, dur_label(poll), poll_dec, poll_inc, 92.0),
                ),
            ],
        ),
        panel(
            c,
            "Background sync",
            Some("Keeps the active local repository up to date while Patchwork runs."),
            vec![row_ctl(
                c,
                "Auto-fetch interval",
                Some("Runs git fetch on the active repository when it has a remote. Choose Off (0) to disable background fetches."),
                stepper(c, fetch_label, fetch_dec, fetch_inc, 100.0),
            )],
        ),
    ])
}

// ---------- Behaviour ----------

fn behaviour_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let s = &app.settings;
    card_column(vec![panel(
        c,
        "Startup",
        Some("What Patchwork restores when it starts."),
        vec![
            row_ctl(
                c,
                "Return to the last screen",
                Some("Reopens the screen you were last on when Patchwork starts."),
                toggle(c, s.restore_route, |b| smsg(SettingsMsg::SetRestoreRoute(b))),
            ),
            row_ctl(
                c,
                "Restore workspace repositories",
                Some("Reopens the repositories of your active workspace at startup."),
                toggle(c, s.restore_workspace, |b| smsg(SettingsMsg::SetRestoreWorkspace(b))),
            ),
        ],
    )])
}

// ---------- Shortcuts ----------

fn default_binding(action: &str) -> Option<String> {
    DEFAULT_SHORTCUTS
        .iter()
        .find(|(a, _)| *a == action)
        .map(|(_, b)| b.to_string())
}

fn shortcuts_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let s = &app.settings;
    let ui = &app.settings_ui;
    let mut blocks: Vec<El<'a>> = Vec::new();

    if let Some(action) = &ui.capture_action {
        let desc = shortcut_description(action);
        let cancel = btn_sm(c, "Cancel", Some(smsg(SettingsMsg::CancelCapture)), ButtonKind::Secondary);
        blocks.push(notice(
            c,
            BadgeKind::Accent,
            format!("Press the new key combination for \"{desc}\" now. Use Ctrl or Alt plus a key. Press Esc or Cancel to stop."),
            Some(cancel),
        ));
    }
    if let Some(err) = &ui.capture_error {
        blocks.push(error_box(c, err, None));
    }

    // Built-in actions first (stable order), then any extra custom entries from settings.
    let mut items: Vec<(String, String)> = DEFAULT_SHORTCUTS
        .iter()
        .map(|(a, _)| (a.to_string(), shortcut_description(a).to_string()))
        .collect();
    for key in s.shortcuts.keys() {
        if !DEFAULT_SHORTCUTS.iter().any(|(a, _)| *a == key.as_str()) {
            items.push((key.clone(), key.clone()));
        }
    }

    let mut list = iced::widget::Column::new().spacing(8).width(Length::Fill);
    for (action, desc) in items {
        let def = default_binding(&action);
        let binding = s.shortcuts.get(&action).cloned().or_else(|| def.clone()).unwrap_or_default();
        let capturing = ui.capture_action.as_deref() == Some(action.as_str());

        let chip: El<'a> = if capturing {
            container(text("Press keys…".to_string()).size(12.5).color(c.accent).font(MONO))
                .padding([4, 8])
                .style(move |_t| iced::widget::container::Style {
                    background: Some(Background::Color(cc.accent_soft)),
                    border: Border { color: cc.accent, width: 1.0, radius: 5.0.into() },
                    ..iced::widget::container::Style::default()
                })
                .into()
        } else {
            let empty = binding.is_empty();
            container(
                text(if empty { "Not set".to_string() } else { binding.clone() })
                    .size(12.0)
                    .color(if empty { c.text_muted } else { c.text })
                    .font(MONO),
            )
            .padding([4, 8])
            .style(move |_t| iced::widget::container::Style {
                background: Some(Background::Color(cc.input_bg)),
                border: Border { color: cc.border_strong, width: 1.0, radius: 5.0.into() },
                ..iced::widget::container::Style::default()
            })
            .into()
        };

        let left = iced::widget::Column::new()
            .spacing(1)
            .width(Length::Fill)
            .push(text(desc).size(13.5).color(c.text).font(SEMI))
            .push(small(c, format!("Action id: {action}")));
        let mut right = iced::widget::Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(container(chip).width(Length::Fixed(170.0)).align_x(Alignment::End));
        if capturing {
            right = right.push(btn_sm(c, "Cancel", Some(smsg(SettingsMsg::CancelCapture)), ButtonKind::Secondary));
        } else {
            right = right.push(btn_sm(
                c,
                "Change",
                Some(smsg(SettingsMsg::StartCapture(action.clone()))),
                ButtonKind::Secondary,
            ));
            let can_reset = def.as_deref().map(|d| d != binding.as_str()).unwrap_or(false);
            right = right.push(btn_sm(
                c,
                "Reset",
                if can_reset { Some(smsg(SettingsMsg::ResetShortcut(action.clone()))) } else { None },
                ButtonKind::Ghost,
            ));
        }
        list = list.push(
            iced::widget::Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .width(Length::Fill)
                .push(left)
                .push(right),
        );
    }
    blocks.push(list.into());

    card_column(vec![panel(
        c,
        "Keyboard shortcuts",
        Some("Choose Change, then press a key combination that includes Ctrl or Alt. Press Esc to cancel. Saved bindings take effect immediately."),
        blocks,
    )])
}

// ---------- Accounts ----------

fn accounts_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let mut blocks: Vec<El<'a>> = Vec::new();

    if let Some(err) = &app.settings_ui.account_error {
        let dismiss = btn_sm(c, "Dismiss", Some(smsg(SettingsMsg::DismissAccountError)), ButtonKind::Secondary);
        blocks.push(notice(c, BadgeKind::Danger, err.clone(), Some(dismiss)));
    }

    let mut list = iced::widget::Column::new().spacing(8).width(Length::Fill);
    for acc in &app.accounts {
        let active = app.active_account.as_ref().map(|a| a.id) == Some(acc.id);
        let mut title = iced::widget::Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(text(format!("@{}", acc.login)).size(14.0).color(c.text).font(SEMI));
        if !acc.name.trim().is_empty() {
            title = title.push(text(acc.name.clone()).size(12.5).color(c.text_secondary));
        }
        title = title.push(hfill());
        if active {
            title = title.push(badge(c, "Active", BadgeKind::Accent));
        }
        let scopes = acc.scope_list();
        let scope_text = if scopes.is_empty() {
            "No scopes reported (fine-grained tokens do not list scopes)".to_string()
        } else {
            scopes.join(" · ")
        };
        let info = iced::widget::Column::new()
            .spacing(3)
            .width(Length::Fill)
            .push(title)
            .push(small(c, format!("Permissions: {scope_text}")))
            .push(small(
                c,
                format!(
                    "Token kept in Windows Credential Manager · added {}",
                    util::relative_time_now(acc.added_at)
                ),
            ));
        let mut acts = iced::widget::Row::new().spacing(6).align_y(Alignment::Center);
        if !active {
            acts = acts.push(btn_sm(
                c,
                "Switch",
                Some(smsg(SettingsMsg::SwitchAccount(acc.id))),
                ButtonKind::Secondary,
            ));
        }
        acts = acts.push(btn_sm(
            c,
            "Sign out",
            Some(smsg(SettingsMsg::Logout(acc.id))),
            ButtonKind::Danger,
        ));
        let row = iced::widget::Row::new()
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .push(avatar(c, &acc.login, 34.0))
            .push(info)
            .push(acts);
        list = list.push(subbox(c, row));
    }
    if app.accounts.is_empty() {
        blocks.push(common::empty(
            c,
            "user",
            "No GitHub accounts saved",
            "Sign in with GitHub or a personal access token from the login screen. Saved accounts appear here for quick switching.",
        ));
    } else {
        blocks.push(list.into());
        blocks.push(small(
            c,
            "Each account has its own token in Windows Credential Manager; signing out removes only that account's token. To add another account, sign out of all saved accounts, then sign in with the new one.",
        ));
    }
    let accounts_panel = panel(
        c,
        "GitHub accounts",
        Some("Switch between saved accounts or remove one. All GitHub screens use the active account's permissions."),
        blocks,
    );

    let builtin = crate::auth::builtin_client_id();
    let oauth_hint = if builtin.is_empty() {
        "Paste the Client ID of an OAuth App with Device Flow enabled. The sign-in screen saves it after GitHub accepts it."
    } else {
        "Leave this empty to use Patchwork's built-in GitHub sign-in app. Set a client ID only to use your own OAuth App instead."
    };
    let oauth_panel = panel(
        c,
        "GitHub sign-in app",
        Some("Patchwork signs in with GitHub's device flow. The client ID is a public identifier, not a secret; Device Flow needs no client secret."),
        vec![
            El::from(
                container(common::input(
                    c,
                    "Client ID override (optional)",
                    &app.settings.oauth_client_id,
                    |v| smsg(SettingsMsg::SetOauthClientId(v)),
                ))
                .width(Length::Fixed(340.0)),
            ),
            iced::widget::Row::new()
                .spacing(10)
                .align_y(Alignment::Center)
                .push(btn_sm(
                    c,
                    "Open GitHub developer settings",
                    Some(Message::OpenUrl("https://github.com/settings/developers".into())),
                    ButtonKind::Link,
                ))
                .push(small(c, oauth_hint))
                .into(),
        ],
    );

    card_column(vec![accounts_panel, oauth_panel])
}

// ---------- Updates ----------

fn updates_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let s = &app.settings;
    let u = &app.update;
    let cc = *c;
    let mut blocks: Vec<El<'a>> = Vec::new();

    let repo_input = container(common::input(
        c,
        "owner/repo",
        &s.update_repo,
        |v| smsg(SettingsMsg::SetUpdateRepo(v)),
    ))
    .width(Length::Fixed(300.0));

    blocks.push(row_ctl(
        c,
        "Update repository",
        Some("GitHub repository (owner/repo) whose latest GitHub Release is checked for a newer Patchwork installer."),
        repo_input.into(),
    ));

    let check_label = if u.checking { "Checking…" } else { "Check for updates" };
    let mut check_row = iced::widget::Row::new().spacing(10).align_y(Alignment::Center);
    check_row = check_row.push(btn_icon(
        c,
        "refresh",
        Some(check_label),
        if u.checking { None } else { Some(smsg(SettingsMsg::CheckUpdates)) },
        ButtonKind::Primary,
    ));
    check_row = check_row.push(small(
        c,
        format!("Installed version: {}. Updates download in the background, install in place and restart Patchwork.", env!("CARGO_PKG_VERSION")),
    ));
    blocks.push(check_row.into());

    if let Some(ts) = u.last_checked {
        blocks.push(small(
            c,
            format!("Last checked: {} ({})", util::format_timestamp_time(ts), util::relative_time_now(ts)),
        ));
    }

    if u.checking {
        blocks.push(loading(c, "Checking GitHub releases…"));
    }

    match &u.result {
        None => {
            blocks.push(small(c, "No update check has run in this session."));
        }
        Some(Err(e)) => {
            blocks.push(error_box(c, e, Some(smsg(SettingsMsg::CheckUpdates))));
        }
        Some(Ok(None)) => {
            blocks.push(notice(
                c,
                BadgeKind::Success,
                format!("Patchwork {} is up to date.", env!("CARGO_PKG_VERSION")),
                None,
            ));
        }
        Some(Ok(Some(info))) => {
            let mut body = iced::widget::Column::new()
                .spacing(10)
                .width(Length::Fill)
                .push(
                    iced::widget::Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(icons::icon("download", 16.0, c.accent))
                        .push(text(format!("Patchwork {} is available", info.version)).size(14.5).color(c.text).font(SEMI))
                        .push(badge(c, "New", BadgeKind::Accent)),
                )
                .push(small(c, format!("You are running {}.", env!("CARGO_PKG_VERSION"))));
            if !info.notes.trim().is_empty() {
                body = body.push(small(c, "Release notes"));
                body = body.push(
                    container(common::markdown_view(c, &info.notes))
                        .width(Length::Fill)
                        .padding(10)
                        .style(move |_t| iced::widget::container::Style {
                            background: Some(Background::Color(cc.elevated)),
                            border: Border { color: cc.border, width: 1.0, radius: 7.0.into() },
                            ..iced::widget::container::Style::default()
                        }),
                );
            }
            let has_asset = info.asset_url.is_some() && info.asset_name.is_some();
            match (&info.asset_url, &info.asset_name) {
                (Some(_), Some(name)) => body = body.push(small(c, format!("Installer asset: {name}"))),
                _ => body = body.push(small(
                    c,
                    "This release has no installer asset attached. Open the release page to download it manually.",
                )),
            }
            let busy = u.downloading || u.installing;
            let update_label = if u.downloading {
                "Downloading…"
            } else if u.installing {
                "Starting update…"
            } else {
                "Update and restart"
            };
            let mut actions = iced::widget::Row::new().spacing(8).align_y(Alignment::Center);
            actions = actions.push(btn_icon(
                c,
                "download",
                Some(update_label),
                if has_asset && !busy { Some(smsg(SettingsMsg::InstallUpdate)) } else { None },
                ButtonKind::Primary,
            ));
            actions = actions.push(btn_icon(
                c,
                "external",
                Some("Open release page"),
                Some(smsg(SettingsMsg::OpenReleasePage)),
                ButtonKind::Secondary,
            ));
            body = body.push(actions);
            if u.downloading {
                body = body.push(loading(c, "Downloading the update from GitHub…"));
            } else if u.installing {
                body = body.push(loading(c, "Starting the installer. Patchwork will restart…"));
            }
            if u.downloaded_path.is_some() && !busy {
                body = body.push(notice(
                    c,
                    BadgeKind::Success,
                    "The update package is ready. Press Update and restart to apply it.",
                    None,
                ));
            }
            blocks.push(subbox(c, body));
        }
    }

    card_column(vec![panel(
        c,
        "Application updates",
        Some("Patchwork checks the release feed of the configured GitHub repository and offers a newer installer when one exists."),
        blocks,
    )])
}

// ---------- About, data & diagnostics ----------

fn about_section<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let cc = *c;

    let head = iced::widget::Row::new()
        .spacing(14)
        .align_y(Alignment::Center)
        .push(common::brand_logo_for(c.is_dark, 46.0))
        .push(
            iced::widget::Column::new()
                .spacing(4)
                .push(
                    iced::widget::Row::new()
                        .spacing(8)
                        .align_y(Alignment::Center)
                        .push(h1(c, "Patchwork"))
                        .push(badge(c, format!("v{}", env!("CARGO_PKG_VERSION")), BadgeKind::Accent)),
                )
                .push(muted(c, "A native Windows GitHub client and local Git development platform.")),
        );
    let about = card_pad(c, head);

    let facts = iced::widget::Row::new()
        .spacing(32)
        .push(kv(c, "Version", env!("CARGO_PKG_VERSION")))
        .push(kv(c, "License", "GNU AGPL-3.0"))
        .push(kv(c, "Built with", "Rust · Iced · Tokio · SQLite"));
    let links = iced::widget::Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(btn_icon(
            c,
            "fa-graduation-cap",
            Some("Show welcome tour"),
            Some(Message::Tutorial(TutorialMsg::Open)),
            ButtonKind::Secondary,
        ))
        .push(btn_icon(
            c,
            "file",
            Some("View license"),
            Some(smsg(SettingsMsg::OpenLicense)),
            ButtonKind::Secondary,
        ))
        .push(btn_icon(
            c,
            "book",
            Some("Open documentation"),
            Some(smsg(SettingsMsg::OpenDocs)),
            ButtonKind::Secondary,
        ))
        .push(btn_icon(
            c,
            "external",
            Some("Source code"),
            Some(Message::OpenUrl("https://github.com/Plutonium-Workshop/patchwork".into())),
            ButtonKind::Secondary,
        ));
    let about_panel = panel(
        c,
        "About Patchwork",
        None,
        vec![
            facts.into(),
            links.into(),
            small(
                c,
                "Patchwork is free software under the GNU Affero General Public License v3.0. It comes with no warranty. The bundled license opens in the built-in editor.",
            ),
        ],
    );

    let data_dir = util::data_dir();
    let db_path = util::db_path();
    let data_str = data_dir.to_string_lossy().into_owned();
    let db_str = db_path.to_string_lossy().into_owned();
    let cache = app.settings_ui.cache_size;

    let folder_row = iced::widget::Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(container(mono_box(c, &data_str)).width(Length::Fill))
        .push(btn_icon(
            c,
            "copy",
            None,
            Some(Message::Command(CommandId::CopyText("data folder path".into(), data_str.clone()))),
            ButtonKind::Secondary,
        ))
        .push(btn_icon(
            c,
            "folder-open",
            Some("Open folder"),
            Some(Message::OpenUrl(file_url(&data_dir))),
            ButtonKind::Secondary,
        ));

    let cache_row = iced::widget::Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(
            iced::widget::Column::new()
                .spacing(2)
                .width(Length::Fill)
                .push(text("Cached API responses".to_string()).size(13.5).color(c.text).font(SEMI))
                .push(small(
                    c,
                    "ETag-based GitHub API responses stored in the local database to reduce rate-limit use. Clearing the cache does not sign you out.",
                )),
        )
        .push(badge(
            c,
            format!("{} cached {}", cache, util::pluralize(cache, "response", "responses")),
            BadgeKind::Neutral,
        ))
        .push(btn_icon(
            c,
            "trash",
            Some("Clear cache"),
            Some(smsg(SettingsMsg::ClearHttpCache)),
            ButtonKind::Secondary,
        ));

    let diag_text = app.diagnostics_text();
    let diag_block = container(text(diag_text).size(12.0).color(c.text).font(MONO))
        .width(Length::Fill)
        .padding(10)
        .style(move |_t| iced::widget::container::Style {
            background: Some(Background::Color(cc.input_bg)),
            border: Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..iced::widget::container::Style::default()
        });

    let data_panel = panel(
        c,
        "Data, cache and diagnostics",
        Some("Where Patchwork keeps its data and what it can tell you about the current session. Diagnostics never include tokens."),
        vec![
            row_stack(c, "Application data folder", Some("Settings, saved local repositories, workspaces and cached API responses are stored here."), folder_row.into()),
            row_stack(c, "Database file", Some("Local SQLite database. To restore remote access, sign in again with the token in Windows Credential Manager."), mono_box(c, &db_str)),
            cache_row.into(),
            row_stack(
                c,
                "Diagnostics",
                Some("Versions, active theme, remaining GitHub API rate limit, active repository and terminal count."),
                iced::widget::Column::new()
                    .spacing(8)
                    .width(Length::Fill)
                    .push(diag_block)
                    .push(
                        iced::widget::Row::new()
                            .spacing(8)
                            .align_y(Alignment::Center)
                            .push(btn_icon(
                                c,
                                "copy",
                                Some("Copy diagnostics"),
                                Some(smsg(SettingsMsg::CopyDiagnostics)),
                                ButtonKind::Secondary,
                            ))
                            .push(small(c, "Copies the text above to the clipboard.")),
                    )
                    .into(),
            ),
        ],
    );

    let mut col = iced::widget::Column::new().spacing(16).width(Length::Fill);
    col = col.push(about);
    col = col.push(about_panel);
    col = col.push(data_panel);
    col.into()
}
