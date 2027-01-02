//! Integrated code editor screen: multiple open files, real editing, find/replace,
//! syntax-highlighted read-only preview and save to disk or GitHub.

use crate::app::App;
use crate::message::Message;
use crate::state::{EditorMsg, LocalMsg, OpenFile};
use crate::syntax;
use crate::ui::common::{self, icons, text, El};
use crate::ui::style::{self, BadgeKind, ButtonKind};
use iced::font::Weight;
use iced::widget::{button, container, text_editor, Column, Row};
use iced::{Alignment, Font, Length};

const PREVIEW_MAX_BYTES: usize = 200_000;
const PREVIEW_MAX_LINES: usize = 600;

const SEMIBOLD: Font = Font { weight: Weight::Semibold, ..Font::DEFAULT };

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let active = app.editor.active_file();

    let subtitle: String = match active {
        Some(f) => match (&f.path, &f.remote) {
            (Some(p), _) => p.display().to_string(),
            (None, Some(t)) => format!("{}/{} · {} · {}", t.owner, t.repo, t.branch, t.path),
            _ => f.title.clone(),
        },
        None => "No file open".to_string(),
    };

    let can_save = active.map(|f| f.is_dirty() && !f.loading && !app.editor.saving).unwrap_or(false);
    let can_save_all = app.editor.files.iter().any(|f| f.is_dirty() && !f.loading) && !app.editor.saving;
    let is_markdown = active.map(is_markdown_file).unwrap_or(false);
    // Material 3 page heading: title and supporting line, then one action row that fits
    // beside the widest sidebar.
    let title_row = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .push(common::h1(c, "Editor"))
        .push(text(subtitle).size(12.5).color(c.text_secondary).width(Length::Fill))
        .push(common::small(c, format!("{} open", app.editor.files.len())));
    let mut actions = Row::new().spacing(6).align_y(Alignment::Center);
    actions = actions.push(common::btn_icon_sm(c, "plus", "Open file", Some(Message::Editor(EditorMsg::OpenDialog)), ButtonKind::Primary));
    actions = actions.push(common::btn_icon_sm(
        c,
        "save",
        "Save",
        if can_save { Some(Message::Editor(EditorMsg::SaveActive)) } else { None },
        ButtonKind::Secondary,
    ));
    actions = actions.push(common::btn_icon_sm(
        c,
        "save",
        "Save all",
        if can_save_all { Some(Message::Editor(EditorMsg::SaveAll)) } else { None },
        ButtonKind::Secondary,
    ));
    actions = actions.push(common::btn_icon_sm(
        c,
        "search",
        "Find",
        Some(Message::Editor(EditorMsg::ToggleFind)),
        if app.editor.find_open { ButtonKind::Subtle } else { ButtonKind::Ghost },
    ));
    actions = actions.push(common::btn_icon_sm(
        c,
        "arrow-right",
        "Go to line",
        active.map(|_| Message::Editor(EditorMsg::ToggleGoto)),
        if app.editor.goto_open { ButtonKind::Subtle } else { ButtonKind::Ghost },
    ));
    if is_markdown {
        actions = actions.push(common::btn_icon_sm(
            c,
            "eye",
            if app.editor.markdown_preview { "Source preview" } else { "Markdown preview" },
            Some(Message::Editor(EditorMsg::ToggleMarkdownPreview)),
            if app.editor.markdown_preview { ButtonKind::Subtle } else { ButtonKind::Ghost },
        ));
    }
    actions = actions.push(common::btn_icon_sm(
        c,
        "refresh",
        "Reload",
        active.map(|_| Message::Editor(EditorMsg::ReloadActive)),
        ButtonKind::Ghost,
    ));
    if app.local.current.is_some() {
        actions = actions.push(common::btn_icon_sm(
            c,
            "external",
            "External editor",
            Some(Message::Local(LocalMsg::OpenInEditor)),
            ButtonKind::Ghost,
        ));
    }
    let head = Column::new().spacing(8).width(Length::Fill).push(title_row).push(actions);

    let body = Row::new()
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(sidebar(app))
        .push(main_area(app));

    Column::new()
        .spacing(0)
        .push(container(head).padding(iced::Padding { top: 16.0, right: 24.0, bottom: 8.0, left: 24.0 }).width(Length::Fill))
        .push(container(body).padding(iced::Padding { top: 8.0, right: 20.0, bottom: 20.0, left: 20.0 }).width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

// ---------- Left panel: open files ----------

fn sidebar(app: &App) -> El<'_> {
    let c = &app.colors;
    let cc = *c;
    let mut col = Column::new().spacing(4).width(Length::Fill);

    col = col.push(
        Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(icons::icon("edit", 14.0, c.text_secondary))
            .push(text("Open files".to_string()).size(11.5).color(c.text_muted).font(SEMIBOLD)),
    );

    if app.editor.files.is_empty() {
        col = col.push(container(common::small(
            c,
            "No open files. Use Open file, or open a file from a repository or the local repo.",
        )).padding([6, 0]));
    }

    for file in &app.editor.files {
        let active = app.editor.active == Some(file.id);
        let dirty = file.is_dirty();
        let mut inner = Row::new().spacing(6).align_y(Alignment::Center);
        inner = inner.push(icons::icon(if file.remote.is_some() { "globe" } else { "file" }, 13.0, if active { c.accent } else { c.text_secondary }));
        let title = text(file.title.clone()).size(13).color(if active { c.text } else { c.text_secondary });
        inner = inner.push(container(title).width(Length::Fill));
        if file.loading {
            inner = inner.push(common::small(c, "…"));
        } else if dirty {
            inner = inner.push(text("●".to_string()).size(11).color(c.warning));
        }
        let row_btn = button(inner)
            .padding([6, 8])
            .width(Length::Fill)
            .style(move |_t, s| style::nav_item(&cc, active)(_t, s))
            .on_press(Message::Editor(EditorMsg::Select(file.id)));
        let close_btn = common::icon_btn(c, "x", Some(Message::Editor(EditorMsg::Close(file.id))), ButtonKind::Ghost);
        col = col.push(Row::new().spacing(2).align_y(Alignment::Center).push(container(row_btn).width(Length::Fill)).push(close_btn));
    }

    if let Some(cur) = &app.local.current {
        col = col.push(common::gap(0.0, 8.0));
        col = col.push(text("Local repository".to_string()).size(11.5).color(c.text_muted).font(SEMIBOLD));
        col = col.push(
            container(Column::new().spacing(3).push(common::body(c, cur.name.clone())).push(common::small(c, cur.path.display().to_string()))).padding([6, 0]),
        );
        col = col.push(common::btn_icon(c, "external", Some("Open repository externally"), Some(Message::Local(LocalMsg::OpenInEditor)), ButtonKind::Ghost));
    }

    container(common::scroll(c, col))
        .width(Length::Fixed(240.0))
        .height(Length::Fill)
        .padding(12)
        .style(move |_t| style::card(&cc))
        .into()
}

