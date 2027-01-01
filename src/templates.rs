//! Repository templates and local project scaffolding.
//!
//! Built-in templates provide small, real starter projects. Users can also supply
//! custom templates (rendered by the UI) through [`ProjectTemplate`]. All files are
//! written safely inside the selected destination folder and the new project is
//! initialized with Git.

use std::fs;
use std::path::{Component, Path, PathBuf};

/// A repository/project template.
#[derive(Clone, Debug)]
pub struct ProjectTemplate {
    pub key: String,
    pub name: String,
    pub description: String,
    pub language: String,
    pub readme: String,
    pub gitignore: String,
    pub license: String,
    pub extra_files: Vec<(String, String)>,
    pub builtin: bool,
}

/// Result of scaffolding a local project.
#[derive(Clone, Debug)]
pub struct ProjectResult {
    pub path: PathBuf,
    pub files: Vec<String>,
    pub git_initialized: bool,
    pub git_error: Option<String>,
}

/// License options shown by the template UI. Every option has a real license text
/// implemented in [`render_license`].
pub fn license_choices() -> &'static [&'static str] {
    &["None", "MIT", "Apache-2.0"]
}

/// Returns the built-in local project templates.
pub fn builtin_templates() -> Vec<ProjectTemplate> {
    vec![
        ProjectTemplate {
            key: "minimal".into(),
            name: "Minimal".into(),
            description: "A clean folder with a README, .gitignore and optional license.".into(),
            language: "Any".into(),
            readme: "# {{name}}\n\nA new project initialized with Patchwork.\n\n## Getting started\n\nAdd your files, commit them, and start building.\n".into(),
            gitignore: general_gitignore(),
            license: "MIT".into(),
            extra_files: vec![],
            builtin: true,
        },
        ProjectTemplate {
            key: "rust-cli".into(),
            name: "Rust CLI".into(),
            description: "A Cargo binary crate with a ready-to-run main.rs.".into(),
            language: "Rust".into(),
            readme: "# {{name}}\n\nA Rust command-line application created with Patchwork.\n\n## Build & run\n\n```sh\ncargo run\ncargo build --release\n```\n".into(),
            gitignore: "/target/\n**/*.rs.bk\n*.pdb\n.DS_Store\nThumbs.db\n.env\n".into(),
            license: "MIT".into(),
            extra_files: vec![
                (
                    "Cargo.toml".into(),
                    r#"[package]
name = "{{package_name}}"
version = "0.1.0"
edition = "2021"
description = "A Rust CLI project"
license = "MIT"

[dependencies]
"#
                    .into(),
                ),
                (
                    "src/main.rs".into(),
                    r#"fn main() {
    println!("Hello from {{name}}!");
}
"#
                    .into(),
                ),
            ],
            builtin: true,
        },
        ProjectTemplate {
            key: "web-app".into(),
            name: "Web App".into(),
            description: "A static HTML, CSS and JavaScript starter with no build step.".into(),
            language: "HTML/CSS/JS".into(),
            readme: "# {{name}}\n\nA small static web application created with Patchwork.\n\n## Run\n\nOpen `index.html` in a browser, or serve the folder with any static web server.\n".into(),
            gitignore: "node_modules/\ndist/\nbuild/\n.env\n.env.local\n*.log\n.DS_Store\nThumbs.db\n".into(),
            license: "MIT".into(),
            extra_files: vec![
                (
                    "index.html".into(),
                    r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>{{name}}</title>
  <link rel="stylesheet" href="styles.css">
</head>
<body>
  <main class="shell">
    <h1>{{name}}</h1>
    <p id="status">Your web app is ready.</p>
    <button id="action" type="button">Click me</button>
  </main>
  <script src="app.js"></script>
</body>
</html>
"#
                    .into(),
                ),
                (
                    "styles.css".into(),
                    r#":root {
  color-scheme: dark;
  font-family: system-ui, -apple-system, "Segoe UI", sans-serif;
}

body {
  margin: 0;
  min-height: 100vh;
  display: grid;
  place-items: center;
  background: #0e1116;
  color: #e6edf3;
}

.shell {
  max-width: 34rem;
  padding: 2rem;
  text-align: center;
}

button {
  margin-top: 1rem;
  padding: 0.6rem 1.2rem;
  border-radius: 0.5rem;
  border: 1px solid #30363d;
  background: #1f6feb;
  color: #ffffff;
  font-size: 1rem;
  cursor: pointer;
}

button:hover {
  background: #388bfd;
}
"#
                    .into(),
                ),
                (
                    "app.js".into(),
                    r#"const button = document.getElementById("action");
const status = document.getElementById("status");
let clicks = 0;

button.addEventListener("click", () => {
  clicks += 1;
  status.textContent = `Button clicked ${clicks} time${clicks === 1 ? "" : "s"}.`;
});
"#
                    .into(),
                ),
            ],
            builtin: true,
        },
        ProjectTemplate {
            key: "python".into(),
            name: "Python".into(),
            description: "A Python project with a pyproject.toml and runnable main.py.".into(),
            language: "Python".into(),
            readme: "# {{name}}\n\nA Python project created with Patchwork.\n\n## Run\n\n```sh\npython main.py\n```\n".into(),
            gitignore: "__pycache__/\n*.py[cod]\n*.pyo\n.venv/\nvenv/\nenv/\ndist/\nbuild/\n*.egg-info/\n.pytest_cache/\n.env\n.DS_Store\nThumbs.db\n".into(),
            license: "MIT".into(),
            extra_files: vec![
                (
                    "pyproject.toml".into(),
                    r#"[project]
name = "{{package_name}}"
version = "0.1.0"
description = "A Python project"
requires-python = ">=3.9"

[tool.setuptools]
py-modules = ["main"]
"#
                    .into(),
                ),
                (
                    "main.py".into(),
                    r#""""Entry point for {{name}}."""


def main() -> None:
    print("Hello from {{name}}!")


if __name__ == "__main__":
    main()
"#
                    .into(),
                ),
            ],
            builtin: true,
        },
        ProjectTemplate {
            key: "node-js".into(),
            name: "Node.js".into(),
            description: "A small Node.js starter with package.json and index.js.".into(),
            language: "JavaScript".into(),
            readme: "# {{name}}\n\nA Node.js project created with Patchwork.\n\n## Run\n\n```sh\nnpm start\n```\n".into(),
            gitignore: "node_modules/\ndist/\ncoverage/\n.env\n.env.local\nnpm-debug.log*\nyarn-debug.log*\nyarn-error.log*\n.DS_Store\nThumbs.db\n".into(),
            license: "MIT".into(),
            extra_files: vec![
                (
                    "package.json".into(),
                    r#"{
  "name": "{{package_name}}",
  "version": "0.1.0",
  "description": "A Node.js project",
  "main": "index.js",
  "scripts": {
    "start": "node index.js"
  },
  "license": "MIT"
}
"#
                    .into(),
                ),
                (
                    "index.js".into(),
                    r#"console.log("Hello from {{name}}!");
"#
                    .into(),
                ),
            ],
            builtin: true,
        },
    ]
}

