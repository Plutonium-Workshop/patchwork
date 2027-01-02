//! GitHub Actions REST endpoints: workflows, runs, jobs, logs and control actions.

use super::types::*;
use super::{repo_api, ApiError, GitHub};
use reqwest::Method;
use serde_json::{json, Value};
use std::io::Read;

impl GitHub {
    pub async fn workflows(&self, owner: &str, repo: &str) -> Result<Vec<Workflow>, ApiError> {
        let v: Value = self.get_json(&format!("{}/actions/workflows", repo_api(owner, repo)), &[("per_page", "100".into())]).await?;
        let workflows = v.get("workflows").cloned().unwrap_or(Value::Array(vec![]));
        serde_json::from_value(workflows).map_err(|e| ApiError::other(format!("Unexpected workflows response: {e}")))
    }

    /// Lists workflow runs for a repository (optionally for one workflow) with simple paging.
    pub async fn workflow_runs(&self, owner: &str, repo: &str, workflow_id: Option<i64>, status: Option<&str>, branch: Option<&str>, page: u32) -> Result<(u64, Vec<WorkflowRun>), ApiError> {
        let base = match workflow_id {
            Some(id) => format!("{}/actions/workflows/{}/runs", repo_api(owner, repo), id),
            None => format!("{}/actions/runs", repo_api(owner, repo)),
        };
        let mut q: Vec<(&str, String)> = vec![("per_page", "30".to_string()), ("page", page.to_string())];
        if let Some(s) = status.filter(|s| !s.is_empty() && *s != "all") {
            q.push(("status", s.to_string()));
        }
        if let Some(b) = branch.filter(|b| !b.trim().is_empty()) {
            q.push(("branch", b.trim().to_string()));
        }
        let v: Value = self.get_json(&base, &q).await?;
        let total = v.get("total_count").and_then(|t| t.as_u64()).unwrap_or(0);
        let runs = v.get("workflow_runs").cloned().unwrap_or(Value::Array(vec![]));
        let runs: Vec<WorkflowRun> = serde_json::from_value(runs).map_err(|e| ApiError::other(format!("Unexpected workflow runs response: {e}")))?;
        Ok((total, runs))
    }

    pub async fn pull_request_workflow_runs(&self, owner: &str, repo: &str, pr_number: u64) -> Result<Vec<WorkflowRun>, ApiError> {
        let all = self.workflow_runs(owner, repo, None, None, None, 1).await?.1;
        Ok(all.into_iter().filter(|r| r.pull_requests.iter().any(|p| p.get("number").and_then(|n| n.as_u64()) == Some(pr_number))).collect())
    }

    pub async fn workflow_run(&self, owner: &str, repo: &str, run_id: i64) -> Result<WorkflowRun, ApiError> {
        self.get_json(&format!("{}/actions/runs/{}", repo_api(owner, repo), run_id), &[]).await
    }

    pub async fn workflow_run_jobs(&self, owner: &str, repo: &str, run_id: i64) -> Result<Vec<WorkflowJob>, ApiError> {
        let v: Value = self
            .get_json(&format!("{}/actions/runs/{}/jobs", repo_api(owner, repo), run_id), &[("per_page", "100".into())])
            .await?;
        let jobs = v.get("jobs").cloned().unwrap_or(Value::Array(vec![]));
        serde_json::from_value(jobs).map_err(|e| ApiError::other(format!("Unexpected jobs response: {e}")))
    }

