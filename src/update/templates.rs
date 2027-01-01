//! Repository template update handlers: GitHub template search/generation, local project
//! scaffolding, and custom local template management.

use crate::app::App;
use crate::db::LocalTemplateRow;
use crate::message::Message;
use crate::state::*;
use crate::templates::{self, ProjectTemplate};
use iced::Task;
use std::path::PathBuf;

fn parse_extra_files(json: &str) -> Vec<(String, String)> {
    serde_json::from_str::<Vec<(String, String)>>(json).unwrap_or_default()
}

fn custom_row_template(row: &LocalTemplateRow) -> ProjectTemplate {
    ProjectTemplate {
        key: format!("custom-{}", row.id),
        name: row.name.clone(),
        description: row.description.clone(),
        language: "Custom".into(),
        readme: row.readme.clone(),
        gitignore: row.gitignore.clone(),
        license: if row.license.trim().is_empty() { "MIT".into() } else { row.license.clone() },
        extra_files: parse_extra_files(&row.extra_files_json),
        builtin: false,
    }
}

fn local_catalog(rows: &[LocalTemplateRow]) -> Vec<ProjectTemplate> {
    let mut out = templates::builtin_templates();
    out.extend(rows.iter().map(custom_row_template));
    out
}

/// Converts escaped newlines typed in a single-line input into real newlines.
fn unescape_newlines(input: &str) -> String {
    input.replace("\\r\\n", "\n").replace("\\n", "\n")
}

fn validate_local_license(license: &str) -> Result<String, String> {
    let value = if license.trim().is_empty() { "None" } else { license.trim() };
    templates::license_choices()
        .iter()
        .find(|choice| choice.eq_ignore_ascii_case(value))
        .map(|choice| choice.to_string())
        .ok_or_else(|| format!("Unsupported license \"{value}\". Choose one of: {}.", templates::license_choices().join(", ")))
}

fn optional_owner(input: &str) -> Result<Option<String>, String> {
    let value = input.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if value.contains('/') || value.chars().any(|c| c.is_whitespace()) {
        return Err("Owner must be a single user or organization name, not owner/repository.".into());
    }
    Ok(Some(value.to_string()))
}

impl App {
    fn ensure_selected_template(&mut self) {
        let catalog = local_catalog(&self.templates.custom_templates);
        if !catalog.iter().any(|t| t.key == self.templates.selected_key) {
            self.templates.selected_key = catalog.first().map(|t| t.key.clone()).unwrap_or_else(|| "minimal".into());
        }
    }