fn general_gitignore() -> String {
    ".DS_Store\nThumbs.db\n*.log\n.env\n.env.local\ndist/\nbuild/\n".into()
}

/// Returns the `.gitignore` content for a built-in template key, falling back to a
/// general-purpose ignore list.
pub fn gitignore_for(template_key: &str) -> String {
    builtin_templates()
        .into_iter()
        .find(|t| t.key == template_key)
        .map(|t| t.gitignore)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(general_gitignore)
}

/// Converts a display project name into a safe package name (lowercase, hyphenated).
pub fn package_name_for(project_name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in project_name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.extend(ch.to_ascii_lowercase().to_string().chars());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        "project".into()
    } else {
        out
    }
}

/// Validates a project folder name. Returns the trimmed name or a readable error.
pub fn validate_project_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Enter a project name.".into());
    }
    if name.chars().count() > 100 {
        return Err("Project name must be 100 characters or fewer.".into());
    }
    if name == "." || name == ".." {
        return Err("Project name cannot be '.' or '..'.".into());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err("Project name cannot end with a dot or space.".into());
    }
    if name.chars().any(|c| c.is_control()) {
        return Err("Project name cannot contain control characters.".into());
    }
    if let Some(bad) = name.chars().find(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')) {
        return Err(format!("Project name cannot contain '{bad}'."));
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return Err("That name is reserved by Windows. Choose another project name.".into());
    }
    Ok(name.to_string())
}

fn replace_placeholders(text: &str, project_name: &str, package_name: &str) -> String {
    text.replace("{{name}}", project_name)
        .replace("{{package_name}}", package_name)
}

/// Renders README content for a project.
pub fn render_readme(project_name: &str, template: &ProjectTemplate) -> String {
    let package = package_name_for(project_name);
    let rendered = replace_placeholders(template.readme.trim(), project_name, &package);
    if rendered.contains(project_name) || rendered.starts_with("# ") {
        if rendered.is_empty() {
            format!("# {project_name}\n")
        } else {
            let mut s = rendered;
            if !s.ends_with('\n') {
                s.push('\n');
            }
            s
        }
    } else if rendered.is_empty() {
        format!("# {project_name}\n")
    } else {
        format!("# {project_name}\n\n{rendered}\n")
    }
}