// ---------- Main panel ----------

fn main_area(app: &App) -> El<'_> {
    let c = &app.colors;
    let Some(file) = app.editor.active_file() else {
        let mut col = Column::new().spacing(10).align_x(Alignment::Center);
        col = col.push(common::empty(
            c,
            "edit",
            "No file open",
            "Open a file from disk, pick one from the repository file view, or open a local repository to start editing.",
        ));
        col = col.push(common::btn_icon(c, "plus", Some("Open file"), Some(Message::Editor(EditorMsg::OpenDialog)), ButtonKind::Primary));
        if let Some(cur) = &app.local.current {
            col = col.push(common::small(c, format!("Local repository: {} ({})", cur.name, cur.path.display())));
            col = col.push(common::btn_icon(
                c,
                "external",
                Some("Open repo in external editor"),
                Some(Message::Local(LocalMsg::OpenInEditor)),
                ButtonKind::Secondary,
            ));
        }
        return container(col).width(Length::Fill).height(Length::Fill).center_x(Length::Fill).center_y(Length::Fill).into();
    };

    let mut col = Column::new().spacing(10).width(Length::Fill).height(Length::Fill);

    // File tabs
    let tabs: Vec<(String, bool, Message)> = app
        .editor
        .files
        .iter()
        .map(|f| {
            let label = if f.is_dirty() { format!("● {}", f.title) } else { f.title.clone() };
            (label, app.editor.active == Some(f.id), Message::Editor(EditorMsg::Select(f.id)))
        })
        .collect();
    col = col.push(common::tabs(c, tabs));

    // Title + state badges + close
    let mut title_row = Row::new().spacing(8).align_y(Alignment::Center);
    title_row = title_row.push(icons::icon("file", 15.0, c.text_secondary));
    title_row = title_row.push(common::h2(c, file.title.clone()));
    if file.loading {
        title_row = title_row.push(common::badge(c, "Loading", BadgeKind::Neutral));
    } else if file.is_dirty() {
        title_row = title_row.push(common::badge(c, "Unsaved changes", BadgeKind::Warning));
    } else {
        title_row = title_row.push(common::badge(c, "Saved", BadgeKind::Success));
    }
    if app.editor.saving {
        title_row = title_row.push(common::badge(c, "Saving…", BadgeKind::Accent));
    }
    title_row = title_row.push(common::hfill());
    if let Some(p) = &file.path {
        title_row = title_row.push(common::small(c, p.display().to_string()));
    }
    title_row = title_row.push(common::icon_btn(c, "x", Some(Message::Editor(EditorMsg::Close(file.id))), ButtonKind::Ghost));
    col = col.push(container(title_row).padding([4, 0]).width(Length::Fill));

    // Remote target banner
    if let Some(t) = &file.remote {
        let accent = c.accent;
        let soft = c.accent_soft;
        let banner = Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(icons::icon("globe", 14.0, accent))
            .push(common::body(c, format!("{}/{} · branch {} · {}", t.owner, t.repo, t.branch, t.path)))
            .push(common::hfill())
            .push(common::small(c, format!("Saving commits with message \"Update {} from Patchwork\"", t.path)));
        col = col.push(
            container(banner)
                .padding(10)
                .width(Length::Fill)
                .style(move |_t| iced::widget::container::Style {
                    background: Some(iced::Background::Color(soft)),
                    border: iced::Border { color: accent, width: 1.0, radius: 7.0.into() },
                    ..iced::widget::container::Style::default()
                }),
        );
    }

    if file.loading {
        col = col.push(common::loading(c, "Loading file…"));
        return col.into();
    }
    if let Some(err) = &file.error {
        let retry = if file.path.is_some() || file.remote.is_some() { Some(Message::Editor(EditorMsg::ReloadActive)) } else { None };
        col = col.push(common::error_box(c, err, retry));
    }

    if app.editor.goto_open {
        col = col.push(goto_bar(app));
    }
    if app.editor.find_open {
        col = col.push(find_bar(app));
    }

    col = col.push(editor_pane(app, file));
    col = col.push(status_bar(app, file));

    col.into()
}