    /// Downloads a job log. GitHub returns a zip archive for the log download endpoint.
    pub async fn job_logs(&self, owner: &str, repo: &str, job_id: i64) -> Result<String, ApiError> {
        let bytes = self
            .get_bytes(&format!("{}/actions/jobs/{}/logs", repo_api(owner, repo), job_id), None)
            .await?;
        // Log downloads are zip archives; also accept plain text defensively.
        if bytes.len() >= 4 && &bytes[0..2] == b"PK" {
            let cursor = std::io::Cursor::new(bytes);
            let mut archive = zip::ZipArchive::new(cursor).map_err(|e| ApiError::other(format!("Could not read job log archive: {e}")))?;
            let mut out = String::new();
            let mut names: Vec<String> = (0..archive.len()).filter_map(|i| archive.by_index(i).ok().map(|f| f.name().to_string())).collect();
            names.sort();
            for name in names {
                if let Ok(mut file) = archive.by_name(&name) {
                    let mut text = String::new();
                    let _ = file.read_to_string(&mut text);
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str(&text);
                }
            }
            Ok(out)
        } else {
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        }
    }

    pub async fn cancel_workflow_run(&self, owner: &str, repo: &str, run_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::POST, &format!("{}/actions/runs/{}/cancel", repo_api(owner, repo), run_id), None).await
    }

    pub async fn rerun_workflow_run(&self, owner: &str, repo: &str, run_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::POST, &format!("{}/actions/runs/{}/rerun", repo_api(owner, repo), run_id), None).await
    }

    pub async fn rerun_failed_jobs(&self, owner: &str, repo: &str, run_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::POST, &format!("{}/actions/runs/{}/rerun-failed-jobs", repo_api(owner, repo), run_id), None).await
    }

    pub async fn enable_workflow(&self, owner: &str, repo: &str, workflow_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::PUT, &format!("{}/actions/workflows/{}/enable", repo_api(owner, repo), workflow_id), None).await
    }

    pub async fn disable_workflow(&self, owner: &str, repo: &str, workflow_id: i64) -> Result<(), ApiError> {
        self.send_empty(Method::PUT, &format!("{}/actions/workflows/{}/disable", repo_api(owner, repo), workflow_id), None).await
    }

    /// Dispatches a workflow_dispatch event (used to manually run a workflow).
    pub async fn dispatch_workflow(&self, owner: &str, repo: &str, workflow_id: i64, r#ref: &str, inputs: Value) -> Result<(), ApiError> {
        let mut payload = json!({ "ref": r#ref });
        if inputs.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
            payload["inputs"] = inputs;
        }
        self.send_empty(Method::POST, &format!("{}/actions/workflows/{}/dispatches", repo_api(owner, repo), workflow_id), Some(&payload)).await
    }

    /// Reads a workflow file from the repository and returns its `workflow_dispatch` inputs.
    /// Returns an error when the workflow has no `workflow_dispatch` trigger.
    pub async fn workflow_dispatch_inputs(&self, owner: &str, repo: &str, path: &str) -> Result<Vec<WorkflowInputDef>, ApiError> {
        let items = self.contents(owner, repo, path, None).await?;
        let item = items
            .into_iter()
            .find(|i| i.is_file())
            .ok_or_else(|| ApiError::other("The workflow file could not be read from this repository."))?;
        let raw = if let Some(bytes) = item.decoded_content() {
            String::from_utf8_lossy(&bytes).into_owned()
        } else if let Some(url) = item.download_url.as_deref() {
            self.get_text(url, None).await?
        } else {
            return Err(ApiError::other("The workflow file is too large to load its dispatch inputs."));
        };
        parse_workflow_dispatch_inputs(&raw).ok_or_else(|| ApiError::other("This workflow has no workflow_dispatch trigger."))
    }

    /// Loads the `workflow_dispatch` inputs and the repository's default branch together.
    pub async fn workflow_dispatch_setup(&self, owner: &str, repo: &str, path: &str) -> Result<(Vec<WorkflowInputDef>, String), ApiError> {
        let (defs, repo_info) = tokio::join!(
            self.workflow_dispatch_inputs(owner, repo, path),
            self.repo(owner, repo),
        );
        let defs = defs?;
        let default_ref = repo_info
            .map(|r| r.default_branch)
            .ok()
            .filter(|b| !b.trim().is_empty())
            .unwrap_or_else(|| "main".into());
        Ok((defs, default_ref))
    }

    /// Lists artifacts attached to a workflow run.
    pub async fn workflow_run_artifacts(&self, owner: &str, repo: &str, run_id: i64) -> Result<Vec<WorkflowArtifact>, ApiError> {
        let v: Value = self
            .get_json(
                &format!("{}/actions/runs/{}/artifacts", repo_api(owner, repo), run_id),
                &[("per_page", "100".into())],
            )
            .await?;
        let artifacts = v.get("artifacts").cloned().unwrap_or(Value::Array(vec![]));
        serde_json::from_value(artifacts).map_err(|e| ApiError::other(format!("Unexpected artifacts response: {e}")))
    }

    /// Downloads the zip archive for an artifact through the authenticated API.
    pub async fn download_artifact(&self, owner: &str, repo: &str, artifact_id: i64) -> Result<Vec<u8>, ApiError> {
        self.get_bytes(
            &format!("{}/actions/artifacts/{}/zip", repo_api(owner, repo), artifact_id),
            Some("application/zip"),
        )
        .await
    }

    /// Open issues and pull requests in a repository, used by the Projects v2 item picker.
    pub async fn project_candidates(&self, owner: &str, repo: &str) -> Result<Vec<ProjectItemCandidate>, ApiError> {
        let issues = self.issues(owner, repo, "open", None, None, None, "updated", 1).await?;
        let pulls = self.pulls(owner, repo, "open", None, None, 1).await?;
        let mut out: Vec<ProjectItemCandidate> = Vec::new();
        for issue in issues.items {
            if issue.node_id.is_empty() {
                continue;
            }
            out.push(ProjectItemCandidate {
                node_id: issue.node_id,
                title: issue.title,
                number: issue.number,
                kind: "Issue".into(),
            });
        }
        for pull in pulls.items {
            if pull.node_id.is_empty() {
                continue;
            }
            out.push(ProjectItemCandidate {
                node_id: pull.node_id,
                title: pull.title,
                number: pull.number,
                kind: "PullRequest".into(),
            });
        }
        out.sort_by(|a, b| b.number.cmp(&a.number));
        Ok(out)
    }
}

