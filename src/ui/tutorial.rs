//! First-run welcome tour overlay. Shown after the first sign-in and whenever a guest
//! continues without an account; can be reopened from Dashboard, Settings, Commands or
//! the palette entry.

use crate::app::App;
use crate::message::Message;
use crate::state::{TutorialMsg, TUTORIAL_STEP_COUNT};
use crate::ui::common::*;
use crate::ui::style::{self, ButtonKind};
use iced::widget::text::Wrapping;
use iced::widget::{container, mouse_area, Column, Row, Space};
use iced::{Alignment, Background, Border, Color, Font, Length};

struct TourStep {
    icon: &'static str,
    title: &'static str,
    body: &'static str,
    tips: &'static [&'static str],
    guest_hint: Option<&'static str>,
}

const BOLD: Font = Font { weight: iced::font::Weight::Bold, ..Font::DEFAULT };
const SEMIBOLD: Font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };

const STEPS: [TourStep; TUTORIAL_STEP_COUNT] = [
    TourStep {
        icon: "fa-graduation-cap",
        title: "Welcome to Patchwork",
        body: "Patchwork brings GitHub and local Git into one desktop window. This short tour shows you where everything is and how to get started.",
        tips: &[
            "Use the sidebar on the left to move between sections.",
            "The top bar holds GitHub search, Commands, notifications and your account.",
            "You can reopen this tour at any time from Dashboard, Settings or Commands.",
        ],
        guest_hint: None,
    },
    TourStep {
        icon: "fa-table-columns",
        title: "Find your way around",
        body: "The sidebar groups screens by where you work: GitHub, Local, Tools and Cloudflare. The highlighted row shows where you are.",
        tips: &[
            "Press Ctrl+K or click Commands to jump to any screen or action.",
            "Press Ctrl+B to hide or show the sidebar.",
            "Press Ctrl+/ or open Commands to see every keyboard shortcut.",
        ],
        guest_hint: None,
    },
    TourStep {
        icon: "fa-folder-tree",
        title: "Work with GitHub",
        body: "Sign in with GitHub to browse repositories, issues, pull requests, Actions and notifications.",
        tips: &[
            "Repositories lists your projects, starred repositories, Explore search and recently visited repositories.",
            "Repository search results show the owner's avatar, or a users icon when no image is available.",
            "Issues and Pull requests let you read, filter and create items without leaving Patchwork.",
        ],
        guest_hint: Some("You are browsing as a guest. Local Git tools work now. After this tour, click Sign in in the top bar to use GitHub."),
    },
    TourStep {
        icon: "fa-code-branch",
        title: "Work with local repositories",
        body: "Open a Git repository on your computer to commit changes, switch branches, stash work and review history.",
        tips: &[
            "Open Local changes, then choose Open repository or Clone a repository.",
            "Branches, Stashes, History and Compare are in the Local group of the sidebar.",
            "The status bar at the bottom shows the open repository, its branch and changed files.",
        ],
        guest_hint: None,
    },
    TourStep {
        icon: "fa-terminal",
        title: "Tools for daily work",
        body: "Patchwork keeps the tools you use next to your code.",
        tips: &[
            "Workspace groups repositories and project settings in one place.",
            "Editor edits files; Terminal runs shells in the current repository.",
            "Ports & tunnels finds local dev servers and public tunnel links.",
            "Cloudflare manages accounts, domains, DNS, Workers, Pages and tunnels.",
            "Command history lists the Git commands that Patchwork ran.",
        ],
        guest_hint: None,
    },
    TourStep {
        icon: "fa-circle-question",
        title: "Get help when you need it",
        body: "Everything is a few clicks away. You are ready to start.",
        tips: &[
            "Press Ctrl+K to open Commands and search for any action.",
            "Open Commands to find keyboard shortcuts. Settings changes theme, layout, editor and terminal options.",
            "Type 'tour' in Commands, or use the tour button on Dashboard or Settings, to replay this tour.",
        ],
        guest_hint: None,
    },
];

