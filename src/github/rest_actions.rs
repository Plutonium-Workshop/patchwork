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
}
