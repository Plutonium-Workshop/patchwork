//! GraphQL operations for data that the REST API does not expose: contribution calendars,
//! pinned repositories, review-thread resolution, draft toggling and Projects v2.

use super::types::*;
use super::{ApiError, GitHub, RateInfo};
use serde::Deserialize;
use serde_json::{json, Value};

const CONTRIBUTIONS_QUERY: &str = r#"
query($login: String!) {
  user(login: $login) {
    contributionsCollection {
      contributionCalendar {
        totalContributions
        weeks {
          contributionDays { date contributionCount color weekday }
        }
      }
    }
  }
}"#;

const PINNED_QUERY: &str = r#"
query($login: String!) {
  user(login: $login) {
    pinnedItems(first: 6, types: [REPOSITORY]) {
      nodes {
        ... on Repository {
          nameWithOwner
          description
          stargazerCount
          url
          isPrivate
          primaryLanguage { name color }
        }
      }
    }
  }
}"#;

const CONVERT_DRAFT: &str = r#"
mutation($id: ID!) {
  convertPullRequestToDraft(input: { pullRequestId: $id }) {
    pullRequest { id isDraft }
  }
}"#;

const MARK_READY: &str = r#"
mutation($id: ID!) {
  markPullRequestReadyForReview(input: { pullRequestId: $id }) {
    pullRequest { id isDraft }
  }
}"#;

const REVIEW_THREADS_QUERY: &str = r#"
query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      reviewThreads(first: 100) {
        nodes {
          id
          isResolved
          isOutdated
          path
          line
          comments(first: 50) {
            nodes { databaseId author { login avatarUrl } body createdAt }
          }
        }
      }
    }
  }
}"#;

const RESOLVE_THREAD: &str = r#"
mutation($id: ID!) {
  resolveReviewThread(input: { threadId: $id }) {
    thread { id isResolved }
  }
}"#;

const UNRESOLVE_THREAD: &str = r#"
mutation($id: ID!) {
  unresolveReviewThread(input: { threadId: $id }) {
    thread { id isResolved }
  }
}"#;

const PROJECTS_QUERY: &str = r#"
query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    projectsV2(first: 20) {
      nodes {
        id
        number
        title
        shortDescription
        url
        closed
        readme
        items(first: 50) {
          nodes {
            id
            content {
              __typename
              ... on Issue { title number url state repository { nameWithOwner } }
              ... on PullRequest { title number url state repository { nameWithOwner } }
              ... on DraftIssue { title }
            }
            fieldValues(first: 20) {
              nodes {
                ... on ProjectV2ItemFieldTextValue { text }
                ... on ProjectV2ItemFieldNumberValue { number }
                ... on ProjectV2ItemFieldDateValue { date }
                ... on ProjectV2ItemFieldSingleSelectValue { name }
                ... on ProjectV2ItemFieldIterationValue { title }
              }
            }
          }
        }
      }
    }
  }
}"#;

const RATE_LIMIT_QUERY: &str = r#"
query {
  rateLimit { limit remaining resetAt }
}"#;

#[derive(Deserialize)]
struct ContributionsData {
    user: Option<ContributionsUser>,
}

#[derive(Deserialize)]
struct ContributionsUser {
    #[serde(rename = "contributionsCollection")]
    contributions_collection: ContributionsCollection,
}

#[derive(Deserialize)]
struct ContributionsCollection {
    #[serde(rename = "contributionCalendar")]
    contribution_calendar: ContributionCalendar,
}

#[derive(Deserialize)]
struct PinnedData {
    user: Option<PinnedUser>,
}

#[derive(Deserialize)]
struct PinnedUser {
    #[serde(rename = "pinnedItems")]
    pinned_items: PinnedItems,
}

#[derive(Deserialize)]
struct PinnedItems {
    nodes: Vec<Option<PinnedRepo>>,
}

#[derive(Deserialize)]
struct ThreadsData {
    repository: Option<ThreadsRepo>,
}

#[derive(Deserialize)]
struct ThreadsRepo {
    #[serde(rename = "pullRequest")]
    pull_request: Option<ThreadsPr>,
}

#[derive(Deserialize)]
struct ThreadsPr {
    #[serde(rename = "reviewThreads")]
    review_threads: ThreadsConnection,
}

#[derive(Deserialize)]
struct ThreadsConnection {
    nodes: Vec<RawThread>,
}

#[derive(Deserialize)]
struct RawThread {
    id: String,
    #[serde(rename = "isResolved")]
    is_resolved: bool,
    #[serde(rename = "isOutdated")]
    is_outdated: bool,
    path: String,
    line: Option<i64>,
    comments: RawThreadComments,
}

