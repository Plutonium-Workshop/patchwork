//! Global command palette overlay. Reads the filtered command list computed by
//! `App::filtered_palette` (same list used by keyboard navigation in
//! `src/update/mod.rs`), so the highlighted row always matches what Enter runs.

use crate::app::App;
use crate::message::Message;
use crate::state::PaletteMsg;
use crate::theme::Colors;
use crate::ui::common::{self, text, El};
use crate::ui::style;
use iced::widget::{button, container, mouse_area, scrollable, text_input, Column, Row};
use iced::{Alignment, Background, Border, Color, Length, Shadow};

/// Keycap plus action label used in the palette footer.
fn key_hint<'a>(c: &Colors, key: &str, action: &str) -> El<'a> {
    let cc = *c;
    let cap = container(text(key.to_string()).size(11.0).color(c.text_secondary).font(common::MONO))
        .padding([2, 7])
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.input_bg)),
            border: Border { color: cc.border, width: 1.0, radius: 6.0.into() },
            ..container::Style::default()
        });
    Row::new()
        .spacing(5)
        .align_y(Alignment::Center)
        .push(cap)
        .push(text(action.to_string()).size(11.5).color(c.text_secondary))
        .into()
}

/// Entry point used by the shell. Returns `None` when the palette is closed.
pub fn view(app: &App) -> Option<El<'_>> {
    // Keep drawing the palette for its short closing fade after it has been dismissed.
    let closing = !app.palette.open && app.anim.palette_closing.is_some();
    if !app.palette.open && !closing {
        return None;
    }
    let vis = common::palette_visibility();
    let c = &app.colors;
    let cc = *c;
    let entries = app.filtered_palette();
    let selected = app.palette.selected.min(entries.len().saturating_sub(1));

    // ---------- Search box ----------
    // No `on_submit` here: Enter is already handled globally while the palette is
    // open (`update_palette(PaletteMsg::Execute)`), and adding a second submit path
    // could execute the selected command twice.
    let placeholder = if app.palette.quick_open {
        "Quick open repositories, branches and settings…"
    } else {
        "Search commands, repositories, workspaces…"
    };
    let search: El<'_> = text_input(placeholder, app.palette.query.as_str())
        .id(text_input::Id::new("patchwork-palette-query"))
        .on_input(|v| Message::Palette(PaletteMsg::Query(v)))
        .padding([10, 14])
        .size(14)
        .style(move |_t, s| style::search_input(&cc)(_t, s))
        .into();
    let search_row: El<'_> = container(search).width(Length::Fill).into();

    // ---------- Results ----------
    let mut list = Column::new().spacing(3).width(Length::Fill);
    if entries.is_empty() {
        list = list.push(common::empty(
            c,
            "search",
            "No matching commands",
            "Try a different search, or clear the box to see every command.",
        ));
    }
    for (i, e) in entries.iter().enumerate() {
        let is_sel = i == selected;
        let icon_color = if is_sel { c.accent } else { c.text_secondary };
        let label_color = if is_sel { c.text } else { c.text_secondary };

        let mut row = Row::new()
            .spacing(10)
            .align_y(Alignment::Center)
            .push(common::icons::icon(e.icon, 15.0, icon_color))
            .push(text(e.label.clone()).size(13.5).color(label_color))
            .push(common::hfill());

        if !e.hint.is_empty() {
            let hint_box = container(text(e.hint.clone()).size(11.0).color(c.text_muted).font(common::MONO))
                .padding([2, 7])
                .style(move |_t| container::Style {
                    background: Some(Background::Color(cc.input_bg)),
                    border: Border { color: cc.border, width: 1.0, radius: 6.0.into() },
                    ..container::Style::default()
                });
            row = row.push(hint_box);
        }

        let btn = button(row)
            .width(Length::Fill)
            .padding([9, 12])
            .style(move |_t, status| {
                let bg = match status {
                    button::Status::Hovered => Some(if is_sel { Color { a: 0.24, ..cc.accent } } else { cc.hover }),
                    button::Status::Pressed => Some(if is_sel { Color { a: 0.32, ..cc.accent } } else { cc.active }),
                    _ => if is_sel { Some(cc.accent_soft) } else { None },
                };
                button::Style {
                    background: bg.map(Background::Color),
                    text_color: if is_sel { cc.text } else { cc.text_secondary },
                    border: Border { color: Color::TRANSPARENT, width: 0.0, radius: 24.0.into() },
                    shadow: Shadow::default(),
                }
            })
            .on_press(Message::Palette(PaletteMsg::ExecuteIndex(i)));
        list = list.push(btn);
    }

    let list_height = if entries.is_empty() { 210.0 } else { (entries.len() as f32 * 40.0 + 8.0).clamp(80.0, 420.0) };
    let results: El<'_> = scrollable(list)
        .height(Length::Fixed(list_height))
        .width(Length::Fill)
        .style(move |_t, _s| style::scrollable_style(&cc))
        .into();

    // ---------- Footer ----------
    let footer: El<'_> = Row::new()
        .spacing(12)
        .align_y(Alignment::Center)
        .push(key_hint(c, "↑↓", "Navigate"))
        .push(key_hint(c, "Enter", "Run"))
        .push(key_hint(c, "Esc", "Close"))
        .push(if app.palette.quick_open {
            key_hint(c, "Ctrl+K", "All commands")
        } else {
            key_hint(c, "Ctrl+P", "Quick open")
        })
        .push(common::hfill())
        .push(common::small(
            c,
            if entries.len() == 1 { "1 command".to_string() } else { format!("{} commands", entries.len()) },
        ))
        .into();

    let dialog = container(
        Column::new()
            .spacing(8)
            .width(Length::Fill)
            .push(search_row)
            .push(iced::widget::horizontal_rule(1).style(move |_t| style::rule_style(&cc)))
            .push(results)
            .push(iced::widget::horizontal_rule(1).style(move |_t| style::rule_style(&cc)))
            .push(footer),
    )
    .width(Length::Fixed(620.0))
    .padding(14)
    .style(move |_t| style::dialog(&cc));

    // Top-centered panel over a dimmed backdrop. Clicking the backdrop closes the
    // palette; the panel itself is wrapped in a mouse area that swallows the press
    // (re-selecting the current row is a no-op) so blank panel space does not close it.
    let panel = mouse_area(dialog).on_press(Message::Palette(PaletteMsg::Select(selected)));
    // While opening the panel eases down ~10 px into place as the backdrop fades in; closing
    // reverses both over a shorter time.
    let backdrop = container(panel)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding { top: 74.0 - (1.0 - vis) * 10.0, ..iced::Padding::ZERO })
        .align_x(Alignment::Center)
        .align_y(Alignment::Start)
        .style(move |_t| style::modal_backdrop_alpha(&cc, vis));
    let overlay: El<'_> = mouse_area(backdrop)
        .on_press(Message::Palette(PaletteMsg::Close))
        .into();

    Some(overlay)
}
