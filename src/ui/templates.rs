//! Repository templates screen: browse GitHub template repositories, generate a repository
//! from a template, scaffold a local project from a built-in or custom template, and manage
//! custom local templates.

use crate::app::App;
use crate::db::LocalTemplateRow;
use crate::github::types::Repo;
use crate::message::Message;
use crate::state::{Load, Route, TemplateTab, TemplatesMsg};
use crate::templates;
use crate::theme::Colors;
use crate::ui::common::*;
use crate::ui::style::{self, BadgeKind, ButtonKind};
use crate::util::{format_number, parse_iso, relative_time_now};
use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{button, container, Column, Row};
use iced::{Alignment, Background, Border, Font, Length};

const SEMI: Font = Font { weight: Weight::Semibold, ..Font::DEFAULT };

fn tmsg(msg: TemplatesMsg) -> Message {
    Message::Templates(msg)
}

fn field<'a>(c: &Colors, title: &str, control: El<'a>, hint: Option<&str>) -> El<'a> {
    let mut col = Column::new()
        .spacing(4)
        .width(Length::Fill)
        .push(text(title.to_string()).size(12.0).color(c.text_secondary).font(SEMI))
        .push(control);
    if let Some(h) = hint {
        col = col.push(small(c, h));
    }
    col.into()
}

fn extra_file_names(row: &LocalTemplateRow) -> Vec<String> {
    serde_json::from_str::<Vec<(String, String)>>(&row.extra_files_json)
        .map(|pairs| pairs.into_iter().map(|(path, _)| path).collect())
        .unwrap_or_default()
}

fn updated_label(iso: Option<&str>) -> String {
    iso.and_then(parse_iso)
        .map(|dt| format!("Updated {}", relative_time_now(dt.timestamp())))
        .unwrap_or_default()
}

fn card_style(c: &Colors, selected: bool) -> impl Fn(&iced::Theme) -> container::Style {
    let cc = *c;
    move |_t| {
        if selected {
            container::Style {
                background: Some(Background::Color(cc.accent_soft)),
                border: Border { color: cc.accent, width: 1.0, radius: 8.0.into() },
                ..container::Style::default()
            }
        } else {
            style::elevated(&cc)
        }
    }
}

// =====================================================================
// Page
// =====================================================================

pub fn view(app: &App) -> El<'_> {
    let c = &app.colors;
    let actions = vec![btn_icon(
        c,
        "refresh",
        Some("Refresh"),
        Some(tmsg(TemplatesMsg::Refresh)),
        ButtonKind::Secondary,
    )];
    let tabs_row = tabs(
        c,
        TemplateTab::ALL
            .iter()
            .map(|t| (t.label().to_string(), app.templates.tab == *t, tmsg(TemplatesMsg::SetTab(*t))))
            .collect(),
    );
    let body: El<'_> = match app.templates.tab {
        TemplateTab::GitHub => github_tab(app),
        TemplateTab::Local => local_tab(app),
    };
    let content: El<'_> = Column::new()
        .spacing(14)
        .width(Length::Fill)
        .push(tabs_row)
        .push(body)
        .into();
    page(
        c,
        "Templates",
        Some("Start a local project from a template or generate a GitHub repository from a template"),
        actions,
        content,
    )
}

// =====================================================================
// Local project templates
// =====================================================================

fn local_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let st = &app.templates;
    let builtins = templates::builtin_templates();

    let mut list_col = Column::new().spacing(8).width(Length::Fill);
    for t in &builtins {
        let selected = st.selected_key == t.key;
        let files: Vec<String> = t.extra_files.iter().map(|(path, _)| path.clone()).collect();
        list_col = list_col.push(selectable_template_card(
            c,
            selected,
            t.key.clone(),
            t.name.clone(),
            t.description.clone(),
            t.language.clone(),
            t.license.clone(),
            true,
            files,
            None,
        ));
    }
    for row in &st.custom_templates {
        let key = format!("custom-{}", row.id);
        let selected = st.selected_key == key;
        list_col = list_col.push(selectable_template_card(
            c,
            selected,
            key,
            row.name.clone(),
            if row.description.trim().is_empty() { "Custom local template.".into() } else { row.description.clone() },
            "Custom".into(),
            row.license.clone(),
            false,
            extra_file_names(row),
            Some(row.id),
        ));
    }

    let new_button = btn_icon(
        c,
        "plus",
        Some("New custom template"),
        Some(tmsg(TemplatesMsg::CustomNew)),
        ButtonKind::Secondary,
    );
    let list_body: El<'a> = Column::new()
        .spacing(10)
        .width(Length::Fill)
        .push(muted(
            c,
            "Built-in starters work out of the box. Custom templates are stored locally in Patchwork and can include a README, .gitignore, license choice and one starter file.",
        ))
        .push(list_col)
        .into();
    let templates_section = section(c, "Available templates", Some(new_button), list_body);

    let mut body = Column::new().spacing(14).width(Length::Fill).push(templates_section);
    if st.custom.open {
        body = body.push(custom_form(app));
    }
    body = body.push(create_form(app));
    body.into()
}

