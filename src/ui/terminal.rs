//! Integrated terminal view: session tabs and a VT100 screen renderer.
//!
//! Keyboard input is routed by `App::handle_keyboard` (`src/update/mod.rs`) whenever
//! `app.terminal_ui.focused` is true and the current route is `Route::Terminal`.
//! Clicking a session tab or the terminal canvas sends `TerminalMsg::Focus(id)` to
//! capture the keyboard; `TerminalMsg::Blur` (or Ctrl+Shift+Escape) releases it.

use crate::app::App;
use crate::message::Message;
use crate::state::{CommandId, TerminalMsg};
use crate::terminal::TerminalSession;
use crate::theme::Colors;
use crate::ui::common::{self, icons, text, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::widget::{button, container, mouse_area, Column, Row};
use iced::{Alignment, Color, Length};

/// Entry point for `Route::Terminal`.
pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let sessions = &app.terminals.sessions;
    let active_id = app.terminal_ui.active;
    let focused = app.terminal_ui.focused;

    // Working folder: live session cwd, else the pending terminal cwd, else local repo.
    let cwd = active_id
        .and_then(|id| app.terminals.get(id))
        .map(|s| s.cwd.clone())
        .or_else(|| app.local.current.as_ref().map(|r| r.path.clone()))
        .unwrap_or_else(|| app.terminal_ui.cwd.clone());
    let cwd_text = cwd.display().to_string();

    let subtitle = format!("Working folder: {cwd_text}");
    let actions = vec![
        common::btn_icon(
            c,
            "plus",
            Some("New terminal"),
            Some(Message::TerminalUi(TerminalMsg::NewInCwd)),
            ButtonKind::Primary,
        ),
        common::btn_icon(
            c,
            "search",
            Some("Search scrollback"),
            Some(Message::TerminalUi(TerminalMsg::ToggleSearch)),
            if app.terminal_ui.search_open { ButtonKind::Subtle } else { ButtonKind::Secondary },
        ),
        common::btn_icon(
            c,
            "chevron-down",
            Some("All shells"),
            Some(Message::TerminalUi(TerminalMsg::ToggleShellMenu)),
            ButtonKind::Secondary,
        ),
    ];

    let mut content = Column::new().spacing(12).width(Length::Fill);

    // ---------- Shell picker (every entry is a shell found on this machine) ----------
    if app.terminal_ui.show_shells {
        let shells = crate::terminal::available_shells();
        let mut list = Column::new().spacing(8);
        if shells.is_empty() {
            list = list.push(common::error_box(c, "No supported shell was found on this computer.", None));
        } else {
            let mut row_w = Row::new().spacing(8).align_y(Alignment::Center);
            for spec in shells {
                row_w = row_w.push(common::btn_sm(
                    c,
                    &spec.label,
                    Some(Message::TerminalUi(TerminalMsg::NewWithShell(spec.program.clone()))),
                    ButtonKind::Secondary,
                ));
            }
            list = list.push(row_w);
            list = list.push(common::small(
                c,
                format!("Each shell starts a new session in {}. The configured default shell is shown in Settings → Terminal.", cwd_text),
            ));
        }
        content = content.push(common::section(c, "Available shells", None, list.into()));
    }

    if sessions.is_empty() {
        let mut box_col = Column::new().spacing(12).align_x(Alignment::Center);
        box_col = box_col.push(common::empty(
            c,
            "terminal",
            "No terminal sessions",
            "A terminal runs your configured shell in the repository folder. Start PowerShell, Windows PowerShell, Command Prompt or Git Bash depending on what is installed.",
        ));
        box_col = box_col.push(common::btn_icon(
            c,
            "plus",
            Some("New terminal"),
            Some(Message::TerminalUi(TerminalMsg::NewInCwd)),
            ButtonKind::Primary,
        ));
        content = content.push(common::card(c, box_col));
        return common::page(c, "Terminal", Some(&subtitle), actions, content.into());
    }

    // ---------- Session tabs ----------
    let mut tabs_row = Row::new().spacing(4).align_y(Alignment::Center);
    for s in sessions {
        let is_active = active_id == Some(s.id);
        let alive = s.is_alive();
        let cc = *c;
        let tab_label = format!("{}  ·  {}", s.title, short_dir(&s.cwd));
        let label = if alive { tab_label } else { format!("{tab_label} (exited)") };
        let tab = button(text(label).size(12.5).color(if is_active { c.text } else { c.text_secondary }))
        .padding([6, 10])
        .style(move |t, st| style::pill_button(&cc, is_active)(t, st))
        .on_press(Message::TerminalUi(TerminalMsg::Select(s.id)));
        tabs_row = tabs_row.push(tab);
        tabs_row = tabs_row.push(common::icon_btn(
            c,
            "x",
            Some(Message::TerminalUi(TerminalMsg::Close(s.id))),
            ButtonKind::Ghost,
        ));
        tabs_row = tabs_row.push(common::gap(4.0, 0.0));
    }
    content = content.push(tabs_row);

    // ---------- Scrollback search ----------
    if app.terminal_ui.search_open {
        let hit_count = app.terminal_ui.search_results.len();
        let count_label = if app.terminal_ui.search_query.trim().is_empty() {
            "Type to search scrollback and visible output".to_string()
        } else if hit_count == 0 {
            "No matches".to_string()
        } else {
            format!("{} of {} match{}", app.terminal_ui.search_index + 1, hit_count, if hit_count == 1 { "" } else { "es" })
        };
        let bar = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("search", 14.0, c.text_muted))
            .push(container(common::input(c, "Search scrollback", &app.terminal_ui.search_query, |v| {
                Message::TerminalUi(TerminalMsg::SearchQuery(v))
            })).width(Length::FillPortion(1)))
            .push(common::small(c, count_label))
            .push(common::btn_sm(c, "Previous", if hit_count > 0 { Some(Message::TerminalUi(TerminalMsg::SearchPrev)) } else { None }, ButtonKind::Secondary))
            .push(common::btn_sm(c, "Next", if hit_count > 0 { Some(Message::TerminalUi(TerminalMsg::SearchNext)) } else { None }, ButtonKind::Secondary))
            .push(common::btn_sm(c, "Close", Some(Message::TerminalUi(TerminalMsg::CloseSearch)), ButtonKind::Ghost));
        let mut panel = Column::new().spacing(6).width(Length::Fill).push(bar);
        if hit_count > 0 {
            let mut list: Column<'_, Message> = Column::new().spacing(3).width(Length::Fill);
            let start = app.terminal_ui.search_index.saturating_sub(6);
            let end = (start + 12).min(hit_count);
            for (idx, (line_no, line_text)) in app.terminal_ui.search_results[start..end].iter().enumerate() {
                let active = start + idx == app.terminal_ui.search_index;
                let mut hit = Row::new().spacing(8).align_y(Alignment::Center);
                if active {
                    hit = hit.push(common::badge(c, "Current", BadgeKind::Accent));
                }
                hit = hit.push(common::mono(c, format!("L{line_no}"), 11.5));
                hit = hit.push(
                    container(text(line_text.clone()).size(12).color(if active { c.text } else { c.text_secondary }).font(common::MONO))
                        .width(Length::Fill)
                        .clip(true),
                );
                hit = hit.push(common::btn_sm(
                    c,
                    "Copy",
                    Some(Message::Command(CommandId::CopyText(format!("line {line_no}"), line_text.clone()))),
                    ButtonKind::Ghost,
                ));
                list = list.push(hit);
            }
            if hit_count > 12 {
                list = list.push(common::small(c, format!("Showing matches {}-{} of {hit_count}. Use Next and Previous to move through results.", start + 1, end)));
            }
            panel = panel.push(list);
        }
        content = content.push(common::card(c, panel));
    }

    // ---------- Active session ----------
    let active: Option<&TerminalSession> = active_id.and_then(|id| app.terminals.get(id));
    let Some(session) = active else {
        content = content.push(common::card(
            c,
            common::muted(c, "No session is selected. Pick a session tab above or start a new terminal."),
        ));
        return common::page(c, "Terminal", Some(&subtitle), actions, content.into());
    };

    let alive = session.is_alive();
    let idle_cursor = session.with_screen(|sc| sc.hide_cursor());
    let cursor_pos = session.with_screen(|sc| sc.cursor_position());
    let (rows, cols) = session.with_screen(|sc| sc.size());
    let screen_text = session.with_screen(|sc| sc.contents());
    let cc = *c;
    let font_size = app.settings.terminal_font_size.clamp(9.0, 26.0);
    let selection = app.terminal_ui.selection;
    let session_id = session.id;
    let canvas: El<'_> = session.with_screen(|sc| render_screen(&cc, sc, font_size, session_id, selection));

    let canvas = container(mouse_area(canvas).on_press(Message::TerminalUi(TerminalMsg::Focus(session.id))))
        .width(Length::Fill)
        .padding(10)
        .style(move |_t| container::Style {
            background: Some(iced::Background::Color(term_bg(&cc))),
            border: iced::Border {
                color: if focused { cc.accent } else { cc.border_strong },
                width: if focused { 1.5 } else { 1.0 },
                radius: 8.0.into(),
            },
            ..container::Style::default()
        });

    content = content.push(canvas);

    // ---------- Status / control bar ----------
    let state_badge = if alive {
        common::badge(c, "Running", BadgeKind::Success)
    } else {
        common::badge(c, "Exited", BadgeKind::Neutral)
    };
    let cursor_note = if idle_cursor {
        "Cursor hidden by the running program.".to_string()
    } else {
        format!("Cursor at row {}, column {}", cursor_pos.0 + 1, cursor_pos.1 + 1)
    };

    let mut bar = Row::new().spacing(10).align_y(Alignment::Center);
    bar = bar.push(state_badge);
    bar = bar.push(common::mono(c, session.shell.clone(), 12.5));
    bar = bar.push(common::small(c, format!("{cols} × {rows}")));
    bar = bar.push(common::small(c, cursor_note));
    bar = bar.push(common::hfill());

    if focused {
        bar = bar.push(common::btn_sm(
            c,
            "Release keyboard",
            Some(Message::TerminalUi(TerminalMsg::Blur)),
            ButtonKind::Secondary,
        ));
    } else {
        bar = bar.push(common::btn_sm(
            c,
            "Focus terminal",
            Some(Message::TerminalUi(TerminalMsg::Focus(session.id))),
            ButtonKind::Secondary,
        ));
    }
    if selection.is_some() {
        bar = bar.push(common::btn_icon(
            c,
            "copy",
            Some("Copy selection"),
            Some(Message::TerminalUi(TerminalMsg::CopySelection)),
            ButtonKind::Primary,
        ));
        bar = bar.push(common::btn_sm(c, "Clear selection", Some(Message::TerminalUi(TerminalMsg::ClearSelection)), ButtonKind::Ghost));
    }
    if !screen_text.trim().is_empty() {
        bar = bar.push(common::btn_icon(
            c,
            "copy",
            Some("Copy screen"),
            Some(Message::Command(CommandId::CopyText("terminal screen".into(), screen_text.clone()))),
            ButtonKind::Secondary,
        ));
    }
    if !alive {
        bar = bar.push(common::btn_sm(
            c,
            "Close session",
            Some(Message::TerminalUi(TerminalMsg::Close(session.id))),
            ButtonKind::Danger,
        ));
    }
    content = content.push(bar);

    // ---------- Keyboard routing hint ----------
    let hint = if !alive {
        "This shell process has ended. Start a new terminal to continue working.".to_string()
    } else if focused {
        "Keyboard captured: keystrokes go to this terminal. Ctrl+Shift+C copies the selected rows (or screen), Ctrl+Shift+V pastes, Ctrl+Shift+F searches scrollback, Ctrl+Shift+Escape releases the keyboard. Click one row, then another, to select lines.".to_string()
    } else {
        "Click the terminal canvas or a session tab to capture the keyboard. Click one row then another to select lines for copying. Ctrl+Shift+F searches scrollback. Input is sent only while this Terminal screen is open.".to_string()
    };
    content = content.push(common::small(c, hint));

    common::page(c, "Terminal", Some(&subtitle), actions, content.into())
}