/// Returns the tour overlay when it is open, otherwise `None`.
pub fn view(app: &App) -> Option<El<'_>> {
    if !app.tutorial.open {
        return None;
    }
    let c = &app.colors;
    let cc = *c;
    let step = app.tutorial.current_step();
    let info = &STEPS[step];
    let is_first = step == 0;
    let is_last = app.tutorial.is_last_step();
    let is_guest = app.tutorial.is_guest && !app.signed_in();

    let badge = container(icons::icon(info.icon, 22.0, c.accent))
        .width(48)
        .height(48)
        .center_x(48)
        .center_y(48)
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.accent_soft)),
            border: Border { radius: 24.0.into(), ..Border::default() },
            ..container::Style::default()
        });
    let heading = Column::new()
        .spacing(2)
        .push(text("WELCOME TOUR".to_string()).size(10.5).color(c.text_muted).font(SEMIBOLD))
        .push(text(info.title.to_string()).size(22).color(c.text).font(BOLD));
    let header = Row::new()
        .spacing(14)
        .align_y(Alignment::Center)
        .push(badge)
        .push(heading)
        .push(hfill())
        .push(text(format!("Step {} of {}", step + 1, TUTORIAL_STEP_COUNT)).size(12).color(c.text_muted));

    let mut progress = Row::new().spacing(6).width(Length::Fill);
    for i in 0..TUTORIAL_STEP_COUNT {
        let active = i <= step;
        let color = if active { c.accent } else { c.border };
        progress = progress.push(
            container(Space::new(Length::Fill, Length::Fixed(4.0)))
                .width(Length::Fill)
                .style(move |_t| container::Style {
                    background: Some(Background::Color(color)),
                    border: Border { radius: 2.0.into(), ..Border::default() },
                    ..container::Style::default()
                }),
        );
    }

    let body = text(info.body.to_string())
        .size(14.5)
        .color(c.text_secondary)
        .width(Length::Fill)
        .wrapping(Wrapping::Word);

    let mut content = Column::new().spacing(16).width(Length::Fill).push(header).push(progress).push(body);

    if is_guest {
        if let Some(hint) = info.guest_hint {
            let note = container(
                Row::new()
                    .spacing(9)
                    .align_y(Alignment::Center)
                    .push(icons::icon("fa-circle-info", 15.0, c.accent))
                    .push(text(hint.to_string()).size(12.5).color(c.text).width(Length::Fill).wrapping(Wrapping::Word)),
            )
            .padding([10, 12])
            .width(Length::Fill)
            .style(move |_t| container::Style {
                background: Some(Background::Color(Color { a: 0.12, ..cc.accent })),
                border: Border { color: Color { a: 0.45, ..cc.accent }, width: 1.0, radius: 12.0.into() },
                ..container::Style::default()
            });
            content = content.push(note);
        }
    }

    let mut tips = Column::new().spacing(8).width(Length::Fill);
    for tip in info.tips {
        tips = tips.push(
            Row::new()
                .spacing(9)
                .align_y(Alignment::Start)
                .push(icons::icon("fa-circle-check", 14.0, c.accent))
                .push(text((*tip).to_string()).size(13).color(c.text).width(Length::Fill).wrapping(Wrapping::Word)),
        );
    }
    let tips_card = container(tips)
        .padding(14)
        .width(Length::Fill)
        .style(move |_t| container::Style {
            background: Some(Background::Color(cc.surface)),
            border: Border { color: cc.border, width: 1.0, radius: 14.0.into() },
            ..container::Style::default()
        });
    content = content.push(tips_card);

    let mut footer = Row::new().spacing(8).align_y(Alignment::Center).width(Length::Fill);
    if !is_last {
        footer = footer.push(btn_icon(
            c,
            "fa-xmark",
            Some("Skip tour"),
            Some(Message::Tutorial(TutorialMsg::Skip)),
            ButtonKind::Ghost,
        ));
    }
    footer = footer.push(hfill());
    footer = footer.push(btn_icon(
        c,
        "fa-arrow-left",
        Some("Back"),
        (!is_first).then_some(Message::Tutorial(TutorialMsg::Back)),
        ButtonKind::Secondary,
    ));
    footer = footer.push(btn_icon(
        c,
        if is_last { "fa-circle-check" } else { "fa-arrow-right" },
        Some(if is_last { "Finish tour" } else { "Next" }),
        Some(Message::Tutorial(TutorialMsg::Next)),
        ButtonKind::Primary,
    ));
    content = content.push(footer);

    let dialog = container(content)
        .width(Length::Fixed(720.0))
        .padding(24)
        .style(move |_t| style::dialog(&cc));
    let backdrop = container(dialog)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .padding(16)
        .style(move |_t| style::modal_backdrop_alpha(&cc, 0.94));
    // Swallow clicks on the dimmed area so the screen underneath cannot be used by accident.
    Some(mouse_area(backdrop).on_press(Message::Tutorial(TutorialMsg::Noop)).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tutorial_has_all_steps_with_unique_titles() {
        assert_eq!(STEPS.len(), TUTORIAL_STEP_COUNT);
        let mut seen = std::collections::HashSet::new();
        for step in &STEPS {
            assert!(seen.insert(step.title), "duplicate tour title {}", step.title);
            assert!(!step.tips.is_empty(), "{} needs at least one tip", step.title);
        }
    }

    #[test]
    fn guest_hint_appears_only_on_github_step() {
        let with_hint: Vec<usize> = STEPS.iter().enumerate().filter(|(_, s)| s.guest_hint.is_some()).map(|(i, _)| i).collect();
        assert_eq!(with_hint, vec![2]);
        assert!(STEPS[2].title.contains("GitHub"));
    }

    #[test]
    fn tutorial_state_clamps_steps_and_detects_last_page() {
        let first = crate::state::TutorialState { open: true, step: 0, is_guest: false };
        assert_eq!(first.current_step(), 0);
        assert!(!first.is_last_step());
        let last = crate::state::TutorialState { open: true, step: 99, is_guest: true };
        assert_eq!(last.current_step(), TUTORIAL_STEP_COUNT - 1);
        assert!(last.is_last_step());
    }

    #[test]
    fn tutorial_state_advances_backs_and_detects_finish() {
        let mut state = crate::state::TutorialState { open: true, step: 0, is_guest: false };
        for expected in 1..TUTORIAL_STEP_COUNT {
            assert!(!state.advance(), "step {expected} must not finish the tour");
            assert_eq!(state.current_step(), expected);
        }
        assert!(state.advance(), "advancing from the last step must request finish");
        assert_eq!(state.current_step(), TUTORIAL_STEP_COUNT - 1);
        state.retreat();
        assert_eq!(state.current_step(), TUTORIAL_STEP_COUNT - 2);
        state.step = 0;
        state.retreat();
        assert_eq!(state.current_step(), 0, "back on the first step stays on the first step");
    }
}