fn goto_bar(app: &App) -> El<'_> {
    let c = &app.colors;
    let cc = *c;
    let line_count = app.editor.active_file().map(|f| f.content.line_count()).unwrap_or(0);
    let row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("arrow-right", 14.0, c.text_muted))
        .push(common::small(c, format!("Line number (1–{})", line_count.max(1))))
        .push(container(common::input(c, "Line number", &app.editor.goto_line, |v| Message::Editor(EditorMsg::GotoLine(v)))).width(Length::Fixed(140.0)))
        .push(common::btn_sm(
            c,
            "Go",
            if app.editor.goto_line.trim().is_empty() { None } else { Some(Message::Editor(EditorMsg::GotoLineSubmit)) },
            ButtonKind::Primary,
        ))
        .push(common::btn_sm(c, "Done", Some(Message::Editor(EditorMsg::CloseGoto)), ButtonKind::Ghost));
    container(row)
        .padding(10)
        .width(Length::Fill)
        .style(move |_t| iced::widget::container::Style {
            background: Some(iced::Background::Color(cc.surface)),
            border: iced::Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..iced::widget::container::Style::default()
        })
        .into()
}

fn is_markdown_file(file: &OpenFile) -> bool {
    let hint = hint_for(file).to_ascii_lowercase();
    hint.ends_with(".md") || hint.ends_with(".markdown") || hint.ends_with(".mdx")
}