fn strip_yaml_comment(line: &str) -> &str {
    let mut quote: Option<char> = None;
    let bytes = line.as_bytes();
    for (i, ch) in line.char_indices() {
        match ch {
            '\'' | '"' => {
                if quote == Some(ch) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(ch);
                }
            }
            '#' if quote.is_none() && (i == 0 || bytes.get(i.wrapping_sub(1)).map(|b| b.is_ascii_whitespace()).unwrap_or(false)) => {
                return line[..i].trim_end();
            }
            _ => {}
        }
    }
    line.trim_end()
}

fn yaml_indent(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ').count()
}

fn yaml_key(line: &str) -> &str {
    line.split_once(':').map(|(k, _)| k).unwrap_or(line).trim().trim_matches(|c| c == '\'' || c == '"'
    )
}

fn yaml_value(line: &str) -> &str {
    line.split_once(':').map(|(_, v)| v.trim()).unwrap_or("")
}

fn yaml_scalar(value: &str) -> String {
    let v = value.trim();
    if v.len() >= 2 {
        let first = v.chars().next().unwrap();
        let last = v.chars().last().unwrap();
        if (first == '\'' && last == '\'') || (first == '"' && last == '"') {
            let inner = &v[1..v.len() - 1];
            return if first == '"' { inner.replace("\\\"", "\"").replace("\\\\", "\\") } else { inner.replace("''", "'") };
        }
    }
    v.to_string()
}

fn yaml_inline_list(value: &str) -> Option<Vec<String>> {
    let v = value.trim();
    let inner = v.strip_prefix('[')?.strip_suffix(']')?;
    if inner.trim().is_empty() {
        return Some(Vec::new());
    }
    Some(inner.split(',').map(yaml_scalar).filter(|s| !s.is_empty()).collect())
}