#[allow(clippy::too_many_arguments)]
fn selectable_template_card<'a>(
    c: &Colors,
    selected: bool,
    key: String,
    name: String,
    description: String,
    language: String,
    license: String,
    builtin: bool,
    starter_files: Vec<String>,
    custom_id: Option<i64>,
) -> El<'a> {
    let cc = *c;
    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon(if builtin { "archive" } else { "book" }, 16.0, if selected { c.accent } else { c.text_secondary }))
        .push(text(name).size(14).color(c.text).font(SEMI))
        .push(badge(c, language, BadgeKind::Info))
        .push(badge(c, if builtin { "Built-in" } else { "Custom" }, if builtin { BadgeKind::Neutral } else { BadgeKind::Purple }));
    if selected {
        head = head.push(badge(c, "Selected", BadgeKind::Accent));
    }
    head = head.push(hfill());
    if selected {
        head = head.push(icons::icon("check", 15.0, c.accent));
    }

    let mut info = Column::new()
        .spacing(5)
        .width(Length::Fill)
        .push(head)
        .push(text(description).size(12.5).color(c.text_secondary).wrapping(Wrapping::Word));
    let mut meta_text = format!("License: {license}");
    if !starter_files.is_empty() {
        meta_text.push_str(&format!(" · Starter files: {}", starter_files.join(", ")));
    }
    info = info.push(small(c, meta_text));

    let select_btn: El<'a> = button(container(info).padding([4, 6]).width(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .style(move |t, s| style::button_style(&cc, ButtonKind::Ghost)(t, s))
        .on_press(tmsg(TemplatesMsg::SelectTemplate(key)))
        .into();

    let inner: El<'a> = if let Some(id) = custom_id {
        let edit = btn_sm(c, "Edit", Some(tmsg(TemplatesMsg::CustomEdit(id))), ButtonKind::Secondary);
        let delete = btn_sm(c, "Delete", Some(tmsg(TemplatesMsg::CustomDelete(id))), ButtonKind::Danger);
        Row::new()
            .spacing(6)
            .align_y(Alignment::Center)
            .push(container(select_btn).width(Length::Fill))
            .push(edit)
            .push(delete)
            .into()
    } else {
        select_btn
    };

    container(inner)
        .padding(10)
        .width(Length::Fill)
        .style(card_style(c, selected))
        .into()
}