#[derive(Deserialize)]
struct RawThreadComments {
    nodes: Vec<RawThreadComment>,
}

#[derive(Deserialize)]
struct RawThreadComment {
    #[serde(rename = "databaseId")]
    database_id: Option<i64>,
    author: Option<GqlActor>,
    body: String,
    #[serde(rename = "createdAt")]
    created_at: Option<String>,
}

#[derive(Deserialize)]
struct ProjectsData {
    repository: Option<ProjectsRepo>,
}

#[derive(Deserialize)]
struct ProjectsRepo {
    #[serde(rename = "projectsV2")]
    projects: ProjectsConnection,
}

#[derive(Deserialize)]
struct ProjectsConnection {
    nodes: Vec<RawProject>,
}

#[derive(Deserialize)]
struct RawProject {
    id: String,
    number: u64,
    title: String,
    #[serde(rename = "shortDescription")]
    short_description: Option<String>,
    url: String,
    closed: bool,
    readme: Option<String>,
    items: RawItems,
}

#[derive(Deserialize)]
struct RawItems {
    nodes: Vec<RawItem>,
}

#[derive(Deserialize)]
struct RawItem {
    id: String,
    content: Option<RawContent>,
    #[serde(rename = "fieldValues")]
    field_values: RawFieldValues,
}

#[derive(Deserialize)]
struct RawContent {
    #[serde(rename = "__typename")]
    typename: Option<String>,
    title: Option<String>,
    number: Option<u64>,
    url: Option<String>,
    state: Option<String>,
    repository: Option<ProjectItemRepo>,
}

#[derive(Deserialize)]
struct RawFieldValues {
    nodes: Vec<Value>,
}

#[derive(Deserialize)]
struct RateLimitData {
    #[serde(rename = "rateLimit")]
    rate_limit: RateLimitNode,
}

#[derive(Deserialize)]
struct RateLimitNode {
    limit: u64,
    remaining: u64,
    #[serde(rename = "resetAt")]
    reset_at: String,
}

impl GitHub {
    pub async fn contribution_calendar(&self, login: &str) -> Result<ContributionCalendar, ApiError> {
        let data: ContributionsData = self.graphql(CONTRIBUTIONS_QUERY, json!({ "login": login })).await?;
        let user = data.user.ok_or_else(|| ApiError::other(format!("GitHub user '{login}' was not found.")))?;
        Ok(user.contributions_collection.contribution_calendar)
    }

    pub async fn pinned_repos(&self, login: &str) -> Result<Vec<PinnedRepo>, ApiError> {
        let data: PinnedData = self.graphql(PINNED_QUERY, json!({ "login": login })).await?;
        Ok(data
            .user
            .map(|u| u.pinned_items.nodes.into_iter().flatten().collect())
            .unwrap_or_default())
    }

    /// Converts a pull request to draft or marks it ready for review (node id required).
    pub async fn set_pull_request_draft(&self, node_id: &str, draft: bool) -> Result<bool, ApiError> {
        let query = if draft { CONVERT_DRAFT } else { MARK_READY };
        let value: Value = self.graphql(query, json!({ "id": node_id })).await?;
        let key = if draft { "convertPullRequestToDraft" } else { "markPullRequestReadyForReview" };
        Ok(value
            .get(key)
            .and_then(|v| v.get("pullRequest"))
            .and_then(|p| p.get("isDraft"))
            .and_then(|d| d.as_bool())
            .unwrap_or(draft))
    }

    pub async fn review_threads(&self, owner: &str, repo: &str, number: u64) -> Result<Vec<ReviewThread>, ApiError> {
        let data: ThreadsData = self
            .graphql(REVIEW_THREADS_QUERY, json!({ "owner": owner, "name": repo, "number": number }))
            .await?;
        let pr = data
            .repository
            .and_then(|r| r.pull_request)
            .ok_or_else(|| ApiError { kind: super::ApiErrorKind::NotFound, message: "Pull request not found".into() })?;
        Ok(pr
            .review_threads
            .nodes
            .into_iter()
            .map(|t| ReviewThread {
                id: t.id,
                is_resolved: t.is_resolved,
                is_outdated: t.is_outdated,
                path: t.path,
                line: t.line,
                comments: t
                    .comments
                    .nodes
                    .into_iter()
                    .map(|c| ReviewThreadComment {
                        database_id: c.database_id,
                        author: c.author,
                        body: c.body,
                        created_at: c.created_at,
                    })
                    .collect(),
            })
            .collect())
    }