/// Parses the `on.workflow_dispatch.inputs` block of a workflow YAML file. Returns `None` when
/// the workflow does not declare a `workflow_dispatch` trigger. This is a small indentation-
/// based YAML reader so Patchwork does not need a YAML dependency for one small block.
pub(crate) fn parse_workflow_dispatch_inputs(yaml: &str) -> Option<Vec<WorkflowInputDef>> {
    let lines: Vec<(usize, &str)> = yaml
        .lines()
        .map(|raw| {
            let clean = strip_yaml_comment(raw);
            (yaml_indent(clean), clean.trim())
        })
        .filter(|(_, text)| !text.is_empty())
        .collect();

    let mut wf_idx: Option<usize> = None;
    for (i, (_, text)) in lines.iter().enumerate() {
        if let Some(rest) = text.strip_prefix("on:") {
            let rest = rest.trim();
            if rest == "workflow_dispatch" || rest.contains("[workflow_dispatch") || rest.contains("workflow_dispatch]") || rest.contains("workflow_dispatch,") {
                return Some(Vec::new());
            }
        }
        let key = yaml_key(text);
        if key == "workflow_dispatch" && text.contains(':') {
            let value = yaml_value(text).trim();
            if value == "{}" || (!value.is_empty() && !value.starts_with('|') && !value.starts_with('>')) {
                // An inline value that is not a mapping is still a dispatch trigger without inputs.
                if value == "{}" || value == "null" || value == "~" {
                    return Some(Vec::new());
                }
            }
            wf_idx = Some(i);
            break;
        }
        if key == "on" {
            // `on:` followed by a sequence (`- workflow_dispatch`) is handled below.
            continue;
        }
    }
    if wf_idx.is_none() {
        // Support sequence-style triggers: `on:` then `  - workflow_dispatch`.
        for i in 0..lines.len() {
            if yaml_key(lines[i].1) == "on" && lines[i].1.ends_with(':') {
                for (_, text) in lines.iter().skip(i + 1) {
                    let item = text.trim_start_matches('-').trim();
                    if item == "workflow_dispatch" {
                        return Some(Vec::new());
                    }
                }
            }
        }
        return None;
    }
    let wf_idx = wf_idx.unwrap();
    let wf_indent = lines[wf_idx].0;
    let block_end = lines
        .iter()
        .enumerate()
        .skip(wf_idx + 1)
        .find(|(_, (indent, _))| *indent <= wf_indent)
        .map(|(i, _)| i)
        .unwrap_or(lines.len());
    let block = &lines[wf_idx + 1..block_end];
    let inputs_pos = match block.iter().position(|(indent, text)| *indent > wf_indent && yaml_key(text) == "inputs" && text.contains(':')) {
        Some(pos) => pos,
        None => return Some(Vec::new()),
    };
    let inputs_indent = block[inputs_pos].0;
    if yaml_value(block[inputs_pos].1) == "{}" {
        return Some(Vec::new());
    }
    let rest = &block[inputs_pos + 1..];
    let entry_indent = match rest.iter().find(|(indent, _)| *indent > inputs_indent).map(|(indent, _)| *indent) {
        Some(indent) => indent,
        None => return Some(Vec::new()),
    };
    let mut defs: Vec<WorkflowInputDef> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        let (indent, text) = rest[i];
        if indent < entry_indent {
            break;
        }
        if indent != entry_indent || !text.contains(':') || text.starts_with('-') {
            i += 1;
            continue;
        }
        let name = yaml_scalar(yaml_key(text));
        let inline_default = yaml_value(text).trim().to_string();
        let mut def = WorkflowInputDef { name: name.clone(), kind: "string".into(), default_value: String::new(), ..Default::default() };
        let mut j = i + 1;
        let mut options_block_indent: Option<usize> = None;
        while j < rest.len() {
            let (pindent, ptext) = rest[j];
            if pindent <= entry_indent {
                break;
            }
            if let Some(opt_indent) = options_block_indent {
                if pindent >= opt_indent && ptext.starts_with('-') {
                    let item = yaml_scalar(ptext.trim_start_matches('-').trim());
                    if !item.is_empty() {
                        def.options.push(item);
                    }
                    j += 1;
                    continue;
                }
                if pindent < opt_indent {
                    options_block_indent = None;
                }
            }
            if ptext.starts_with('-') && def.options.is_empty() && yaml_key(ptext).is_empty() {
                let item = yaml_scalar(ptext.trim_start_matches('-').trim());
                if !item.is_empty() {
                    def.options.push(item);
                }
                j += 1;
                continue;
            }
            if ptext.contains(':') {
                let key = yaml_key(ptext);
                let value = yaml_value(ptext);
                match key {
                    "description" => def.description = yaml_scalar(value),
                    "required" => def.required = value.eq_ignore_ascii_case("true"),
                    "default" => {
                        def.default_value = if value == "true" || value == "false" {
                            value.to_ascii_lowercase()
                        } else {
                            yaml_scalar(value)
                        };
                    }
                    "type" => {
                        let kind = yaml_scalar(value).to_ascii_lowercase();
                        def.kind = if kind.is_empty() { "string".into() } else { kind };
                    }
                    "options" => {
                        if let Some(list) = yaml_inline_list(value) {
                            def.options = list;
                        } else if value.trim().is_empty() {
                            options_block_indent = Some(pindent);
                        }
                    }
                    _ => {}
                }
            }
            j += 1;
        }
        if !inline_default.is_empty() && !inline_default.starts_with('|') && !inline_default.starts_with('>') {
            def.default_value = yaml_scalar(&inline_default);
        }
        if def.default_value.is_empty() && def.kind == "choice" {
            if let Some(first) = def.options.first() {
                def.default_value = first.clone();
            }
        }
        if !def.name.is_empty() {
            defs.push(def);
        }
        i = j;
    }
    Some(defs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dispatch_inputs_and_types() {
        let yaml = r#"
name: CI
on:
  push:
    branches: [main]
  workflow_dispatch:
    inputs:
      release_tag:
        description: 'Tag to publish'
        required: true
        type: string
      dry_run:
        description: Skip upload
        type: boolean
        default: true
      channel:
        description: Release channel
        type: choice
        options:
          - stable
          - beta
        default: beta
      target:
        type: environment
"#;
        let defs = parse_workflow_dispatch_inputs(yaml).expect("dispatch trigger");
        assert_eq!(defs.len(), 4);
        assert_eq!(defs[0].name, "release_tag");
        assert!(defs[0].required);
        assert_eq!(defs[0].description, "Tag to publish");
        assert_eq!(defs[1].kind, "boolean");
        assert_eq!(defs[1].default_value, "true");
        assert_eq!(defs[2].kind, "choice");
        assert_eq!(defs[2].options, vec!["stable".to_string(), "beta".to_string()]);
        assert_eq!(defs[2].default_value, "beta");
        assert_eq!(defs[3].kind, "environment");
    }

    #[test]
    fn dispatch_trigger_without_inputs_or_missing() {
        assert_eq!(parse_workflow_dispatch_inputs("on: [push, workflow_dispatch]\n"), Some(vec![]));
        assert_eq!(parse_workflow_dispatch_inputs("on:\n  workflow_dispatch:\n"), Some(vec![]));
        assert_eq!(parse_workflow_dispatch_inputs("on:\n  push:\n"), None);
        let defs = parse_workflow_dispatch_inputs("on: workflow_dispatch\n").unwrap();
        assert!(defs.is_empty());
    }

    #[test]
    fn parses_inline_options_and_comments() {
        let yaml = r#"
on:
  workflow_dispatch:
    inputs:
      mode: # pick one
        type: choice
        options: [fast, full]
        default: fast # default
"#;
        let defs = parse_workflow_dispatch_inputs(yaml).unwrap();
        assert_eq!(defs[0].options, vec!["fast", "full"]);
        assert_eq!(defs[0].default_value, "fast");
    }
}