fn create_form<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let st = &app.templates;

    // Describe what the selected template will create.
    let mut selected_name = String::new();
    let mut extra_files: Vec<String> = Vec::new();
    for t in templates::builtin_templates() {
        if t.key == st.selected_key {
            selected_name = t.name;
            extra_files = t.extra_files.into_iter().map(|(path, _)| path).collect();
            break;
        }
    }
    if selected_name.is_empty() {
        if let Some(id_text) = st.selected_key.strip_prefix("custom-") {
            if let Ok(id) = id_text.parse::<i64>() {
                if let Some(row) = st.custom_templates.iter().find(|r| r.id == id) {
                    selected_name = row.name.clone();
                    extra_files = extra_file_names(row);
                }
            }
        }
    }
    let mut files: Vec<String> = Vec::new();
    if st.include_readme {
        files.push("README.md".into());
    }
    if st.include_gitignore {
        files.push(".gitignore".into());
    }
    if !st.license.trim().is_empty() && !st.license.eq_ignore_ascii_case("none") {
        files.push("LICENSE".into());
    }
    for f in extra_files {
        if !files.contains(&f) {
            files.push(f);
        }
    }

    let name_input = input(c, "my-project", &st.local_name, |v| tmsg(TemplatesMsg::LocalName(v)));
    let dest_input = input(
        c,
        "Parent folder for the new project (for example C:\\Users\\you\\Projects)",
        &st.local_dest,
        |v| tmsg(TemplatesMsg::LocalDest(v)),
    );
    let browse = btn_icon(
        c,
        "folder-open",
        Some("Browse…"),
        Some(tmsg(TemplatesMsg::ChooseLocalDest)),
        ButtonKind::Secondary,
    );
    let dest_row: El<'a> = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(container(dest_input).width(Length::Fill))
        .push(browse)
        .into();

    let license_options: Vec<String> = templates::license_choices().iter().map(|s| s.to_string()).collect();
    let license_pick = pick(c, license_options, Some(st.license.clone()), "License", |v| {
        tmsg(TemplatesMsg::LicenseChoice(v))
    });
    let author_input = input(c, "Your name (for the LICENSE file)", &st.license_author, |v| {
        tmsg(TemplatesMsg::LicenseAuthor(v))
    });
    let license_row = Row::new()
        .spacing(10)
        .align_y(Alignment::Center)
        .push(container(field(c, "License", license_pick, None)).width(Length::Fixed(190.0)))
        .push(container(field(c, "License author", author_input, None)).width(Length::Fill));

    let checks = Row::new()
        .spacing(18)
        .align_y(Alignment::Center)
        .push(check(c, "Include README.md", st.include_readme, |v| tmsg(TemplatesMsg::IncludeReadme(v))))
        .push(check(c, "Include .gitignore", st.include_gitignore, |v| tmsg(TemplatesMsg::IncludeGitignore(v))));

    let mut selected_row = Row::new().spacing(8).align_y(Alignment::Center);
    if selected_name.is_empty() {
        selected_row = selected_row.push(small(c, "Select a template from the list above."));
    } else {
        selected_row = selected_row
            .push(small(c, "Template"))
            .push(badge(c, selected_name, BadgeKind::Accent));
        if files.is_empty() {
            selected_row = selected_row.push(small(c, "No add-on files will be created."));
        } else {
            selected_row = selected_row.push(small(c, format!("Creates: {}", files.join(", "))));
        }
    }

    let submit_msg = if st.creating || st.local_name.trim().is_empty() {
        None
    } else {
        Some(tmsg(TemplatesMsg::CreateLocal))
    };
    let submit_label = if st.creating { "Creating project…" } else { "Create project" };

    let mut col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(selected_row)
        .push(field(
            c,
            "Project name",
            name_input,
            Some("A new folder with this name is created inside the parent folder."),
        ))
        .push(field(c, "Parent folder", dest_row, None))
        .push(license_row)
        .push(checks);
    if let Some(err) = &st.error {
        col = col.push(error_box(c, err, None));
    }
    col = col.push(
        Row::new()
            .spacing(10)
            .align_y(Alignment::Center)
            .push(btn_icon(c, "plus", Some(submit_label), submit_msg, ButtonKind::Primary))
            .push(small(
                c,
                "Existing non-empty folders are never overwritten. Patchwork initializes a Git repository using the default branch from Settings.",
            )),
    );

    section(c, "Create a local project", None, col.into())
}

fn custom_form<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let f = &app.templates.custom;
    let editing = f.id.is_some();
    let title = if editing { "Edit custom template" } else { "New custom template" };

    let name_input = input(c, "Team service starter", &f.name, |v| tmsg(TemplatesMsg::CustomName(v)));
    let desc_input = input(c, "What does this template include?", &f.description, |v| {
        tmsg(TemplatesMsg::CustomDescription(v))
    });
    let license_options: Vec<String> = templates::license_choices().iter().map(|s| s.to_string()).collect();
    let license_current = if f.license.trim().is_empty() { "MIT".to_string() } else { f.license.clone() };
    let license_pick = pick(c, license_options, Some(license_current), "License", |v| {
        tmsg(TemplatesMsg::CustomLicense(v))
    });
    let license_field = container(field(c, "Default license", license_pick, None)).width(Length::Fixed(220.0));

    let readme_input = input(c, "# {{name}}\\n\\nProject description", &f.readme, |v| {
        tmsg(TemplatesMsg::CustomReadme(v))
    });
    let gitignore_input = input(c, "/target/\\n.env", &f.gitignore, |v| {
        tmsg(TemplatesMsg::CustomGitignore(v))
    });
    let file_path_input = input(c, "src/main.rs (optional starter file)", &f.file_path, |v| {
        tmsg(TemplatesMsg::CustomFilePath(v))
    });
    let file_content_input = input(c, "Starter file content", &f.file_content, |v| {
        tmsg(TemplatesMsg::CustomFileContent(v))
    });

    let mut col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(field(c, "Template name", name_input, None))
        .push(field(c, "Description", desc_input, None))
        .push(license_field)
        .push(field(
            c,
            "README.md content",
            readme_input,
            Some("Optional. Use \\n for line breaks. Leave empty to omit the template README."),
        ))
        .push(field(
            c,
            ".gitignore content",
            gitignore_input,
            Some("Optional. Use \\n for line breaks."),
        ))
        .push(field(
            c,
            "Starter file path",
            file_path_input,
            Some("Optional relative path inside the project (for example src/main.rs or hello.py)."),
        ))
        .push(field(c, "Starter file content", file_content_input, None));
    if let Some(err) = &f.error {
        col = col.push(error_box(c, err, None));
    }
    let submit_msg = if f.busy || f.name.trim().is_empty() {
        None
    } else {
        Some(tmsg(TemplatesMsg::CustomSave))
    };
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(btn_icon(
                c,
                "save",
                Some(if f.busy { "Saving…" } else { "Save template" }),
                submit_msg,
                ButtonKind::Primary,
            ))
            .push(btn_sm(c, "Cancel", Some(tmsg(TemplatesMsg::CustomCancel)), ButtonKind::Secondary)),
    );

    section(c, title, None, col.into())
}