fn find_bar(app: &App) -> El<'_> {
    let c = &app.colors;
    let cc = *c;
    let count = app.editor.find_matches.len();
    let count_label = if app.editor.find_query.is_empty() {
        "Type to search in this file".to_string()
    } else if count == 0 {
        "No matches".to_string()
    } else {
        format!("{count} matching line{}", if count == 1 { "" } else { "s" })
    };
    let first = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("search", 14.0, c.text_muted))
        .push(container(common::input(c, "Find in file", &app.editor.find_query, |v| Message::Editor(EditorMsg::FindQuery(v)))).width(Length::FillPortion(1)))
        .push(container(common::input(c, "Replace with", &app.editor.replace_query, |v| Message::Editor(EditorMsg::ReplaceQuery(v)))).width(Length::FillPortion(1)))
        .push(common::btn_sm(
            c,
            "Replace all",
            if app.editor.find_query.is_empty() { None } else { Some(Message::Editor(EditorMsg::ReplaceAll)) },
            ButtonKind::Secondary,
        ))
        .push(common::btn_sm(c, "Done", Some(Message::Editor(EditorMsg::CloseFind)), ButtonKind::Ghost));
    let mut col = Column::new().spacing(6).push(first);
    let mut info = Row::new().spacing(8).align_y(Alignment::Center).push(common::small(c, count_label));
    if count > 0 {
        let lines: Vec<String> = app.editor.find_matches.iter().take(6).map(|(i, _)| format!("L{}", i + 1)).collect();
        info = info.push(common::small(c, format!("Lines: {}", lines.join(", "))));
    }
    col = col.push(info);
    if count > 0 {
        let mut list = Column::new().spacing(2);
        for (i, preview) in app.editor.find_matches.iter().take(4) {
            list = list.push(
                Row::new()
                    .spacing(8)
                    .push(common::small(c, format!("{}", i + 1)))
                    .push(text(preview.clone()).size(12).color(c.text_secondary).font(Font::MONOSPACE)),
            );
        }
        col = col.push(list);
    }
    container(col)
        .padding(10)
        .width(Length::Fill)
        .style(move |_t| iced::widget::container::Style {
            background: Some(iced::Background::Color(cc.surface)),
            border: iced::Border { color: cc.border, width: 1.0, radius: 7.0.into() },
            ..iced::widget::container::Style::default()
        })
        .into()
}

fn editor_pane<'a>(app: &'a App, file: &'a OpenFile) -> El<'a> {
    let c = &app.colors;
    let cc = *c;
    let font_size = app.settings.editor_font_size.clamp(10.0, 28.0);
    let mono = Font::with_name(crate::theme::FONT_MONO);
    let id = file.id;

    let wrap = if app.settings.editor_word_wrap {
        iced::widget::text::Wrapping::Word
    } else {
        iced::widget::text::Wrapping::None
    };
    let editor: El<'a> = text_editor(&file.content)
        .placeholder("Start typing…")
        .on_action(move |action| Message::Editor(EditorMsg::Action(id, action)))
        .wrapping(wrap)
        .padding(12)
        .size(font_size)
        .font(mono)
        .height(Length::Fill)
        .style(move |_t, _s| style::editor(&cc))
        .into();

    let right_label = if is_markdown_file(file) && app.editor.markdown_preview {
        "Markdown preview on the right (read-only)"
    } else {
        "Highlighted preview on the right (read-only)"
    };
    let toolbar = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("edit", 13.0, c.text_muted))
        .push(common::small(c, format!("Editable file on the left · {right_label}")))
        .push(common::hfill())
        .push(common::small(
            c,
            format!(
                "Font {:.0} · Tabs {} · Wrap {} · {}",
                font_size,
                app.settings.editor_tab_size,
                if app.settings.editor_word_wrap { "on" } else { "off" },
                syntax::language_name(&hint_for(file))
            ),
        ));

    let preview = preview_pane(app, file);
    let panes = Row::new()
        .spacing(10)
        .height(Length::Fill)
        .push(container(editor).width(Length::FillPortion(1)).height(Length::Fill).style(move |_t| style::card(&cc)))
        .push(container(preview).width(Length::FillPortion(1)).height(Length::Fill).style(move |_t| style::card(&cc)));

    Column::new()
        .spacing(6)
        .width(Length::Fill)
        .height(Length::Fill)
        .push(toolbar)
        .push(container(panes).height(Length::Fill).width(Length::Fill))
        .into()
}

fn hint_for(file: &OpenFile) -> String {
    if !file.syntax_hint.is_empty() {
        return file.syntax_hint.clone();
    }
    file.path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| file.title.clone())
}