    pub(crate) fn update_templates(&mut self, msg: TemplatesMsg) -> Task<Message> {
        match msg {
            TemplatesMsg::Refresh => {
                self.templates.custom_templates = self.db.local_templates();
                if self.templates.local_dest.trim().is_empty() {
                    self.templates.local_dest = self.settings.clone_dir.clone();
                }
                self.ensure_selected_template();
                self.templates.loaded = true;
                if self.templates.tab == TemplateTab::GitHub && self.signed_in() && self.templates.github_results.ready().is_none() && !self.templates.github_results.is_loading() {
                    return self.update_templates(TemplatesMsg::GithubSearch);
                }
                Task::none()
            }
            TemplatesMsg::SetTab(tab) => {
                self.templates.tab = tab;
                match tab {
                    TemplateTab::GitHub => {
                        if self.signed_in() && self.templates.github_results.ready().is_none() && !self.templates.github_results.is_loading() {
                            return self.update_templates(TemplatesMsg::GithubSearch);
                        }
                        Task::none()
                    }
                    TemplateTab::Local => Task::none(),
                }
            }
            TemplatesMsg::GithubQuery(q) => {
                self.templates.github_query = q;
                Task::none()
            }
            TemplatesMsg::GithubSearch => {
                if !self.signed_in() {
                    self.templates.github_results = Load::Failed("Sign in to GitHub to browse template repositories.".into());
                    return Task::none();
                }
                let query = self.templates.github_query.trim().to_string();
                if query.is_empty() {
                    self.templates.github_results = Load::Failed("Enter a search query, for example: template:true language:rust".into());
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    self.templates.github_results = Load::Failed("Sign in to GitHub to browse template repositories.".into());
                    return Task::none();
                };
                self.templates.github_page = 1;
                self.templates.github_total = 0;
                self.templates.github_results = Load::Loading;
                Task::perform(
                    async move { gh.search_repos(&query, Some("stars"), 1).await.map_err(|e| e.user_message()) },
                    |result| Message::Templates(TemplatesMsg::GithubLoaded { append: false, result }),
                )
            }
            TemplatesMsg::GithubLoadMore => {
                if !self.signed_in() || self.templates.github_results.is_loading() {
                    return Task::none();
                }
                let loaded = match self.templates.github_results.ready() {
                    Some(items) => items.len() as u64,
                    None => return Task::none(),
                };
                if loaded >= self.templates.github_total {
                    return Task::none();
                }
                let Some(gh) = self.api_client() else {
                    return Task::none();
                };
                let query = self.templates.github_query.trim().to_string();
                if query.is_empty() {
                    return Task::none();
                }
                let next = self.templates.github_page.saturating_add(1).max(2);
                self.templates.github_page = next;
                Task::perform(
                    async move { gh.search_repos(&query, Some("stars"), next).await.map_err(|e| e.user_message()) },
                    |result| Message::Templates(TemplatesMsg::GithubLoaded { append: true, result }),
                )
            }
            TemplatesMsg::GithubLoaded { append, result } => {
                match result {
                    Ok((total, items)) => {
                        self.templates.github_total = total;
                        if append {
                            if let Some(existing) = self.templates.github_results.ready_mut() {
                                for repo in items {
                                    if !existing.iter().any(|r| r.id == repo.id && r.full_name == repo.full_name) {
                                        existing.push(repo);
                                    }
                                }
                            } else {
                                self.templates.github_results = Load::Ready(items);
                            }
                        } else {
                            self.templates.github_page = 1;
                            self.templates.github_results = Load::Ready(items);
                        }
                    }
                    Err(e) => {
                        if append {
                            self.templates.github_page = self.templates.github_page.saturating_sub(1);
                            self.toast_error(e);
                        } else {
                            self.templates.github_results = Load::Failed(e);
                        }
                    }
                }
                Task::none()
            }
            TemplatesMsg::UseGithubTemplate { owner, repo } => {
                let mut form = TemplateGenerateForm::default();
                form.template_owner = owner;
                form.template_repo = repo.clone();
                form.name = repo;
                self.templates.generate = form;
                self.templates.generate_open = true;
                self.toast(BadgeKind::Info, "Template selected. Fill in the details to create your repository.");
                Task::none()
            }
            TemplatesMsg::GenerateName(v) => {
                self.templates.generate.name = v;
                Task::none()
            }
            TemplatesMsg::GenerateOwner(v) => {
                self.templates.generate.owner = v;
                Task::none()
            }
            TemplatesMsg::GenerateDescription(v) => {
                self.templates.generate.description = v;
                Task::none()
            }
            TemplatesMsg::GeneratePrivate(v) => {
                self.templates.generate.private = v;
                Task::none()
            }
            TemplatesMsg::GenerateIncludeAllBranches(v) => {
                self.templates.generate.include_all_branches = v;
                Task::none()
            }
            TemplatesMsg::GenerateSubmit => {
                if self.templates.generate.busy {
                    return Task::none();
                }
                let f = self.templates.generate.clone();
                let template_owner = f.template_owner.trim().to_string();
                let template_repo = f.template_repo.trim().to_string();
                if template_owner.is_empty() || template_repo.is_empty() {
                    self.templates.generate.error = Some("Choose a template repository first.".into());
                    return Task::none();
                }
                let name = match templates::validate_project_name(&f.name) {
                    Ok(name) => name,
                    Err(e) => {
                        self.templates.generate.error = Some(e);
                        return Task::none();
                    }
                };
                let owner = match optional_owner(&f.owner) {
                    Ok(owner) => owner,
                    Err(e) => {
                        self.templates.generate.error = Some(e);
                        return Task::none();
                    }
                };
                let Some(gh) = self.api_client() else {
                    self.templates.generate.error = Some("Sign in to GitHub to create repositories from templates.".into());
                    return Task::none();
                };
                self.templates.generate.busy = true;
                self.templates.generate.error = None;
                let description = f.description.trim().to_string();
                let private = f.private;
                let include_all_branches = f.include_all_branches;
                Task::perform(
                    async move {
                        gh.generate_repo_from_template(&template_owner, &template_repo, owner.as_deref(), &name, &description, private, include_all_branches)
                            .await
                            .map_err(|e| e.user_message())
                    },
                    |result| Message::Templates(TemplatesMsg::Generated(result)),
                )
            }
            TemplatesMsg::Generated(result) => match result {
                Ok(repo) => {
                    let owner = if repo.owner_login().is_empty() {
                        self.templates.generate.owner.trim().to_string()
                    } else {
                        repo.owner_login().to_string()
                    };
                    let name = if repo.repo_name().is_empty() {
                        self.templates.generate.name.trim().to_string()
                    } else {
                        repo.repo_name().to_string()
                    };
                    self.templates.generate_open = false;
                    self.templates.generate = TemplateGenerateForm::default();
                    self.toast_success(format!("Repository {owner}/{name} created from template."));
                    if owner.is_empty() || name.is_empty() {
                        Task::none()
                    } else {
                        self.open_remote_repo(&owner, &name)
                    }
                }
                Err(e) => {
                    self.templates.generate.busy = false;
                    self.templates.generate.error = Some(e);
                    Task::none()
                }
            },
            TemplatesMsg::CancelGenerate => {
                self.templates.generate_open = false;
                self.templates.generate = TemplateGenerateForm::default();
                Task::none()
            }
            TemplatesMsg::SelectTemplate(key) => {
                self.templates.selected_key = key;
                Task::none()
            }
            TemplatesMsg::LocalName(v) => {
                self.templates.local_name = v;
                Task::none()
            }
            TemplatesMsg::LocalDest(v) => {
                self.templates.local_dest = v;
                Task::none()
            }
            TemplatesMsg::ChooseLocalDest => {
                let current = self.templates.local_dest.trim().to_string();
                Task::perform(
                    crate::update::run_blocking(move || {
                        let mut dialog = rfd::FileDialog::new().set_title("Choose project location");
                        if !current.is_empty() && std::path::Path::new(&current).is_dir() {
                            dialog = dialog.set_directory(&current);
                        }
                        Ok::<Option<String>, String>(dialog.pick_folder().map(|p| p.to_string_lossy().into_owned()))
                    }),
                    |r| Message::Templates(TemplatesMsg::LocalDestPicked(r.and_then(|x| x))),
                )
            }
            TemplatesMsg::LocalDestPicked(result) => match result {
                Ok(Some(path)) => {
                    self.templates.local_dest = path;
                    self.templates.error = None;
                    Task::none()
                }
                Ok(None) => Task::none(),
                Err(e) => {
                    self.templates.error = Some(e.clone());
                    self.toast_error(e);
                    Task::none()
                }
            },
            TemplatesMsg::IncludeReadme(v) => {
                self.templates.include_readme = v;
                Task::none()
            }
            TemplatesMsg::IncludeGitignore(v) => {
                self.templates.include_gitignore = v;
                Task::none()
            }
            TemplatesMsg::LicenseChoice(v) => {
                self.templates.license = v;
                Task::none()
            }
            TemplatesMsg::LicenseAuthor(v) => {
                self.templates.license_author = v;
                Task::none()
            }
            TemplatesMsg::CreateLocal => {
                if self.templates.creating {
                    return Task::none();
                }
                let name = match templates::validate_project_name(&self.templates.local_name) {
                    Ok(name) => name,
                    Err(e) => {
                        self.templates.error = Some(e.clone());
                        self.toast_error(e);
                        return Task::none();
                    }
                };
                let dest_text = if self.templates.local_dest.trim().is_empty() {
                    self.settings.clone_dir.trim().to_string()
                } else {
                    self.templates.local_dest.trim().to_string()
                };
                if dest_text.is_empty() {
                    let e = "Choose a parent folder for the project.".to_string();
                    self.templates.error = Some(e.clone());
                    self.toast_error(e);
                    return Task::none();
                }
                let catalog = local_catalog(&self.templates.custom_templates);
                let Some(template) = catalog.iter().find(|t| t.key == self.templates.selected_key).cloned() else {
                    let e = "Select a template first.".to_string();
                    self.templates.error = Some(e.clone());
                    self.toast_error(e);
                    return Task::none();
                };
                let license = match validate_local_license(&self.templates.license) {
                    Ok(license) => license,
                    Err(e) => {
                        self.templates.error = Some(e.clone());
                        self.toast_error(e);
                        return Task::none();
                    }
                };
                let include_readme = self.templates.include_readme;
                let include_gitignore = self.templates.include_gitignore;
                let author = self.templates.license_author.trim().to_string();
                let default_branch = self.settings.default_branch.clone();
                let dest_root = PathBuf::from(dest_text);
                self.templates.creating = true;
                self.templates.error = None;
                Task::perform(
                    async move {
                        let result = crate::update::run_blocking(move || {
                            templates::create_local_project(
                                &dest_root,
                                &name,
                                &template,
                                include_readme,
                                include_gitignore,
                                &license,
                                &author,
                                &default_branch,
                            )
                        })
                        .await
                        .and_then(|r| r);
                        result
                    },
                    |r| Message::Templates(TemplatesMsg::LocalCreated(r)),
                )
            }
            TemplatesMsg::LocalCreated(result) => {
                self.templates.creating = false;
                match result {
                    Ok(project) => {
                        self.templates.error = None;
                        self.templates.local_name.clear();
                        let path = project.path.clone();
                        let path_text = path.to_string_lossy().into_owned();
                        let repo_name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "project".into());
                        let _ = self.db.local_touch(&path_text, &repo_name);
                        self.local.repo_list = self.db.local_list();
                        if project.git_initialized {
                            let _ = crate::git_history::record_command(
                                &self.db,
                                &path,
                                "Initialize repository",
                                true,
                                &format!("Initialized Git repository in {path_text}."),
                            );
                        } else if let Some(err) = &project.git_error {
                            let _ = crate::git_history::record_command(&self.db, &path, "Initialize repository", false, err);
                        }
                        if let Some(git_error) = project.git_error {
                            self.templates.error = Some(format!(
                                "Project files were created at {path_text}, but Git could not be initialized: {git_error}"
                            ));
                            self.toast(BadgeKind::Warning, format!("Project created at {path_text}, but Git initialization failed."));
                            Task::none()
                        } else if project.git_initialized {
                            self.toast_success(format!("Created {path_text} from template. Git repository initialized."));
                            self.open_local_repo(path, true)
                        } else {
                            self.toast_success(format!("Created project at {path_text}."));
                            Task::none()
                        }
                    }
                    Err(e) => {
                        self.templates.error = Some(e.clone());
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
            TemplatesMsg::CustomNew => {
                self.templates.custom = CustomTemplateForm { open: true, license: "MIT".into(), ..CustomTemplateForm::default() };
                Task::none()
            }
            TemplatesMsg::CustomEdit(id) => {
                let Some(row) = self.templates.custom_templates.iter().find(|r| r.id == id).cloned() else {
                    self.toast_error("The custom template could not be found.");
                    return Task::none();
                };
                let pairs = parse_extra_files(&row.extra_files_json);
                let (file_path, file_content) = pairs.into_iter().next().unwrap_or_default();
                self.templates.custom = CustomTemplateForm {
                    open: true,
                    id: Some(row.id),
                    name: row.name,
                    description: row.description,
                    language: "Custom".into(),
                    readme: row.readme,
                    gitignore: row.gitignore,
                    license: if row.license.trim().is_empty() { "MIT".into() } else { row.license },
                    file_path,
                    file_content,
                    busy: false,
                    error: None,
                };
                Task::none()
            }
            TemplatesMsg::CustomCancel => {
                self.templates.custom = CustomTemplateForm { license: "MIT".into(), ..CustomTemplateForm::default() };
                Task::none()
            }
            TemplatesMsg::CustomName(v) => {
                self.templates.custom.name = v;
                Task::none()
            }
            TemplatesMsg::CustomDescription(v) => {
                self.templates.custom.description = v;
                Task::none()
            }
            TemplatesMsg::CustomLanguage(v) => {
                self.templates.custom.language = v;
                Task::none()
            }
            TemplatesMsg::CustomReadme(v) => {
                self.templates.custom.readme = v;
                Task::none()
            }
            TemplatesMsg::CustomGitignore(v) => {
                self.templates.custom.gitignore = v;
                Task::none()
            }
            TemplatesMsg::CustomLicense(v) => {
                self.templates.custom.license = v;
                Task::none()
            }
            TemplatesMsg::CustomFilePath(v) => {
                self.templates.custom.file_path = v;
                Task::none()
            }
            TemplatesMsg::CustomFileContent(v) => {
                self.templates.custom.file_content = v;
                Task::none()
            }
            TemplatesMsg::CustomSave => {
                if self.templates.custom.busy {
                    return Task::none();
                }
                let form = self.templates.custom.clone();
                let name = form.name.trim().to_string();
                if name.is_empty() {
                    self.templates.custom.error = Some("Enter a template name.".into());
                    return Task::none();
                }
                let license = match validate_local_license(&form.license) {
                    Ok(license) => license,
                    Err(e) => {
                        self.templates.custom.error = Some(e);
                        return Task::none();
                    }
                };
                let file_path = form.file_path.trim().to_string();
                let extra_files_json = if file_path.is_empty() {
                    "[]".to_string()
                } else {
                    serde_json::to_string(&vec![(file_path, unescape_newlines(&form.file_content))]).unwrap_or_else(|_| "[]".into())
                };
                let row = LocalTemplateRow {
                    id: form.id.unwrap_or(0),
                    name,
                    description: form.description.trim().to_string(),
                    readme: unescape_newlines(&form.readme),
                    gitignore: unescape_newlines(&form.gitignore),
                    license,
                    extra_files_json,
                    created_at: 0,
                };
                self.templates.custom.busy = true;
                self.templates.custom.error = None;
                match self.db.local_template_save(&row) {
                    Ok(id) => self.update_templates(TemplatesMsg::CustomSaved(Ok(id))),
                    Err(e) => {
                        self.templates.custom.busy = false;
                        self.templates.custom.error = Some(e.clone());
                        self.toast_error(e);
                        Task::none()
                    }
                }
            }
            TemplatesMsg::CustomSaved(result) => match result {
                Ok(_id) => {
                    self.templates.custom = CustomTemplateForm { license: "MIT".into(), ..CustomTemplateForm::default() };
                    self.templates.custom_templates = self.db.local_templates();
                    self.ensure_selected_template();
                    self.toast_success("Template saved.");
                    Task::none()
                }
                Err(e) => {
                    self.templates.custom.busy = false;
                    self.templates.custom.error = Some(e.clone());
                    self.toast_error(e);
                    Task::none()
                }
            },
            TemplatesMsg::CustomDelete(id) => {
                self.confirm(
                    "Delete custom template?",
                    "The template is removed from Patchwork. Projects already created with it are not affected.",
                    "Delete template",
                    true,
                    PendingAction::DeleteLocalTemplate { id },
                );
                Task::none()
            }
            TemplatesMsg::CustomDeleted(result) => match result {
                Ok(msg) => {
                    self.templates.custom_templates = self.db.local_templates();
                    if let Some(id) = self.templates.custom.id {
                        if !self.templates.custom_templates.iter().any(|r| r.id == id) {
                            self.templates.custom = CustomTemplateForm { license: "MIT".into(), ..CustomTemplateForm::default() };
                        }
                    }
                    self.ensure_selected_template();
                    self.toast_success(msg);
                    Task::none()
                }
                Err(e) => {
                    self.toast_error(e);
                    Task::none()
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_custom_extra_files_and_ignores_bad_json() {
        assert_eq!(parse_extra_files(r#"[["src/main.rs","fn main() {}"]]"#), vec![("src/main.rs".to_string(), "fn main() {}".to_string())]);
        assert!(parse_extra_files("not json").is_empty());
        assert!(parse_extra_files("").is_empty());
    }

    #[test]
    fn custom_row_converts_to_project_template() {
        let row = LocalTemplateRow {
            id: 7,
            name: "My starter".into(),
            description: "desc".into(),
            readme: "# Hi".into(),
            gitignore: "target/".into(),
            license: "Apache-2.0".into(),
            extra_files_json: r#"[["hello.txt","hello"]]"#.into(),
            created_at: 0,
        };
        let template = custom_row_template(&row);
        assert_eq!(template.key, "custom-7");
        assert_eq!(template.name, "My starter");
        assert!(!template.builtin);
        assert_eq!(template.extra_files.len(), 1);
        assert_eq!(template.extra_files[0].0, "hello.txt");
        assert_eq!(template.license, "Apache-2.0");
    }

    #[test]
    fn license_and_owner_validation() {
        assert_eq!(validate_local_license("mit").unwrap(), "MIT");
        assert_eq!(validate_local_license("").unwrap(), "None");
        assert!(validate_local_license("unknown").is_err());
        assert_eq!(optional_owner("  ").unwrap(), None);
        assert_eq!(optional_owner(" acme ").unwrap(), Some("acme".into()));
        assert!(optional_owner("acme/repo").is_err());
    }

    #[test]
    fn unescape_newlines_converts_escaped_sequences() {
        assert_eq!(unescape_newlines("# Title\\n\\nBody"), "# Title\n\nBody");
        assert_eq!(unescape_newlines("a\\r\\nb"), "a\nb");
    }
}