// =====================================================================
// GitHub templates
// =====================================================================

fn github_tab<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    if !app.signed_in() {
        return card_pad(
            c,
            Column::new()
                .spacing(10)
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .push(icons::icon("lock", 28.0, c.text_muted))
                .push(h3(c, "Sign in to GitHub"))
                .push(muted(
                    c,
                    "Browsing template repositories, generating repositories from templates, and opening the result on GitHub use the GitHub API and your signed-in account.",
                ))
                .push(btn_icon(
                    c,
                    "settings",
                    Some("Open Settings"),
                    Some(Message::Nav(Route::Settings)),
                    ButtonKind::Secondary,
                )),
        );
    }

    let st = &app.templates;
    let search_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(
            container(input_submit(
                c,
                "Search template repositories (for example template:true language:rust)",
                &st.github_query,
                |v| tmsg(TemplatesMsg::GithubQuery(v)),
                Some(tmsg(TemplatesMsg::GithubSearch)),
            ))
            .width(Length::Fill),
        )
        .push(btn_icon(
            c,
            "search",
            Some("Search"),
            Some(tmsg(TemplatesMsg::GithubSearch)),
            ButtonKind::Primary,
        ));

    let mut col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(search_row)
        .push(small(
            c,
            "Tip: use GitHub's template:true search qualifier with a language, topic or stars filter to find template repositories. Select Use template, then choose a name and owner.",
        ));

    if st.generate_open {
        col = col.push(generate_form(app));
    }

    let results: El<'a> = match &st.github_results {
        Load::Idle => loading(c, "Search template repositories to get started."),
        Load::Loading => loading(c, "Searching GitHub templates…"),
        Load::Failed(e) => error_box(c, e, Some(tmsg(TemplatesMsg::GithubSearch))),
        Load::Ready(repos) => {
            if repos.is_empty() {
                empty(
                    c,
                    "repo",
                    "No template repositories found.",
                    "Try a broader query like template:true stars:>10, or search template:true language:rust.",
                )
            } else {
                let mut list = Column::new().spacing(10).width(Length::Fill);
                list = list.push(small(
                    c,
                    format!(
                        "Showing {} of {} template repositories",
                        format_number(repos.len() as u64),
                        format_number(st.github_total)
                    ),
                ));
                let mut cards = Column::new().spacing(8).width(Length::Fill);
                for repo in repos {
                    cards = cards.push(repo_card(c, repo));
                }
                list = list.push(cards);
                if (repos.len() as u64) < st.github_total {
                    list = list.push(
                        Row::new()
                            .push(hfill())
                            .push(btn_icon(
                                c,
                                "download",
                                Some("Load more templates"),
                                Some(tmsg(TemplatesMsg::GithubLoadMore)),
                                ButtonKind::Secondary,
                            ))
                            .push(hfill()),
                    );
                }
                list.into()
            }
        }
    };
    col.push(results).into()
}