/// Renders standard license text. `kind` must be one of [`license_choices`].
/// `"None"` or an empty value returns an empty string.
pub fn render_license(kind: &str, author: &str, year: i32) -> String {
    let trimmed = kind.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return String::new();
    }
    let holder = author.trim();
    let holder = if holder.is_empty() { "The Authors" } else { holder };
    match trimmed {
        "MIT" | "mit" => format!(
            "MIT License\n\nCopyright (c) {year} {holder}\n\n\
Permission is hereby granted, free of charge, to any person obtaining a copy\n\
of this software and associated documentation files (the \"Software\"), to deal\n\
in the Software without restriction, including without limitation the rights\n\
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell\n\
copies of the Software, and to permit persons to whom the Software is\n\
furnished to do so, subject to the following conditions:\n\n\
The above copyright notice and this permission notice shall be included in all\n\
copies or substantial portions of the Software.\n\n\
THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR\n\
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,\n\
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE\n\
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER\n\
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,\n\
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE\n\
SOFTWARE.\n"
        ),
        "Apache-2.0" | "apache-2.0" | "Apache 2.0" => APACHE_2_0
            .replace("[yyyy]", &year.to_string())
            .replace("[name of copyright owner]", holder),
        other => format!("Unsupported license: {other}"),
    }
}

fn validate_relative_path(rel: &str) -> Result<PathBuf, String> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return Err("Template file path cannot be empty.".into());
    }
    if trimmed.contains('\0') {
        return Err("Template file path contains an invalid character.".into());
    }
    let normalized = trimmed.replace('\\', "/");
    if normalized.starts_with('/') {
        return Err(format!("Template file path must be relative: {rel}"));
    }
    let bytes = normalized.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Err(format!("Template file path must be relative: {rel}"));
    }
    let mut out = PathBuf::new();
    let mut first = true;
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            if part.is_empty() {
                continue;
            }
            continue;
        }
        if part == ".." {
            return Err(format!("Template file path cannot leave the project folder: {rel}"));
        }
        if first && part.eq_ignore_ascii_case(".git") {
            return Err("Template files cannot write inside the .git folder.".into());
        }
        let component = Path::new(part);
        match component.components().next() {
            Some(Component::Normal(_)) => {
                out.push(part);
                first = false;
            }
            _ => return Err(format!("Invalid template file path: {rel}")),
        }
    }
    if out.as_os_str().is_empty() {
        return Err("Template file path cannot be empty.".into());
    }
    Ok(out)
}