fn preview_pane<'a>(app: &'a App, file: &'a OpenFile) -> El<'a> {
    let c = &app.colors;
    let font_size = (app.settings.editor_font_size - 1.0).clamp(9.0, 26.0);
    let mono = Font::with_name(crate::theme::FONT_MONO);
    let text_value = file.content.text();
    let hint = hint_for(file);

    let is_markdown = is_markdown_file(file);
    let markdown_mode = is_markdown && app.editor.markdown_preview;
    let head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("eye", 13.0, c.text_muted))
        .push(common::small(
            c,
            if markdown_mode {
                "Markdown preview".to_string()
            } else {
                format!("Highlighted preview · {}", syntax::language_name(&hint))
            },
        ))
        .push(common::hfill())
        .push(common::small(c, "Read-only"));

    let mut col = Column::new().spacing(6).padding(10).width(Length::Fill).push(head);
    if markdown_mode {
        if text_value.len() > PREVIEW_MAX_BYTES {
            col = col.push(common::small(
                c,
                format!("File is {} bytes; Markdown preview is limited to {} KB. Switch to Source preview or keep editing on the left.", text_value.len(), PREVIEW_MAX_BYTES / 1000),
            ));
            return col.into();
        }
        let doc = common::markdown_view(c, &text_value);
        col = col.push(common::scroll(c, container(doc).padding([2, 4]).width(Length::Fill)));
        return col.into();
    }

    if text_value.len() > PREVIEW_MAX_BYTES {
        col = col.push(common::small(
            c,
            format!(
                "File is {} bytes; syntax preview is limited to {} KB to stay responsive. Editing still works.",
                text_value.len(),
                PREVIEW_MAX_BYTES / 1000
            ),
        ));
        return col.into();
    }

    let lines = syntax::highlight_document(&text_value, &hint, c.is_dark);
    if lines.len() > PREVIEW_MAX_LINES {
        col = col.push(common::small(c, format!("Showing the first {PREVIEW_MAX_LINES} of {} lines.", lines.len())));
    }
    let show_numbers = app.settings.editor_show_line_numbers;
    let mut code = Column::new().spacing(0).width(Length::Fill);
    for (idx, spans) in lines.iter().take(PREVIEW_MAX_LINES).enumerate() {
        let mut line_row = Row::new().spacing(10).align_y(Alignment::Center);
        if show_numbers {
            line_row = line_row.push(
                container(text(format!("{:>4}", idx + 1)).size(font_size - 1.0).color(c.text_muted).font(mono))
                    .width(Length::Fixed(36.0))
                    .align_x(Alignment::End),
            );
        }
        let mut code_row = Row::new().spacing(0);
        if spans.is_empty() {
            code_row = code_row.push(text(" ".to_string()).size(font_size).font(mono));
        } else {
            for span in spans {
                code_row = code_row.push(text(span.text.clone()).size(font_size).color(span.color).font(mono));
            }
        }
        line_row = line_row.push(code_row);
        code = code.push(line_row);
    }
    col = col.push(common::scroll(c, code));
    col.into()
}

fn status_bar<'a>(app: &'a App, file: &'a OpenFile) -> El<'a> {
    let c = &app.colors;
    let value = file.content.text();
    let lines = if value.is_empty() { 0 } else { value.lines().count().max(1) };
    let chars = value.chars().count();
    let hint = hint_for(file);
    let saved = if file.is_dirty() { "Modified" } else { "No changes since last save" };
    let mut row = Row::new().spacing(12).align_y(Alignment::Center);
    row = row.push(common::small(c, syntax::language_name(&hint)));
    row = row.push(common::small(c, format!("{lines} line{}", if lines == 1 { "" } else { "s" })));
    row = row.push(common::small(c, format!("{chars} char{}", if chars == 1 { "" } else { "s" })));
    row = row.push(common::small(c, saved));
    if file.remote.is_some() {
        row = row.push(common::badge(c, "GitHub file", BadgeKind::Accent));
    } else if file.path.is_some() {
        row = row.push(common::badge(c, "Local file", BadgeKind::Neutral));
    }
    row = row.push(common::hfill());
    if app.editor.saving {
        row = row.push(common::small(c, "Saving…"));
    }
    if let Some((msg, at)) = &app.editor.status {
        if at.elapsed() < std::time::Duration::from_secs(8) {
            row = row.push(common::small(c, msg.clone()));
        }
    }
    container(row).padding([6, 10]).width(Length::Fill).into()
}