    pub async fn resolve_review_thread(&self, thread_id: &str, resolved: bool) -> Result<(), ApiError> {
        let query = if resolved { RESOLVE_THREAD } else { UNRESOLVE_THREAD };
        let _: Value = self.graphql(query, json!({ "id": thread_id })).await?;
        Ok(())
    }

    pub async fn repo_projects(&self, owner: &str, repo: &str) -> Result<Vec<ProjectV2>, ApiError> {
        let data: ProjectsData = self
            .graphql(PROJECTS_QUERY, json!({ "owner": owner, "name": repo }))
            .await?;
        let projects = data
            .repository
            .map(|r| r.projects.nodes)
            .unwrap_or_default();
        Ok(projects
            .into_iter()
            .map(|p| ProjectV2 {
                id: p.id,
                number: p.number,
                title: p.title,
                short_description: p.short_description,
                url: p.url,
                closed: p.closed,
                readme: p.readme,
                items: p
                    .items
                    .nodes
                    .into_iter()
                    .map(|i| {
                        let content = i.content.map(|c| ProjectItemContent {
                            title: c.title,
                            number: c.number,
                            url: c.url,
                            state: c.state,
                            repository: c.repository,
                            __typename: c.typename,
                        });
                        let field_values = i
                            .field_values
                            .nodes
                            .into_iter()
                            .filter_map(|fv| {
                                if !fv.is_object() {
                                    return None;
                                }
                                Some(ProjectFieldValue {
                                    name: fv.get("name").and_then(|v| v.as_str()).map(|s| s.to_string()),
                                    text: fv.get("text").and_then(|v| v.as_str()).map(|s| s.to_string()),
                                    date: fv.get("date").and_then(|v| v.as_str()).map(|s| s.to_string()),
                                    number: fv.get("number").and_then(|v| v.as_f64()),
                                    single_select: fv.get("name").and_then(|v| v.as_str()).map(|n| ProjectSingleSelect { name: Some(n.to_string()) }),
                                    iteration: fv.get("title").and_then(|v| v.as_str()).map(|t| ProjectIteration { title: Some(t.to_string()) }),
                                })
                            })
                            .collect();
                        ProjectItem { id: i.id, content, field_values }
                    })
                    .collect(),
            })
            .collect())
    }

    /// Queries the GraphQL-specific rate limit bucket.
    pub async fn graphql_rate_limit(&self) -> Result<RateInfo, ApiError> {
        let data: RateLimitData = self.graphql(RATE_LIMIT_QUERY, json!({})).await?;
        let reset_at = crate::util::parse_iso(&data.rate_limit.reset_at)
            .map(|d| d.timestamp())
            .unwrap_or(0);
        Ok(RateInfo {
            limit: data.rate_limit.limit,
            remaining: data.rate_limit.remaining,
            reset_at,
            resource: "graphql".into(),
            updated_at: chrono::Utc::now().timestamp(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphql_camel_case_fields_deserialize() {
        let calendar: ContributionCalendar = serde_json::from_value(json!({
            "totalContributions": 414,
            "weeks": [{
                "contributionDays": [{
                    "date": "2026-01-04",
                    "contributionCount": 3,
                    "color": "#40c463",
                    "weekday": 0
                }]
            }]
        }))
        .unwrap();
        assert_eq!(calendar.total_contributions, 414);
        assert_eq!(calendar.weeks.len(), 1);
        assert_eq!(calendar.weeks[0].contribution_days.len(), 1);
        let day = &calendar.weeks[0].contribution_days[0];
        assert_eq!(day.contribution_count, 3);
        assert_eq!(day.date, "2026-01-04");
        assert_eq!(day.color, "#40c463");

        let pinned: PinnedRepo = serde_json::from_value(json!({
            "nameWithOwner": "Plutonium-Workshop/patchwork",
            "description": "GitHub client",
            "stargazerCount": 12,
            "url": "https://github.com/Plutonium-Workshop/patchwork",
            "isPrivate": false,
            "primaryLanguage": { "name": "Rust", "color": "#dea584" }
        }))
        .unwrap();
        assert_eq!(pinned.name_with_owner, "Plutonium-Workshop/patchwork");
        assert_eq!(pinned.stargazer_count, 12);
        assert!(!pinned.is_private);
        assert_eq!(pinned.primary_language.as_ref().unwrap().name, "Rust");
        assert_eq!(pinned.primary_language.as_ref().unwrap().color.as_deref(), Some("#dea584"));
    }
}