/// Creates a local project from a template inside `dest_root`.
///
/// Refuses to overwrite a non-empty folder. Writes starter files, optional
/// README.md / .gitignore / LICENSE files, then initializes a Git repository.
pub fn create_local_project(
    dest_root: &Path,
    project_name: &str,
    template: &ProjectTemplate,
    include_readme: bool,
    include_gitignore: bool,
    license: &str,
    license_author: &str,
    default_branch: &str,
) -> Result<ProjectResult, String> {
    let name = validate_project_name(project_name)?;
    let license_kind = if license.trim().is_empty() { "None" } else { license.trim() };
    if !license_kind.eq_ignore_ascii_case("none")
        && !license_choices().iter().any(|l| l.eq_ignore_ascii_case(license_kind))
    {
        return Err(format!("Unsupported license: {license_kind}"));
    }
    let destination = dest_root.join(&name);
    if destination.exists() {
        if !destination.is_dir() {
            return Err(format!("A file already exists at {}", destination.display()));
        }
        let mut entries = fs::read_dir(&destination)
            .map_err(|e| format!("Could not inspect destination folder: {e}"))?;
        if entries.next().is_some() {
            return Err(format!(
                "The folder {} already exists and is not empty. Choose another name or location.",
                destination.display()
            ));
        }
    }
    let package_name = package_name_for(&name);
    let mut written_extra_readme: Option<String> = None;
    let mut written_extra_gitignore: Option<String> = None;

    // Validate every extra path before creating the destination folder so a bad
    // template never leaves partial files behind.
    let mut validated: Vec<(PathBuf, String)> = Vec::new();
    for (rel, content) in &template.extra_files {
        let safe = validate_relative_path(rel)?;
        let key = safe.to_string_lossy().replace('\\', "/");
        let content = replace_placeholders(content, &name, &package_name);
        if key.eq_ignore_ascii_case("README.md") {
            written_extra_readme = Some(content);
            continue;
        }
        if key.eq_ignore_ascii_case(".gitignore") {
            written_extra_gitignore = Some(content);
            continue;
        }
        if key.eq_ignore_ascii_case("LICENSE") {
            // The selected license option controls LICENSE; do not let a template
            // overwrite it silently.
            continue;
        }
        validated.push((safe, content));
    }

    // Precompute optional files so rendering/license errors surface before writing.
    let readme_content = if include_readme {
        Some(render_readme(&name, template))
    } else {
        written_extra_readme.filter(|c| !c.trim().is_empty())
    };
    let gitignore_content = if include_gitignore {
        Some(if template.gitignore.trim().is_empty() {
            gitignore_for(&template.key)
        } else {
            replace_placeholders(&template.gitignore, &name, &package_name)
        })
    } else {
        written_extra_gitignore.filter(|c| !c.trim().is_empty())
    };
    let license_content = if !license_kind.eq_ignore_ascii_case("none") {
        let year = chrono::Local::now().format("%Y").to_string().parse::<i32>().unwrap_or(2026);
        let content = render_license(license_kind, license_author, year);
        if content.is_empty() || content.starts_with("Unsupported license") {
            return Err(format!("Unsupported license: {license_kind}"));
        }
        Some(content)
    } else {
        None
    };

    fs::create_dir_all(&destination)
        .map_err(|e| format!("Could not create project folder: {e}"))?;
    let mut files: Vec<String> = Vec::new();
    let mut write_file = |rel_path: &Path, content: &str, display: String| -> Result<(), String> {
        let full = destination.join(rel_path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Could not create folder for {display}: {e}"))?;
        }
        fs::write(&full, content).map_err(|e| format!("Could not write {display}: {e}"))?;
        files.push(display);
        Ok(())
    };

    for (rel, content) in validated {
        let display = rel.to_string_lossy().replace('\\', "/");
        write_file(&rel, &content, display)?;
    }

    if let Some(content) = readme_content {
        write_file(Path::new("README.md"), &content, "README.md".into())?;
    }
    if let Some(content) = gitignore_content {
        write_file(Path::new(".gitignore"), &content, ".gitignore".into())?;
    }
    if let Some(content) = license_content {
        write_file(Path::new("LICENSE"), &content, "LICENSE".into())?;
    }

    let (git_initialized, git_error) = match crate::git::init(&destination, default_branch) {
        Ok(_) => (true, None),
        Err(e) => (false, Some(e.0)),
    };

    Ok(ProjectResult {
        path: destination,
        files,
        git_initialized,
        git_error,
    })
}

const APACHE_2_0: &str = r##"                                 Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS

   APPENDIX: How to apply the Apache License to your work.

      To apply the Apache License to your work, attach the following
      boilerplate notice, with the fields enclosed by brackets "[]"
      replaced with your own identifying information. (Don't include
      the brackets!)  The text should be enclosed in the appropriate
      comment syntax for the file format. We also recommend that a
      file or class name and description of purpose be included on the
      same "printed page" as the copyright notice for easier
      identification within third-party archives.

   Copyright [yyyy] [name of copyright owner]

   Licensed under the Apache License, Version 2.0 (the "License");
   you may not use this file except in compliance with the License.
   You may obtain a copy of the License at

       http://www.apache.org/licenses/LICENSE-2.0

   Unless required by applicable law or agreed to in writing, software
   distributed under the License is distributed on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
   See the License for the specific language governing permissions and
   limitations under the License.