fn repo_card<'a>(c: &Colors, repo: &Repo) -> El<'a> {
    let full = if repo.full_name.is_empty() {
        format!("{}/{}", repo.owner_login(), repo.repo_name())
    } else {
        repo.full_name.clone()
    };
    let mut head = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("repo", 15.0, c.accent))
        .push(h3(c, full))
        .push(hfill());
    if repo.private {
        head = head.push(badge(c, "Private", BadgeKind::Neutral));
    }
    if repo.archived {
        head = head.push(badge(c, "Archived", BadgeKind::Warning));
    }

    let mut meta = Row::new().spacing(10).align_y(Alignment::Center);
    if let Some(lang) = repo.language.as_deref().filter(|l| !l.is_empty()) {
        meta = meta.push(badge(c, lang.to_string(), BadgeKind::Info));
    }
    meta = meta.push(
        Row::new()
            .spacing(4)
            .align_y(Alignment::Center)
            .push(icons::icon("star", 12.0, c.warning))
            .push(small(c, format_number(repo.stargazers_count)))
            .push(small(c, format!("· {} forks", format_number(repo.forks_count)))),
    );
    let updated = updated_label(repo.updated_at.as_deref());
    if !updated.is_empty() {
        meta = meta.push(small(c, updated));
    }
    meta = meta.push(hfill());

    let owner = repo.owner_login().to_string();
    let name = repo.repo_name().to_string();
    meta = meta.push(btn_sm(
        c,
        "Use template",
        Some(tmsg(TemplatesMsg::UseGithubTemplate { owner, repo: name })),
        ButtonKind::Primary,
    ));
    meta = meta.push(link_btn(
        c,
        "Open on GitHub",
        Some(Message::OpenUrl(repo.html_url.clone())),
    ));

    let mut inner = Column::new().spacing(6).width(Length::Fill).push(head);
    let description = repo.description_text().trim();
    if !description.is_empty() {
        inner = inner.push(text(description.to_string()).size(12.5).color(c.text_secondary).wrapping(Wrapping::Word));
    }
    inner = inner.push(meta);
    card_pad(c, inner)
}

fn generate_form<'a>(app: &'a App) -> El<'a> {
    let c = &app.colors;
    let g = &app.templates.generate;
    let template_label = format!("{}/{}", g.template_owner, g.template_repo);

    let title_row = Row::new()
        .spacing(8)
        .align_y(Alignment::Center)
        .push(icons::icon("archive", 16.0, c.accent))
        .push(h3(c, "Generate repository from template"))
        .push(badge(c, template_label, BadgeKind::Accent));

    let name_input = input(c, "new-repository", &g.name, |v| tmsg(TemplatesMsg::GenerateName(v)));
    let owner_input = input(
        c,
        "Your account, or an organization you can create repositories in",
        &g.owner,
        |v| tmsg(TemplatesMsg::GenerateOwner(v)),
    );
    let desc_input = input(c, "Short description (optional)", &g.description, |v| {
        tmsg(TemplatesMsg::GenerateDescription(v))
    });
    let checks = Row::new()
        .spacing(18)
        .align_y(Alignment::Center)
        .push(check(c, "Private repository", g.private, |v| tmsg(TemplatesMsg::GeneratePrivate(v))))
        .push(check(c, "Include all branches", g.include_all_branches, |v| {
            tmsg(TemplatesMsg::GenerateIncludeAllBranches(v))
        }));

    let mut col = Column::new()
        .spacing(12)
        .width(Length::Fill)
        .push(title_row)
        .push(muted(
            c,
            "GitHub creates a new repository from this template with the official generate-from-template API. The source repository must be marked as a template repository on GitHub.",
        ))
        .push(field(c, "New repository name", name_input, None))
        .push(field(
            c,
            "Owner or organization",
            owner_input,
            Some("Leave empty to create the repository under your own account."),
        ))
        .push(field(c, "Description", desc_input, None))
        .push(checks);
    if let Some(err) = &g.error {
        col = col.push(error_box(c, err, None));
    }
    let submit_label = if g.busy { "Creating…" } else { "Create repository" };
    let submit_msg = if g.busy || g.name.trim().is_empty() {
        None
    } else {
        Some(tmsg(TemplatesMsg::GenerateSubmit))
    };
    col = col.push(
        Row::new()
            .spacing(8)
            .align_y(Alignment::Center)
            .push(btn_icon(c, "plus", Some(submit_label), submit_msg, ButtonKind::Primary))
            .push(btn_sm(
                c,
                "Cancel",
                Some(tmsg(TemplatesMsg::CancelGenerate)),
                ButtonKind::Secondary,
            )),
    );
    card_pad(c, col)
}