fn short_dir(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

/// Terminal canvas background.
fn term_bg(c: &Colors) -> Color {
    if c.is_dark {
        Color::from_rgb8(9, 12, 13)
    } else {
        c.input_bg
    }
}

fn default_fg(c: &Colors) -> Color {
    if c.is_dark {
        Color::from_rgb8(216, 222, 220)
    } else {
        c.text
    }
}

/// Converts a `vt100` color to an `iced` color, falling back to the terminal defaults.
fn vt_color(value: vt100::Color, default: Color) -> Color {
    match value {
        vt100::Color::Default => default,
        vt100::Color::Idx(i) => ansi_color(i),
        vt100::Color::Rgb(r, g, b) => Color::from_rgb8(r, g, b),
    }
}

/// Standard 16 ANSI colors, the 6×6×6 color cube and the 24-step grayscale ramp.
fn ansi_color(i: u8) -> Color {
    const BASE: [(u8, u8, u8); 16] = [
        (12, 14, 16),
        (205, 49, 49),
        (13, 188, 121),
        (208, 156, 40),
        (36, 114, 200),
        (188, 63, 188),
        (17, 168, 205),
        (204, 204, 204),
        (118, 118, 118),
        (241, 76, 76),
        (35, 209, 139),
        (245, 190, 60),
        (59, 142, 234),
        (214, 112, 214),
        (41, 184, 219),
        (255, 255, 255),
    ];
    match i {
        0..=15 => {
            let (r, g, b) = BASE[i as usize];
            Color::from_rgb8(r, g, b)
        }
        16..=231 => {
            let n = i - 16;
            let step = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Color::from_rgb8(step(n / 36), step((n % 36) / 6), step(n % 6))
        }
        232..=255 => {
            let v = 8 + (i - 232).saturating_mul(10);
            Color::from_rgb8(v, v, v)
        }
    }
}

type Run = (String, Color, Color); // (text, foreground, background)

/// Renders the visible screen grid of `screen` as rows of colored monospace runs.
/// The cell under the cursor is drawn as a solid accent block unless the program
/// hid the cursor. Clicking the canvas is wired by the caller to `TerminalMsg::Focus`.
fn render_screen<'a>(
    c: &Colors,
    screen: &vt100::Screen,
    font_size: f32,
    session_id: u64,
    selection: Option<(u16, u16)>,
) -> El<'a> {
    let (rows, cols) = screen.size();
    let (cur_row, cur_col) = screen.cursor_position();
    let hide_cursor = screen.hide_cursor();
    let fg_default = default_fg(c);
    let bg_default = term_bg(c);
    let cursor_bg = c.accent;
    let cursor_fg = bg_default;
    let sel_bg = c.selection;
    let sel_range = selection.map(|(a, b)| (a.min(b), a.max(b)));

    let mut grid = Column::new().spacing(0).width(Length::Fill);

    for r in 0..rows {
        let row_selected = sel_range.map(|(a, b)| r >= a && r <= b).unwrap_or(false);
        let mut runs: Vec<Run> = Vec::new();
        for col in 0..cols {
            let cell = screen.cell(r, col);
            let mut chars = cell.map(|cl| cl.contents()).filter(|s| !s.is_empty()).unwrap_or_else(|| " ".to_string());
            let mut fg = cell.map(|cl| vt_color(cl.fgcolor(), fg_default)).unwrap_or(fg_default);
            let mut bg = cell.map(|cl| vt_color(cl.bgcolor(), bg_default)).unwrap_or(bg_default);
            if cell.map(|cl| cl.inverse()).unwrap_or(false) {
                std::mem::swap(&mut fg, &mut bg);
            }
            if row_selected {
                bg = sel_bg;
            }
            if !hide_cursor && r == cur_row && col == cur_col {
                fg = cursor_fg;
                bg = cursor_bg;
                if chars.trim().is_empty() {
                    chars = " ".to_string();
                }
            }
            if let Some(last) = runs.last_mut() {
                if last.1 == fg && last.2 == bg {
                    last.0.push_str(&chars);
                    continue;
                }
            }
            runs.push((chars, fg, bg));
        }

        let mut row_widget = Row::new().spacing(0).align_y(Alignment::Center);
        for (txt, fg, bg) in runs {
            let glyphs = text(txt).size(font_size).font(common::MONO).color(fg);
            if bg != bg_default {
                row_widget = row_widget.push(container(glyphs).padding(0).style(move |_t| container::Style {
                    background: Some(iced::Background::Color(bg)),
                    ..container::Style::default()
                }));
            } else {
                row_widget = row_widget.push(glyphs);
            }
        }
        let row_el: El<'a> = row_widget.into();
        let row_el: El<'a> = mouse_area(row_el)
            .on_press(Message::TerminalUi(TerminalMsg::SelectRow { session: session_id, row: r }))
            .into();
        grid = grid.push(row_el);
    }

    grid.into()
}