"##;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("patchwork-template-test-{}-{}-{}", std::process::id(), stamp, n))
    }

    #[test]
    fn builtin_templates_are_complete_and_unique() {
        let templates = builtin_templates();
        assert!(templates.len() >= 5);
        let mut keys = std::collections::HashSet::new();
        for t in &templates {
            assert!(keys.insert(t.key.clone()), "duplicate template key {}", t.key);
            assert!(!t.name.trim().is_empty());
            assert!(!t.description.trim().is_empty());
            assert!(!t.readme.trim().is_empty());
            assert!(!t.gitignore.trim().is_empty());
            assert!(t.builtin);
        }
        let rust = templates.iter().find(|t| t.key == "rust-cli").unwrap();
        assert!(rust.extra_files.iter().any(|(p, c)| p == "src/main.rs" && c.contains("fn main")));
        assert!(rust.extra_files.iter().any(|(p, _)| p == "Cargo.toml"));
    }

    #[test]
    fn project_name_validation() {
        assert_eq!(validate_project_name("  my-app  ").unwrap(), "my-app");
        for bad in ["", "   ", ".", "..", "a/b", "a\\b", "a:b", "con", "NUL", "bad.", "a*b", "a?b", "a|b", "a\"b", "a<b"] {
            assert!(validate_project_name(bad).is_err(), "expected {bad:?} to be rejected");
        }
        assert!(validate_project_name(&"a".repeat(101)).is_err());
        assert!(validate_project_name(&"a".repeat(100)).is_ok());
    }

    #[test]
    fn licenses_are_real_and_options_are_covered() {
        let mit = render_license("MIT", "Ada", 2026);
        assert!(mit.contains("MIT License"));
        assert!(mit.contains("Copyright (c) 2026 Ada"));
        assert!(mit.contains("THE SOFTWARE IS PROVIDED \"AS IS\""));
        let apache = render_license("Apache-2.0", "Ada", 2026);
        assert!(apache.contains("Apache License"));
        assert!(apache.contains("Version 2.0, January 2004"));
        assert!(apache.contains("Copyright 2026 Ada"));
        assert!(render_license("None", "Ada", 2026).is_empty());
        for choice in license_choices() {
            if *choice != "None" {
                let text = render_license(choice, "Ada", 2026);
                assert!(!text.is_empty());
                assert!(!text.starts_with("Unsupported"));
            }
        }
    }

    #[test]
    fn creates_rust_project_with_files_and_git() {
        let root = temp_dir();
        fs::create_dir_all(&root).unwrap();
        let rust = builtin_templates().into_iter().find(|t| t.key == "rust-cli").unwrap();
        let result = create_local_project(&root, "My Cool App", &rust, true, true, "MIT", "Ada", "main").unwrap();
        assert_eq!(result.path, root.join("My Cool App"));
        assert!(result.git_initialized, "git init failed: {:?}", result.git_error);
        assert!(result.path.join(".git").exists());
        assert!(result.files.iter().any(|f| f == "README.md"));
        assert!(result.files.iter().any(|f| f == ".gitignore"));
        assert!(result.files.iter().any(|f| f == "LICENSE"));
        assert!(result.files.iter().any(|f| f == "Cargo.toml"));
        assert!(result.files.iter().any(|f| f == "src/main.rs"));
        let readme = fs::read_to_string(result.path.join("README.md")).unwrap();
        assert!(readme.contains("My Cool App"));
        let cargo = fs::read_to_string(result.path.join("Cargo.toml")).unwrap();
        assert!(cargo.contains("name = \"my-cool-app\""));
        let main = fs::read_to_string(result.path.join("src/main.rs")).unwrap();
        assert!(main.contains("Hello from My Cool App!"));
        let ignore = fs::read_to_string(result.path.join(".gitignore")).unwrap();
        assert!(ignore.contains("target"));
        let license = fs::read_to_string(result.path.join("LICENSE")).unwrap();
        assert!(license.contains("MIT License"));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn optional_files_and_non_empty_destination() {
        let root = temp_dir();
        fs::create_dir_all(&root).unwrap();
        let minimal = builtin_templates().into_iter().find(|t| t.key == "minimal").unwrap();
        let result = create_local_project(&root, "demo", &minimal, false, false, "None", "", "main").unwrap();
        assert!(!result.path.join("README.md").exists());
        assert!(!result.path.join(".gitignore").exists());
        assert!(!result.path.join("LICENSE").exists());
        let err = create_local_project(&root, "demo", &minimal, true, true, "MIT", "", "main").unwrap_err();
        assert!(err.contains("not empty"), "unexpected error: {err}");
        let bad = create_local_project(&root, "demo2", &minimal, true, true, "NotALicense", "", "main").unwrap_err();
        assert!(bad.contains("Unsupported license"));
        fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn rejects_unsafe_template_paths() {
        let root = temp_dir();
        fs::create_dir_all(&root).unwrap();
        let mut tpl = builtin_templates().into_iter().find(|t| t.key == "minimal").unwrap();
        tpl.extra_files.push(("../escape.txt".into(), "nope".into()));
        let err = create_local_project(&root, "safe-demo", &tpl, true, true, "MIT", "", "main").unwrap_err();
        assert!(err.contains("cannot leave") || err.contains("Invalid"), "unexpected error: {err}");
        assert!(!root.join("escape.txt").exists());
        assert!(!root.join("safe-demo").exists(), "validation should happen before creating files");

        let mut tpl2 = builtin_templates().into_iter().find(|t| t.key == "minimal").unwrap();
        tpl2.extra_files.push((".git/config".into(), "bad".into()));
        assert!(create_local_project(&root, "safe-demo-2", &tpl2, true, true, "MIT", "", "main").is_err());
        fs::remove_dir_all(&root).ok();
    }
}
