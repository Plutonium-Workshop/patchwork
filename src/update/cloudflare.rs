//! Cloudflare manager update handlers.

use crate::app::App;
use crate::cloudflare::{
    export_bind, load_token, new_token_ref, parse_dns_import, parse_tunnel_routes, proxiable_type, store_token,
    CloudflareClient, CloudflareError, DnsRecordInput, DnsRecordPatch, TunnelRouteGroup,
};
use crate::message::Message;
use crate::state::*;
use iced::Task;

/// Special analytics selection: aggregate daily HTTP analytics across every zone in the account.
const ALL_ZONES_ANALYTICS: &str = "__all_zones__";

fn cf_err(e: CloudflareError) -> String {
    let mut text = e.user_message();
    if let Some(hint) = e.permission_hint() {
        if !text.contains(hint) {
            text.push(' ');
            text.push_str(hint);
        }
    }
    text
}

fn now_ts() -> i64 {
    chrono::Utc::now().timestamp()
}

fn default_dns_form() -> DnsForm {
    DnsForm { rtype: "A".into(), ttl: "1".into(), ..DnsForm::default() }
}

fn dns_input_from_form(f: &DnsForm) -> Result<DnsRecordInput, String> {
    let rtype = f.rtype.trim().to_ascii_uppercase();
    let ttl_text = f.ttl.trim();
    let ttl = if ttl_text.is_empty() {
        1
    } else {
        ttl_text
            .parse::<u32>()
            .map_err(|_| "TTL must be a whole number: 1 for Auto, or 120–86400 seconds.".to_string())?
    };
    let priority_text = f.priority.trim();
    let priority = if priority_text.is_empty() {
        None
    } else {
        Some(
            priority_text
                .parse::<u16>()
                .map_err(|_| "Priority must be a whole number between 0 and 65535.".to_string())?,
        )
    };
    let comment = f.comment.trim();
    let input = DnsRecordInput {
        name: f.name.trim().to_string(),
        rtype: rtype.clone(),
        content: f.content.trim().to_string(),
        ttl,
        proxied: f.proxied && proxiable_type(&rtype),
        priority,
        comment: if comment.is_empty() { None } else { Some(comment.to_string()) },
    };
    input.validate()?;
    Ok(input)
}

fn dns_patch_from_input(input: &DnsRecordInput) -> DnsRecordPatch {
    DnsRecordPatch {
        name: Some(input.name.clone()),
        rtype: Some(input.rtype.clone()),
        content: Some(input.content.clone()),
        ttl: Some(input.ttl),
        proxied: Some(input.proxied),
        priority: input.priority,
        comment: Some(input.comment.clone().unwrap_or_default()),
    }
}

impl App {
    pub(crate) fn update_cloudflare(&mut self, msg: CloudflareMsg) -> Task<Message> {
        match msg {
            CloudflareMsg::Refresh => self.cf_refresh(),
            CloudflareMsg::SetTab(tab) => self.cf_set_tab(tab),
            CloudflareMsg::CredentialsLoaded(result) => {
                self.cloudflare.credentials = Load::from_result(result);
                Task::none()
            }
            CloudflareMsg::TokenLoaded { connection_id, result } => self.cf_token_loaded(connection_id, result),
            CloudflareMsg::ConnectLabel(v) => {
                self.cloudflare.connect.label = v;
                self.cloudflare.connect.error = None;
                Task::none()
            }
            CloudflareMsg::ConnectToken(v) => {
                self.cloudflare.connect.token = v;
                self.cloudflare.connect.error = None;
                Task::none()
            }
            CloudflareMsg::ConnectSubmit => self.cf_connect_submit(),
            CloudflareMsg::Connected(result) => self.cf_connected(result),
            CloudflareMsg::SelectConnection(id) => self.cf_select_connection(id),
            CloudflareMsg::Disconnect(id) => {
                let label = self
                    .cloudflare
                    .credentials
                    .ready()
                    .and_then(|rows| rows.iter().find(|r| r.id == id).map(|r| r.label.clone()))
                    .or_else(|| self.db.cloudflare_credentials().into_iter().find(|r| r.id == id).map(|r| r.label))
                    .unwrap_or_else(|| "Cloudflare account".into());
                self.confirm(
                    "Disconnect Cloudflare account?",
                    &format!(
                        "The stored API token for \"{label}\" is removed from Windows Credential Manager and from Patchwork. Your Cloudflare domains, DNS and other resources are not changed."
                    ),
                    "Disconnect",
                    true,
                    PendingAction::DisconnectCloudflare { id, label },
                );
                Task::none()
            }
            CloudflareMsg::Disconnected(result) => match result {
                Ok((id, msg)) => {
                    self.cloudflare.busy = false;
                    self.toast_success(msg);
                    self.cloudflare.credentials = Load::Ready(self.db.cloudflare_credentials());
                    if self.cloudflare.active_id == Some(id) {
                        self.cf_clear_connection();
                        let _ = self.db.set_setting("cloudflare_active", "");
                        self.cloudflare.tab = CloudflareTab::Overview;
                    }
                    Task::none()
                }
                Err(e) => {
                    self.cloudflare.busy = false;
                    self.toast_error(e);
                    Task::none()
                }
            },
            CloudflareMsg::SelectAccount(id) => {
                let valid = self
                    .cloudflare
                    .accounts
                    .ready()
                    .map(|list| list.iter().any(|a| a.id == id))
                    .unwrap_or(false);
                if !valid || self.cloudflare.active_account.as_deref() == Some(id.as_str()) && self.cloudflare.loaded_resources {
                    return Task::none();
                }
                self.cloudflare.active_account = Some(id);
                self.cloudflare.action_error = None;
                self.cf_reset_account_data();
                self.cf_load_resources()
            }
            CloudflareMsg::AccountsLoaded(result) => self.cf_accounts_loaded(result),
            CloudflareMsg::ZonesLoaded(result) => self.cf_zones_loaded(result),
            CloudflareMsg::ZoneQuery(v) => {
                self.cloudflare.zone_query = v;
                Task::none()
            }
            CloudflareMsg::SelectZone(id) => {
                let valid = self
                    .cloudflare
                    .zones
                    .ready()
                    .map(|zones| zones.iter().any(|z| z.id == id))
                    .unwrap_or(false);
                if !valid {
                    return Task::none();
                }
                self.cloudflare.selected_zone = Some(id.clone());
                self.cloudflare.dns_form = default_dns_form();
                self.cloudflare.dns_selected.clear();
                self.cloudflare.dns_import = DnsImportForm::default();
                self.cloudflare.dns_export = DnsExportForm::default();
                self.cloudflare.action_error = None;
                self.cf_load_dns(&id)
            }
            CloudflareMsg::DnsLoaded(result) => {
                if let Ok(_) = &result {
                    self.cloudflare.last_refreshed = Some(now_ts());
                }
                let records = Load::from_result(result);
                let existing: Vec<String> = records
                    .ready()
                    .map(|list| list.iter().map(|r| r.id.clone()).collect())
                    .unwrap_or_default();
                self.cloudflare.dns_selected.retain(|id| existing.contains(id));
                self.cloudflare.dns_records = records;
                Task::none()
            }
            CloudflareMsg::DnsQuery(v) => {
                self.cloudflare.dns_query = v;
                self.cloudflare.dns_selected.clear();
                Task::none()
            }
            CloudflareMsg::DnsTypeFilter(v) => {
                self.cloudflare.dns_type = v;
                self.cloudflare.dns_selected.clear();
                Task::none()
            }
            CloudflareMsg::DnsNew => self.cf_dns_new(),
            CloudflareMsg::DnsEdit(id) => self.cf_dns_edit(&id),
            CloudflareMsg::DeleteDnsRecord(record_id) => self.cf_dns_delete(&record_id),
            CloudflareMsg::DnsCancel => {
                if !self.cloudflare.dns_form.busy {
                    self.cloudflare.dns_form = default_dns_form();
                }
                Task::none()
            }
            CloudflareMsg::DnsName(v) => {
                self.cloudflare.dns_form.name = v;
                self.cloudflare.dns_form.error = None;
                Task::none()
            }
            CloudflareMsg::DnsRtype(v) => {
                let normalized = v.trim().to_ascii_uppercase();
                let proxiable = proxiable_type(&normalized);
                self.cloudflare.dns_form.rtype = normalized;
                if !proxiable {
                    self.cloudflare.dns_form.proxied = false;
                }
                self.cloudflare.dns_form.error = None;
                Task::none()
            }
            CloudflareMsg::DnsContent(v) => {
                self.cloudflare.dns_form.content = v;
                self.cloudflare.dns_form.error = None;
                Task::none()
            }
            CloudflareMsg::DnsTtl(v) => {
                self.cloudflare.dns_form.ttl = v;
                self.cloudflare.dns_form.error = None;
                Task::none()
            }
            CloudflareMsg::DnsProxied(v) => {
                let proxiable = proxiable_type(&self.cloudflare.dns_form.rtype);
                self.cloudflare.dns_form.proxied = v && proxiable;
                if self.cloudflare.dns_form.proxied {
                    self.cloudflare.dns_form.ttl = "1".into();
                }
                self.cloudflare.dns_form.error = None;
                Task::none()
            }
            CloudflareMsg::DnsPriority(v) => {
                self.cloudflare.dns_form.priority = v;
                self.cloudflare.dns_form.error = None;
                Task::none()
            }
            CloudflareMsg::DnsComment(v) => {
                self.cloudflare.dns_form.comment = v;
                self.cloudflare.dns_form.error = None;
                Task::none()
            }
            CloudflareMsg::DnsSubmit => self.cf_dns_submit(),
            CloudflareMsg::DnsSaved(result) => self.cf_dns_saved(result),
            CloudflareMsg::ToggleDnsProxy { record } => self.cf_toggle_dns_proxy(record),
            CloudflareMsg::DnsToggleSelect(id) => {
                if let Some(pos) = self.cloudflare.dns_selected.iter().position(|x| x == &id) {
                    self.cloudflare.dns_selected.remove(pos);
                } else {
                    self.cloudflare.dns_selected.push(id);
                }
                Task::none()
            }
            CloudflareMsg::DnsSelectAll(select) => {
                if select {
                    let q = self.cloudflare.dns_query.trim().to_ascii_lowercase();
                    let tf = self.cloudflare.dns_type.clone();
                    self.cloudflare.dns_selected = self
                        .cloudflare
                        .dns_records
                        .ready()
                        .map(|list| {
                            list.iter()
                                .filter(|r| {
                                    let type_ok = tf.is_empty() || tf.eq_ignore_ascii_case("all") || r.rtype.eq_ignore_ascii_case(&tf);
                                    let search_ok = q.is_empty()
                                        || r.name.to_ascii_lowercase().contains(&q)
                                        || r.content.to_ascii_lowercase().contains(&q)
                                        || r.rtype.to_ascii_lowercase().contains(&q)
                                        || r.comment.as_deref().unwrap_or("").to_ascii_lowercase().contains(&q);
                                    type_ok && search_ok
                                })
                                .map(|r| r.id.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                } else {
                    self.cloudflare.dns_selected.clear();
                }
                Task::none()
            }
            CloudflareMsg::DnsBulkProxy(proxied) => self.cf_dns_bulk_proxy(proxied),
            CloudflareMsg::DnsBulkDelete => self.cf_dns_bulk_delete(),
            CloudflareMsg::DnsExportOpen => self.cf_dns_export_open(),
            CloudflareMsg::DnsExportClose => {
                if !self.cloudflare.dns_export.busy {
                    self.cloudflare.dns_export = DnsExportForm::default();
                }
                Task::none()
            }
            CloudflareMsg::DnsExportSave => self.cf_dns_export_save(),
            CloudflareMsg::DnsExportSaved(result) => {
                self.cloudflare.dns_export.busy = false;
                match result {
                    Ok(path) => {
                        self.cloudflare.dns_export.error = None;
                        self.toast_success(format!("Saved DNS export to {path}."));
                    }
                    Err(e) if e == "Save cancelled." => {}
                    Err(e) => {
                        self.cloudflare.dns_export.error = Some(e.clone());
                        self.toast_error(e);
                    }
                }
                Task::none()
            }
            CloudflareMsg::DnsImportOpen => {
                if !self.cloudflare.dns_export.busy && !self.cloudflare.dns_import.busy {
                    self.cloudflare.dns_import = DnsImportForm { open: true, ..DnsImportForm::default() };
                    self.cloudflare.dns_export = DnsExportForm::default();
                    self.cloudflare.dns_form = default_dns_form();
                }
                Task::none()
            }
            CloudflareMsg::DnsImportClose => {
                if !self.cloudflare.dns_import.busy {
                    self.cloudflare.dns_import = DnsImportForm::default();
                }
                Task::none()
            }
            CloudflareMsg::DnsImportAction(action) => {
                if self.cloudflare.dns_import.open && !self.cloudflare.dns_import.busy {
                    self.cloudflare.dns_import.editor.perform(action);
                    self.cloudflare.dns_import.text = self.cloudflare.dns_import.editor.text();
                    self.cf_dns_import_preview();
                }
                Task::none()
            }
            CloudflareMsg::DnsImportPickFile => self.cf_dns_import_pick_file(),
            CloudflareMsg::DnsImportFilePicked(result) => {
                match result {
                    Ok(Some((name, text))) => {
                        self.cloudflare.dns_import.set_text(name, text);
                        self.cf_dns_import_preview();
                    }
                    Ok(None) => {}
                    Err(e) => {
                        self.cloudflare.dns_import.error = Some(e.clone());
                        self.toast_error(e);
                    }
                }
                Task::none()
            }
            CloudflareMsg::DnsImportSubmit => self.cf_dns_import_submit(),
            CloudflareMsg::DnsImportDone(result) => self.cf_dns_import_done(result),
            CloudflareMsg::WorkersLoaded(result) => self.cf_workers_loaded(result),
            CloudflareMsg::WorkersQuery(v) => {
                self.cloudflare.worker_query = v;
                Task::none()
            }
            CloudflareMsg::SelectWorker(name) => self.cf_select_worker(&name),
            CloudflareMsg::WorkerDeploymentsLoaded { worker, result } => {
                if self.cloudflare.selected_worker.as_deref() == Some(worker.as_str()) {
                    if result.is_ok() {
                        self.cloudflare.last_refreshed = Some(now_ts());
                    }
                    self.cloudflare.worker_deployments = Load::from_result(result);
                }
                Task::none()
            }
            CloudflareMsg::DeleteWorker(name) => self.cf_delete_worker(&name),
            CloudflareMsg::PagesLoaded(result) => self.cf_pages_loaded(result),
            CloudflareMsg::PagesQuery(v) => {
                self.cloudflare.pages_query = v;
                Task::none()
            }
            CloudflareMsg::SelectPages(name) => self.cf_select_pages(&name),
            CloudflareMsg::PagesDeploymentsLoaded { project, result } => {
                if self.cloudflare.selected_pages.as_deref() == Some(project.as_str()) {
                    if result.is_ok() {
                        self.cloudflare.last_refreshed = Some(now_ts());
                    }
                    self.cloudflare.pages_deployments = Load::from_result(result);
                }
                Task::none()
            }
            CloudflareMsg::RetryPagesDeployment { project, deployment_id } => {
                self.cf_retry_pages_deployment(&project, &deployment_id)
            }
            CloudflareMsg::RollbackPagesDeployment { project, deployment_id } => {
                self.cf_rollback_pages_deployment(&project, &deployment_id)
            }
            CloudflareMsg::DeletePagesProject(name) => self.cf_delete_pages_project(&name),
            CloudflareMsg::TunnelsLoaded(result) => self.cf_tunnels_loaded(result),
            CloudflareMsg::TunnelsQuery(v) => {
                self.cloudflare.tunnel_query = v;
                Task::none()
            }
            CloudflareMsg::SelectTunnel(id) => self.cf_select_tunnel(&id),
            CloudflareMsg::TunnelConfigLoaded { tunnel_id, result } => {
                if self.cloudflare.selected_tunnel.as_deref() == Some(tunnel_id.as_str()) {
                    if result.is_ok() {
                        self.cloudflare.last_refreshed = Some(now_ts());
                    }
                    self.cloudflare.tunnel_config = Load::from_result(result);
                }
                Task::none()
            }
            CloudflareMsg::DeleteTunnel { id, name } => self.cf_delete_tunnel(&id, &name),
            CloudflareMsg::TunnelRoutesRefresh => self.cf_load_tunnel_routes(),
            CloudflareMsg::TunnelRoutesLoaded(result) => {
                self.cloudflare.tunnel_routes = Load::from_result(result);
                Task::none()
            }
            CloudflareMsg::AnalyticsLoaded { zone_id, result } => {
                if self.cloudflare.analytics_zone.as_deref() != Some(zone_id.as_str()) {
                    return Task::none();
                }
                if result.is_ok() {
                    self.cloudflare.last_refreshed = Some(now_ts());
                }
                self.cloudflare.analytics = Load::from_result(result);
                Task::none()
            }
            CloudflareMsg::AnalyticsDays(days) => {
                let days = days.clamp(1, 90);
                self.cloudflare.analytics_days = days;
                if let (Some(zone), Some(_)) = (self.cloudflare.analytics_zone.clone(), self.cloudflare.client.as_ref()) {
                    self.cloudflare.action_error = None;
                    self.cf_load_analytics(&zone, days)
                } else {
                    Task::none()
                }
            }
            CloudflareMsg::AnalyticsZone(id) => {
                let valid = id == ALL_ZONES_ANALYTICS
                    || self
                        .cloudflare
                        .zones
                        .ready()
                        .map(|zones| zones.iter().any(|z| z.id == id))
                        .unwrap_or(false);
                if !valid {
                    return Task::none();
                }
                self.cloudflare.action_error = None;
                let days = self.cloudflare.analytics_days;
                self.cf_load_analytics(&id, days)
            }
            CloudflareMsg::ActionDone(result) => self.cf_action_done(result),
        }
    }

    // ---------- Connection helpers ----------

    fn cf_reset_account_data(&mut self) {
        let cf = &mut self.cloudflare;
        cf.zones = Load::Idle;
        cf.zone_query.clear();
        cf.selected_zone = None;
        cf.dns_records = Load::Idle;
        cf.dns_query.clear();
        cf.dns_type = "All".into();
        cf.dns_form = default_dns_form();
        cf.dns_selected.clear();
        cf.dns_import = DnsImportForm::default();
        cf.dns_export = DnsExportForm::default();
        cf.workers = Load::Idle;
        cf.worker_query.clear();
        cf.selected_worker = None;
        cf.worker_deployments = Load::Idle;
        cf.pages_projects = Load::Idle;
        cf.pages_query.clear();
        cf.selected_pages = None;
        cf.pages_deployments = Load::Idle;
        cf.tunnels = Load::Idle;
        cf.tunnel_query.clear();
        cf.selected_tunnel = None;
        cf.tunnel_config = Load::Idle;
        cf.tunnel_routes = Load::Idle;
        cf.analytics = Load::Idle;
        cf.analytics_zone = None;
        cf.loaded_resources = false;
    }

    fn cf_clear_connection(&mut self) {
        self.cloudflare.client = None;
        self.cloudflare.active_id = None;
        self.cloudflare.active_account = None;
        self.cloudflare.accounts = Load::Idle;
        self.cloudflare.loading_connection = false;
        self.cloudflare.busy = false;
        self.cloudflare.action_error = None;
        self.cf_reset_account_data();
    }

    fn cf_mark_credential_status(&mut self, id: i64, status: &str) {
        let now = now_ts();
        let _ = self.db.cloudflare_credential_update_status(id, status, now);
        if let Some(rows) = self.cloudflare.credentials.ready_mut() {
            if let Some(row) = rows.iter_mut().find(|r| r.id == id) {
                row.status = status.to_string();
                row.last_checked_at = now;
            }
        }
    }

    fn cf_refresh(&mut self) -> Task<Message> {
        let rows = self.db.cloudflare_credentials();
        self.cloudflare.credentials = Load::Ready(rows.clone());
        self.cloudflare.action_error = None;
        if self.cloudflare.client.is_none() {
            if self.cloudflare.loading_connection {
                return Task::none();
            }
            let saved = self
                .db
                .get_setting("cloudflare_active")
                .and_then(|s| s.trim().parse::<i64>().ok());
            let row = saved
                .and_then(|id| rows.iter().find(|r| r.id == id).cloned())
                .or_else(|| rows.first().cloned());
            match row {
                Some(row) => self.cf_start_connection(row.id, row.token_ref),
                None => {
                    self.cloudflare.active_id = None;
                    self.cloudflare.accounts = Load::Idle;
                    self.cf_reset_account_data();
                    Task::none()
                }
            }
        } else {
            self.cf_load_accounts()
        }
    }

    fn cf_start_connection(&mut self, id: i64, token_ref: String) -> Task<Message> {
        self.cloudflare.loading_connection = true;
        self.cloudflare.active_id = Some(id);
        self.cloudflare.client = None;
        self.cloudflare.active_account = None;
        self.cloudflare.accounts = Load::Loading;
        self.cloudflare.action_error = None;
        self.cloudflare.busy = false;
        self.cf_reset_account_data();
        let _ = self.db.set_setting("cloudflare_active", &id.to_string());
        Task::perform(
            crate::update::run_blocking(move || load_token(&token_ref)),
            move |result| {
                Message::Cloudflare(CloudflareMsg::TokenLoaded {
                    connection_id: id,
                    result: result.and_then(|x| x),
                })
            },
        )
    }

    fn cf_token_loaded(&mut self, connection_id: i64, result: Result<Option<String>, String>) -> Task<Message> {
        if self.cloudflare.active_id != Some(connection_id) {
            return Task::none();
        }
        self.cloudflare.loading_connection = false;
        match result {
            Ok(Some(token)) => {
                self.cloudflare.client = Some(CloudflareClient::new(Some(token)));
                self.cloudflare.action_error = None;
                self.cloudflare.loaded_resources = false;
                self.cf_reset_account_data();
                self.cf_load_accounts()
            }
            Ok(None) => {
                let msg = "The saved credential for this Cloudflare connection is missing from Windows Credential Manager. Disconnect the account and connect it again.".to_string();
                self.cloudflare.client = None;
                self.cloudflare.accounts = Load::Failed(msg.clone());
                self.cf_mark_credential_status(connection_id, "missing");
                self.toast_error(msg);
                Task::none()
            }
            Err(e) => {
                let msg = format!("Could not load the Cloudflare credential: {e}");
                self.cloudflare.client = None;
                self.cloudflare.accounts = Load::Failed(msg.clone());
                self.cf_mark_credential_status(connection_id, "error");
                self.toast_error(msg);
                Task::none()
            }
        }
    }

    fn cf_connect_submit(&mut self) -> Task<Message> {
        let form = self.cloudflare.connect.clone();
        if form.busy {
            return Task::none();
        }
        let token = form.token.trim().to_string();
        if token.is_empty() {
            self.cloudflare.connect.error = Some("Enter a Cloudflare API token.".into());
            return Task::none();
        }
        let label = form.label.trim().to_string();
        self.cloudflare.connect.busy = true;
        self.cloudflare.connect.error = None;
        let db = self.db.clone();
        Task::perform(
            async move {
                let verify_client = CloudflareClient::new(Some(token.clone()));
                let verify = verify_client.verify_token().await.map_err(cf_err)?;
                if !verify.is_active() {
                    let status = if verify.status.trim().is_empty() { "inactive" } else { verify.status.as_str() };
                    return Err(format!("Cloudflare reports this token as \"{status}\". Create an active API token and try again."));
                }
                let accounts = verify_client.accounts().await.map_err(cf_err)?;
                if accounts.is_empty() {
                    return Err("Cloudflare did not return any accounts for this token. Ensure it has Account Settings: Read and access to at least one account.".to_string());
                }
                let token_ref = new_token_ref();
                let tr = token_ref.clone();
                let tk = token.clone();
                crate::update::run_blocking(move || store_token(&tr, &tk)).await??;
                let names: Vec<String> = accounts
                    .iter()
                    .map(|a| a.name.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect();
                let joined = crate::util::truncate(&names.join(", "), 120);
                let final_label = if label.is_empty() {
                    if joined.is_empty() { "Cloudflare account".to_string() } else { joined.clone() }
                } else {
                    label.clone()
                };
                match db.cloudflare_credential_add(&final_label, &token_ref, &verify.id, "active", &joined) {
                    Ok(id) => Ok::<i64, String>(id),
                    Err(e) => {
                        let tr2 = token_ref.clone();
                        let _ = crate::update::run_blocking(move || crate::cloudflare::delete_token(&tr2)).await;
                        Err(e)
                    }
                }
            },
            |result| Message::Cloudflare(CloudflareMsg::Connected(result)),
        )
    }

    fn cf_connected(&mut self, result: Result<i64, String>) -> Task<Message> {
        match result {
            Ok(id) => {
                self.cloudflare.connect.busy = false;
                self.cloudflare.connect.token.clear();
                self.cloudflare.connect.label.clear();
                self.cloudflare.connect.error = None;
                self.cloudflare.credentials = Load::Ready(self.db.cloudflare_credentials());
                self.toast_success("Cloudflare account connected.");
                let token_ref = self
                    .cloudflare
                    .credentials
                    .ready()
                    .and_then(|rows| rows.iter().find(|r| r.id == id).map(|r| r.token_ref.clone()));
                match token_ref {
                    Some(tr) => self.cf_start_connection(id, tr),
                    None => {
                        self.toast_error("The Cloudflare connection was saved but its metadata could not be loaded.");
                        Task::none()
                    }
                }
            }
            Err(e) => {
                self.cloudflare.connect.busy = false;
                self.cloudflare.connect.token.clear();
                self.cloudflare.connect.error = Some(e);
                Task::none()
            }
        }
    }

    fn cf_select_connection(&mut self, id: i64) -> Task<Message> {
        if self.cloudflare.loading_connection {
            return Task::none();
        }
        if self.cloudflare.active_id == Some(id) && self.cloudflare.client.is_some() {
            return Task::none();
        }
        let row = self
            .cloudflare
            .credentials
            .ready()
            .and_then(|rows| rows.iter().find(|r| r.id == id).cloned())
            .or_else(|| self.db.cloudflare_credentials().into_iter().find(|r| r.id == id));
        match row {
            Some(row) => self.cf_start_connection(row.id, row.token_ref),
            None => {
                self.toast_error("That Cloudflare connection was not found.");
                Task::none()
            }
        }
    }

    fn cf_load_accounts(&mut self) -> Task<Message> {
        let Some(client) = self.cloudflare.client.clone() else {
            return Task::none();
        };
        self.cloudflare.accounts = Load::Loading;
        Task::perform(
            async move { client.accounts().await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::AccountsLoaded(result)),
        )
    }

    fn cf_accounts_loaded(&mut self, result: Result<Vec<crate::cloudflare::CloudflareAccount>, String>) -> Task<Message> {
        match result {
            Ok(list) => {
                let now = now_ts();
                self.cloudflare.last_refreshed = Some(now);
                let names: Vec<String> = list
                    .iter()
                    .map(|a| a.name.trim().to_string())
                    .filter(|n| !n.is_empty())
                    .collect();
                let joined = crate::util::truncate(&names.join(", "), 120);
                if let Some(id) = self.cloudflare.active_id {
                    let row = self
                        .cloudflare
                        .credentials
                        .ready()
                        .and_then(|rows| rows.iter().find(|r| r.id == id).cloned());
                    if let Some(row) = row {
                        let _ = self
                            .db
                            .cloudflare_credential_update(id, &row.label, &row.token_id, "active", &joined, now);
                        if let Some(rows) = self.cloudflare.credentials.ready_mut() {
                            if let Some(r) = rows.iter_mut().find(|r| r.id == id) {
                                r.status = "active".into();
                                r.account_label = joined.clone();
                                r.last_checked_at = now;
                            }
                        }
                    }
                }
                if list.is_empty() {
                    self.cloudflare.accounts = Load::Ready(Vec::new());
                    self.cloudflare.active_account = None;
                    self.cf_reset_account_data();
                    return Task::none();
                }
                let keep = self
                    .cloudflare
                    .active_account
                    .clone()
                    .filter(|id| list.iter().any(|a| &a.id == id));
                let selected = keep.unwrap_or_else(|| list[0].id.clone());
                let changed = self.cloudflare.active_account.as_deref() != Some(selected.as_str());
                self.cloudflare.accounts = Load::Ready(list);
                self.cloudflare.active_account = Some(selected);
                if changed {
                    self.cf_reset_account_data();
                } else {
                    // Refresh keeps the current selection but reloads its detail views too.
                    if self.cloudflare.selected_worker.is_some() {
                        self.cloudflare.worker_deployments = Load::Idle;
                    }
                    if self.cloudflare.selected_pages.is_some() {
                        self.cloudflare.pages_deployments = Load::Idle;
                    }
                    if self.cloudflare.selected_tunnel.is_some() {
                        self.cloudflare.tunnel_config = Load::Idle;
                    }
                }
                self.cf_load_resources()
            }
            Err(e) => {
                self.cloudflare.accounts = Load::Failed(e);
                self.cloudflare.loaded_resources = false;
                if let Some(id) = self.cloudflare.active_id {
                    self.cf_mark_credential_status(id, "error");
                }
                Task::none()
            }
        }
    }

    // ---------- Account resources ----------

    fn cf_load_resources(&mut self) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        self.cloudflare.zones = Load::Loading;
        self.cloudflare.workers = Load::Loading;
        self.cloudflare.pages_projects = Load::Loading;
        self.cloudflare.tunnels = Load::Loading;
        self.cloudflare.loaded_resources = true;
        let c1 = client.clone();
        let a1 = account.clone();
        let zones = Task::perform(
            async move { c1.zones(&a1, None).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::ZonesLoaded(result)),
        );
        let c2 = client.clone();
        let a2 = account.clone();
        let workers = Task::perform(
            async move { c2.workers(&a2).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::WorkersLoaded(result)),
        );
        let c3 = client.clone();
        let a3 = account.clone();
        let pages = Task::perform(
            async move { c3.pages_projects(&a3).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::PagesLoaded(result)),
        );
        let c4 = client;
        let a4 = account;
        let tunnels = Task::perform(
            async move { c4.tunnels(&a4).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::TunnelsLoaded(result)),
        );
        Task::batch(vec![zones, workers, pages, tunnels])
    }

    fn cf_load_zones(&mut self) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        self.cloudflare.zones = Load::Loading;
        Task::perform(
            async move { client.zones(&account, None).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::ZonesLoaded(result)),
        )
    }

    fn cf_zones_loaded(&mut self, result: Result<Vec<crate::cloudflare::CloudflareZone>, String>) -> Task<Message> {
        match result {
            Ok(zones) => {
                self.cloudflare.zones = Load::Ready(zones);
                self.cloudflare.last_refreshed = Some(now_ts());
                let valid_zone = self
                    .cloudflare
                    .selected_zone
                    .as_ref()
                    .map(|id| {
                        self.cloudflare
                            .zones
                            .ready()
                            .map(|zs| zs.iter().any(|z| &z.id == id))
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !valid_zone {
                    self.cloudflare.selected_zone = None;
                    self.cloudflare.dns_records = Load::Idle;
                }
                let valid_analytics = self
                    .cloudflare
                    .analytics_zone
                    .as_ref()
                    .map(|id| {
                        id == ALL_ZONES_ANALYTICS
                            || self
                                .cloudflare
                                .zones
                                .ready()
                                .map(|zs| zs.iter().any(|z| &z.id == id))
                                .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !valid_analytics {
                    self.cloudflare.analytics_zone = None;
                    self.cloudflare.analytics = Load::Idle;
                }
                self.cf_after_zones()
            }
            Err(e) => {
                self.cloudflare.zones = Load::Failed(e);
                self.cloudflare.dns_records = Load::Idle;
                self.cloudflare.analytics = Load::Idle;
                Task::none()
            }
        }
    }

    fn cf_after_zones(&mut self) -> Task<Message> {
        let tab = self.cloudflare.tab;
        if tab == CloudflareTab::Dns {
            let zones = self.cloudflare.zones.ready().cloned().unwrap_or_default();
            if zones.is_empty() {
                self.cloudflare.selected_zone = None;
                self.cloudflare.dns_records = Load::Idle;
                return Task::none();
            }
            let keep = self
                .cloudflare
                .selected_zone
                .clone()
                .filter(|id| zones.iter().any(|z| &z.id == id));
            let zone_id = keep.unwrap_or_else(|| zones[0].id.clone());
            self.cloudflare.selected_zone = Some(zone_id.clone());
            return self.cf_load_dns(&zone_id);
        }
        if tab == CloudflareTab::Analytics {
            let zones = self.cloudflare.zones.ready().cloned().unwrap_or_default();
            if zones.is_empty() {
                self.cloudflare.analytics_zone = None;
                self.cloudflare.analytics = Load::Idle;
                return Task::none();
            }
            let keep = self
                .cloudflare
                .analytics_zone
                .clone()
                .filter(|id| id == ALL_ZONES_ANALYTICS || zones.iter().any(|z| &z.id == id));
            let zone_id = keep.unwrap_or_else(|| zones[0].id.clone());
            let days = self.cloudflare.analytics_days;
            return self.cf_load_analytics(&zone_id, days);
        }
        Task::none()
    }

    fn cf_set_tab(&mut self, tab: CloudflareTab) -> Task<Message> {
        self.cloudflare.tab = tab;
        self.cloudflare.action_error = None;
        if self.cloudflare.client.is_none() {
            return Task::none();
        }
        let has_account = self
            .cloudflare
            .active_account
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        match tab {
            CloudflareTab::Accounts => Task::none(),
            CloudflareTab::Overview => {
                if self.cloudflare.accounts.ready().is_some() || self.cloudflare.accounts.is_loading() {
                    Task::none()
                } else {
                    self.cf_load_accounts()
                }
            }
            CloudflareTab::Dns | CloudflareTab::Analytics => {
                if self.cloudflare.zones.ready().is_some() {
                    self.cf_after_zones()
                } else if self.cloudflare.zones.is_loading() {
                    Task::none()
                } else if has_account {
                    self.cf_load_zones()
                } else {
                    Task::none()
                }
            }
            CloudflareTab::Workers => {
                if self.cloudflare.workers.ready().is_some() || self.cloudflare.workers.is_loading() || !has_account {
                    Task::none()
                } else {
                    self.cf_load_workers()
                }
            }
            CloudflareTab::Pages => {
                if self.cloudflare.pages_projects.ready().is_some() || self.cloudflare.pages_projects.is_loading() || !has_account {
                    Task::none()
                } else {
                    self.cf_load_pages()
                }
            }
            CloudflareTab::Tunnels => {
                if self.cloudflare.tunnels.ready().is_some() || self.cloudflare.tunnels.is_loading() || !has_account {
                    Task::none()
                } else {
                    self.cf_load_tunnels()
                }
            }
        }
    }

    // ---------- DNS ----------

    fn cf_load_dns(&mut self, zone_id: &str) -> Task<Message> {
        let Some(client) = self.cloudflare.client.clone() else {
            return Task::none();
        };
        self.cloudflare.dns_records = Load::Loading;
        let zone = zone_id.to_string();
        Task::perform(
            async move { client.dns_records(&zone, None, None).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::DnsLoaded(result)),
        )
    }

    fn cf_dns_new(&mut self) -> Task<Message> {
        let Some(zone) = self
            .cloudflare
            .selected_zone
            .as_ref()
            .and_then(|id| self.cloudflare.zones.ready().and_then(|zs| zs.iter().find(|z| &z.id == id)))
            .cloned()
        else {
            self.toast(BadgeKind::Warning, "Select a domain before adding a DNS record.");
            return Task::none();
        };
        if self.cloudflare.dns_form.busy {
            return Task::none();
        }
        self.cloudflare.dns_form = DnsForm {
            open: true,
            editing_id: None,
            zone_id: zone.id,
            zone_name: zone.name,
            name: String::new(),
            rtype: "A".into(),
            content: String::new(),
            ttl: "1".into(),
            proxied: false,
            priority: String::new(),
            comment: String::new(),
            busy: false,
            error: None,
        };
        Task::none()
    }

    fn cf_dns_edit(&mut self, record_id: &str) -> Task<Message> {
        if self.cloudflare.dns_form.busy {
            return Task::none();
        }
        let Some(record) = self
            .cloudflare
            .dns_records
            .ready()
            .and_then(|records| records.iter().find(|r| r.id == record_id))
            .cloned()
        else {
            return Task::none();
        };
        let zone = self
            .cloudflare
            .selected_zone
            .as_ref()
            .and_then(|id| self.cloudflare.zones.ready().and_then(|zs| zs.iter().find(|z| &z.id == id)))
            .cloned();
        let zone_id = if record.zone_id.trim().is_empty() {
            zone.as_ref().map(|z| z.id.clone()).or_else(|| self.cloudflare.selected_zone.clone()).unwrap_or_default()
        } else {
            record.zone_id.clone()
        };
        let zone_name = zone.map(|z| z.name).unwrap_or_else(|| record.zone_name.clone());
        self.cloudflare.dns_form = DnsForm {
            open: true,
            editing_id: Some(record.id.clone()),
            zone_id,
            zone_name,
            name: record.name.clone(),
            rtype: if record.rtype.trim().is_empty() { "A".into() } else { record.rtype.to_ascii_uppercase() },
            content: record.content.clone(),
            ttl: record.ttl.to_string(),
            proxied: record.proxied,
            priority: record.priority.map(|p| p.to_string()).unwrap_or_default(),
            comment: record.comment.clone().unwrap_or_default(),
            busy: false,
            error: None,
        };
        Task::none()
    }

    fn cf_dns_delete(&mut self, record_id: &str) -> Task<Message> {
        let Some(record) = self
            .cloudflare
            .dns_records
            .ready()
            .and_then(|records| records.iter().find(|r| r.id == record_id))
            .cloned()
        else {
            return Task::none();
        };
        let zone_id = if record.zone_id.trim().is_empty() {
            self.cloudflare.selected_zone.clone().unwrap_or_default()
        } else {
            record.zone_id.clone()
        };
        if zone_id.is_empty() {
            self.toast(BadgeKind::Warning, "Select a domain before deleting a DNS record.");
            return Task::none();
        }
        let zone_name = self
            .cloudflare
            .zones
            .ready()
            .and_then(|zs| zs.iter().find(|z| z.id == zone_id).map(|z| z.name.clone()))
            .unwrap_or_else(|| record.zone_name.clone());
        let suffix = if zone_name.trim().is_empty() { String::new() } else { format!(" in {zone_name}") };
        self.confirm(
            "Delete DNS record?",
            &format!(
                "Delete the {} record \"{}\"{} with content \"{}\"? This changes live DNS resolution and cannot be undone.",
                record.rtype, record.name, suffix, record.content
            ),
            "Delete record",
            true,
            PendingAction::DeleteDnsRecord { zone_id, record_id: record.id, name: record.name },
        );
        Task::none()
    }

    fn cf_dns_submit(&mut self) -> Task<Message> {
        if self.cloudflare.dns_form.busy {
            return Task::none();
        }
        let Some(client) = self.cloudflare.client.clone() else {
            self.cloudflare.dns_form.error = Some("Connect a Cloudflare account first.".into());
            return Task::none();
        };
        let form = self.cloudflare.dns_form.clone();
        let input = match dns_input_from_form(&form) {
            Ok(i) => i,
            Err(e) => {
                self.cloudflare.dns_form.error = Some(e);
                return Task::none();
            }
        };
        let zone_id = if form.zone_id.trim().is_empty() {
            self.cloudflare.selected_zone.clone().unwrap_or_default()
        } else {
            form.zone_id.trim().to_string()
        };
        if zone_id.is_empty() {
            self.cloudflare.dns_form.error = Some("Select a domain before saving a DNS record.".into());
            return Task::none();
        }
        self.cloudflare.dns_form.busy = true;
        self.cloudflare.dns_form.error = None;
        let editing = form.editing_id.clone();
        Task::perform(
            async move {
                match editing {
                    Some(record_id) => {
                        let patch = dns_patch_from_input(&input);
                        patch.validate()?;
                        client.update_dns_record(&zone_id, &record_id, &patch).await.map_err(cf_err)?;
                        Ok::<String, String>("DNS record updated.".to_string())
                    }
                    None => {
                        client.create_dns_record(&zone_id, &input).await.map_err(cf_err)?;
                        Ok::<String, String>("DNS record created.".to_string())
                    }
                }
            },
            |result| Message::Cloudflare(CloudflareMsg::DnsSaved(result)),
        )
    }

    fn cf_dns_saved(&mut self, result: Result<String, String>) -> Task<Message> {
        match result {
            Ok(msg) => {
                self.cloudflare.dns_form = default_dns_form();
                self.cloudflare.action_error = None;
                self.toast_success(msg);
                match self.cloudflare.selected_zone.clone() {
                    Some(zone_id) => self.cf_load_dns(&zone_id),
                    None => Task::none(),
                }
            }
            Err(e) => {
                self.cloudflare.dns_form.busy = false;
                self.cloudflare.dns_form.error = Some(e);
                Task::none()
            }
        }
    }

    fn cf_toggle_dns_proxy(&mut self, record: crate::cloudflare::DnsRecord) -> Task<Message> {
        if !record.proxiable {
            self.toast(BadgeKind::Warning, "Proxy is only supported for A, AAAA and CNAME records.");
            return Task::none();
        }
        if self.cloudflare.busy {
            return Task::none();
        }
        let Some(client) = self.cloudflare.client.clone() else {
            return Task::none();
        };
        let zone_id = self
            .cloudflare
            .selected_zone
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| record.zone_id.clone());
        if zone_id.is_empty() || record.id.is_empty() {
            self.toast_error("The DNS record does not include a zone or record ID.");
            return Task::none();
        }
        let desired = !record.proxied;
        // Cloudflare requires TTL 1 (Auto) for proxied records; keep it unchanged when disabling.
        let patch = if desired {
            DnsRecordPatch { proxied: Some(true), ttl: Some(1), ..DnsRecordPatch::default() }
        } else {
            DnsRecordPatch { proxied: Some(false), ..DnsRecordPatch::default() }
        };
        if let Err(e) = patch.validate() {
            self.toast_error(e);
            return Task::none();
        }
        self.cloudflare.busy = true;
        self.cloudflare.action_error = None;
        let name = record.name.clone();
        Task::perform(
            async move {
                client
                    .update_dns_record(&zone_id, &record.id, &patch)
                    .await
                    .map_err(cf_err)?;
                Ok::<String, String>(format!("Proxy {} for {name}.", if desired { "enabled" } else { "disabled" }))
            },
            |result| Message::Cloudflare(CloudflareMsg::ActionDone(result)),
        )
    }

    // ---------- DNS import / export and bulk edits ----------

    fn cf_dns_zone_name(&self) -> String {
        self.cloudflare
            .selected_zone
            .as_ref()
            .and_then(|id| self.cloudflare.zones.ready().and_then(|zs| zs.iter().find(|z| &z.id == id)))
            .map(|z| z.name.clone())
            .unwrap_or_default()
    }

    fn cf_dns_reload_zone(&mut self) -> Task<Message> {
        match self.cloudflare.selected_zone.clone() {
            Some(zone_id) => self.cf_load_dns(&zone_id),
            None => Task::none(),
        }
    }

    fn cf_dns_import_preview(&mut self) {
        let zone_name = self.cf_dns_zone_name();
        let form = &mut self.cloudflare.dns_import;
        if form.text.trim().is_empty() {
            form.preview.clear();
            form.warnings.clear();
            form.error = None;
            return;
        }
        match parse_dns_import(&form.text, &zone_name) {
            Ok((records, warnings)) => {
                form.preview = records;
                form.warnings = warnings;
                form.error = None;
            }
            Err(e) => {
                form.preview.clear();
                form.warnings.clear();
                form.error = Some(e);
            }
        }
    }

    fn cf_dns_import_pick_file(&mut self) -> Task<Message> {
        if self.cloudflare.dns_import.busy {
            return Task::none();
        }
        self.cloudflare.dns_import.error = None;
        Task::perform(
            crate::update::run_blocking(|| {
                let path = rfd::FileDialog::new()
                    .set_title("Import DNS records")
                    .add_filter("DNS files", &["txt", "zone", "bind", "csv", "json"])
                    .add_filter("All files", &["*"])
                    .pick_file();
                let Some(path) = path else {
                    return Ok(None);
                };
                let meta = std::fs::metadata(&path)
                    .map_err(|e| format!("Could not read the selected file: {e}"))?;
                if meta.len() > 2 * 1024 * 1024 {
                    return Err("DNS import files must be 2 MB or smaller.".to_string());
                }
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("Could not read the selected file: {e}"))?;
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "dns-import".to_string());
                Ok(Some((name, String::from_utf8_lossy(&bytes).into_owned())))
            }),
            |result| Message::Cloudflare(CloudflareMsg::DnsImportFilePicked(result.and_then(|x| x))),
        )
    }

    fn cf_dns_import_submit(&mut self) -> Task<Message> {
        if self.cloudflare.dns_import.busy {
            return Task::none();
        }
        let Some(client) = self.cloudflare.client.clone() else {
            self.cloudflare.dns_import.error = Some("Connect a Cloudflare account first.".into());
            return Task::none();
        };
        let Some(zone_id) = self.cloudflare.selected_zone.clone().filter(|s| !s.trim().is_empty()) else {
            self.cloudflare.dns_import.error = Some("Select a domain before importing DNS records.".into());
            return Task::none();
        };
        if self.cloudflare.dns_import.preview.is_empty() {
            self.cloudflare.dns_import.error = Some("There are no valid records to import.".into());
            return Task::none();
        }
        let puts = self.cloudflare.dns_import.preview.clone();
        let total = puts.len();
        self.cloudflare.dns_import.busy = true;
        self.cloudflare.dns_import.error = None;
        Task::perform(
            async move {
                let mut done = 0usize;
                for chunk in puts.chunks(100) {
                    if let Err(e) = client.batch_dns_records(&zone_id, &[], &[], chunk).await {
                        return Err(format!(
                            "Imported {done} of {total} record(s) before failing: {}",
                            cf_err(e)
                        ));
                    }
                    done += chunk.len();
                }
                Ok::<String, String>(format!("Imported {done} DNS record(s)."))
            },
            |result| Message::Cloudflare(CloudflareMsg::DnsImportDone(result)),
        )
    }

    fn cf_dns_import_done(&mut self, result: Result<String, String>) -> Task<Message> {
        self.cloudflare.dns_import.busy = false;
        match result {
            Ok(msg) => {
                self.cloudflare.dns_import = DnsImportForm::default();
                self.cloudflare.dns_selected.clear();
                self.cloudflare.action_error = None;
                self.toast_success(msg);
            }
            Err(e) => {
                self.cloudflare.dns_import.error = Some(e.clone());
                self.toast_error(e);
            }
        }
        self.cf_dns_reload_zone()
    }

    fn cf_dns_export_open(&mut self) -> Task<Message> {
        if self.cloudflare.dns_export.busy {
            return Task::none();
        }
        let Some(records) = self.cloudflare.dns_records.ready().cloned() else {
            self.toast(BadgeKind::Warning, "Wait for the DNS records to load before exporting.");
            return Task::none();
        };
        if records.is_empty() {
            self.toast(BadgeKind::Warning, "There are no DNS records to export for this domain.");
            return Task::none();
        }
        let zone_name = self.cf_dns_zone_name();
        let text = export_bind(&zone_name, &records);
        let safe_zone: String = if zone_name.trim().is_empty() {
            "dns-zone".to_string()
        } else {
            zone_name.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '-' }).collect()
        };
        self.cloudflare.dns_export = DnsExportForm {
            open: true,
            text,
            file_name: format!("{safe_zone}-dns-zone.txt"),
            busy: false,
            error: None,
        };
        self.cloudflare.dns_import = DnsImportForm::default();
        self.cloudflare.dns_form = default_dns_form();
        Task::none()
    }

    fn cf_dns_export_save(&mut self) -> Task<Message> {
        if self.cloudflare.dns_export.busy {
            return Task::none();
        }
        let text = self.cloudflare.dns_export.text.clone();
        let file_name = self.cloudflare.dns_export.file_name.clone();
        self.cloudflare.dns_export.busy = true;
        self.cloudflare.dns_export.error = None;
        Task::perform(
            crate::update::run_blocking(move || {
                let path = rfd::FileDialog::new()
                    .set_title("Export DNS records")
                    .set_file_name(&file_name)
                    .add_filter("Zone file", &["txt", "zone"])
                    .add_filter("All files", &["*"])
                    .save_file()
                    .ok_or_else(|| "Save cancelled.".to_string())?;
                std::fs::write(&path, text).map_err(|e| format!("Could not save the DNS export: {e}"))?;
                Ok::<String, String>(path.display().to_string())
            }),
            |result| Message::Cloudflare(CloudflareMsg::DnsExportSaved(result.and_then(|x| x))),
        )
    }

    fn cf_dns_bulk_delete(&mut self) -> Task<Message> {
        if self.cloudflare.busy || self.cloudflare.dns_form.busy || self.cloudflare.dns_import.busy {
            return Task::none();
        }
        let ids = self.cloudflare.dns_selected.clone();
        if ids.is_empty() {
            self.toast(BadgeKind::Warning, "Select at least one DNS record first.");
            return Task::none();
        }
        let Some(zone_id) = self.cloudflare.selected_zone.clone().filter(|s| !s.trim().is_empty()) else {
            self.toast(BadgeKind::Warning, "Select a domain before deleting DNS records.");
            return Task::none();
        };
        let zone_name = self.cf_dns_zone_name();
        let label = if zone_name.is_empty() { "this domain".to_string() } else { zone_name };
        let count = ids.len();
        self.confirm(
            &format!("Delete {count} DNS record{}?", if count == 1 { "" } else { "s" }),
            &format!(
                "The {count} selected DNS record{} are permanently removed from {label}. Traffic for these names may stop resolving. This cannot be undone.",
                if count == 1 { "" } else { "s" }
            ),
            &format!("Delete {count} record{}", if count == 1 { "" } else { "s" }),
            true,
            PendingAction::DeleteDnsRecords { zone_id, record_ids: ids },
        );
        Task::none()
    }

    fn cf_dns_bulk_proxy(&mut self, proxied: bool) -> Task<Message> {
        if self.cloudflare.busy || self.cloudflare.dns_form.busy || self.cloudflare.dns_import.busy {
            return Task::none();
        }
        let Some(client) = self.cloudflare.client.clone() else {
            self.toast_error("Connect a Cloudflare account first.");
            return Task::none();
        };
        let Some(zone_id) = self.cloudflare.selected_zone.clone().filter(|s| !s.trim().is_empty()) else {
            self.toast(BadgeKind::Warning, "Select a domain before editing DNS records.");
            return Task::none();
        };
        let selected = self.cloudflare.dns_selected.clone();
        if selected.is_empty() {
            self.toast(BadgeKind::Warning, "Select at least one DNS record first.");
            return Task::none();
        }
        let Some(records) = self.cloudflare.dns_records.ready().cloned() else {
            return Task::none();
        };
        let mut patches: Vec<(String, DnsRecordPatch)> = Vec::new();
        let mut skipped = 0usize;
        for record in records.iter().filter(|r| selected.contains(&r.id)) {
            if !record.proxiable {
                skipped += 1;
                continue;
            }
            let patch = if proxied {
                DnsRecordPatch { proxied: Some(true), ttl: Some(1), ..DnsRecordPatch::default() }
            } else {
                DnsRecordPatch { proxied: Some(false), ..DnsRecordPatch::default() }
            };
            if let Err(e) = patch.validate() {
                self.toast_error(e);
                return Task::none();
            }
            patches.push((record.id.clone(), patch));
        }
        if patches.is_empty() {
            self.toast(BadgeKind::Warning, "Proxy is only supported for A, AAAA and CNAME records.");
            return Task::none();
        }
        let count = patches.len();
        self.cloudflare.busy = true;
        self.cloudflare.action_error = None;
        Task::perform(
            async move {
                client.batch_dns_records(&zone_id, &[], &patches, &[]).await.map_err(cf_err)?;
                let mut msg = format!(
                    "Proxy {} for {count} DNS record{}.",
                    if proxied { "enabled" } else { "disabled" },
                    if count == 1 { "" } else { "s" }
                );
                if skipped > 0 {
                    msg.push_str(&format!(" Skipped {skipped} non-proxiable record(s)."));
                }
                Ok::<String, String>(msg)
            },
            |result| Message::Cloudflare(CloudflareMsg::ActionDone(result)),
        )
    }

    // ---------- Workers ----------

    fn cf_load_workers(&mut self) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        self.cloudflare.workers = Load::Loading;
        Task::perform(
            async move { client.workers(&account).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::WorkersLoaded(result)),
        )
    }

    fn cf_workers_loaded(&mut self, result: Result<Vec<crate::cloudflare::WorkerScript>, String>) -> Task<Message> {
        match result {
            Ok(workers) => {
                self.cloudflare.last_refreshed = Some(now_ts());
                let valid = self
                    .cloudflare
                    .selected_worker
                    .as_ref()
                    .map(|name| workers.iter().any(|w| &w.name == name))
                    .unwrap_or(false);
                if !valid {
                    self.cloudflare.selected_worker = None;
                    self.cloudflare.worker_deployments = Load::Idle;
                }
                let reload = valid && matches!(self.cloudflare.worker_deployments, Load::Idle);
                let selected = self.cloudflare.selected_worker.clone();
                self.cloudflare.workers = Load::Ready(workers);
                match selected.filter(|_| reload) {
                    Some(name) => self.cf_load_worker_deployments(&name),
                    None => Task::none(),
                }
            }
            Err(e) => {
                self.cloudflare.workers = Load::Failed(e);
                self.cloudflare.selected_worker = None;
                self.cloudflare.worker_deployments = Load::Idle;
                Task::none()
            }
        }
    }

    fn cf_load_worker_deployments(&mut self, worker: &str) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        self.cloudflare.worker_deployments = Load::Loading;
        let w = worker.to_string();
        let w2 = worker.to_string();
        Task::perform(
            async move { client.worker_deployments(&account, &w).await.map_err(cf_err) },
            move |result| Message::Cloudflare(CloudflareMsg::WorkerDeploymentsLoaded { worker: w2.clone(), result }),
        )
    }

    fn cf_select_worker(&mut self, name: &str) -> Task<Message> {
        if self.cloudflare.client.is_none()
            || self
                .cloudflare
                .active_account
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        {
            return Task::none();
        }
        self.cloudflare.selected_worker = Some(name.to_string());
        self.cloudflare.worker_deployments = Load::Loading;
        self.cloudflare.action_error = None;
        self.cf_load_worker_deployments(name)
    }

    fn cf_delete_worker(&mut self, name: &str) -> Task<Message> {
        let Some(account_id) = self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()) else {
            return Task::none();
        };
        self.confirm(
            "Delete Cloudflare Worker?",
            &format!(
                "Permanently delete the Worker \"{name}\"? Its deployments and routes may stop working immediately. This cannot be undone."
            ),
            "Delete Worker",
            true,
            PendingAction::DeleteCloudflareWorker { account_id, name: name.to_string() },
        );
        Task::none()
    }

    // ---------- Pages ----------

    fn cf_load_pages(&mut self) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        self.cloudflare.pages_projects = Load::Loading;
        Task::perform(
            async move { client.pages_projects(&account).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::PagesLoaded(result)),
        )
    }

    fn cf_pages_loaded(&mut self, result: Result<Vec<crate::cloudflare::PagesProject>, String>) -> Task<Message> {
        match result {
            Ok(projects) => {
                self.cloudflare.last_refreshed = Some(now_ts());
                let valid = self
                    .cloudflare
                    .selected_pages
                    .as_ref()
                    .map(|name| projects.iter().any(|p| &p.name == name))
                    .unwrap_or(false);
                if !valid {
                    self.cloudflare.selected_pages = None;
                    self.cloudflare.pages_deployments = Load::Idle;
                }
                let reload = valid && matches!(self.cloudflare.pages_deployments, Load::Idle);
                let selected = self.cloudflare.selected_pages.clone();
                self.cloudflare.pages_projects = Load::Ready(projects);
                match selected.filter(|_| reload) {
                    Some(name) => self.cf_load_pages_deployments(&name),
                    None => Task::none(),
                }
            }
            Err(e) => {
                self.cloudflare.pages_projects = Load::Failed(e);
                self.cloudflare.selected_pages = None;
                self.cloudflare.pages_deployments = Load::Idle;
                Task::none()
            }
        }
    }

    fn cf_load_pages_deployments(&mut self, project: &str) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        self.cloudflare.pages_deployments = Load::Loading;
        let p = project.to_string();
        let p2 = project.to_string();
        Task::perform(
            async move { client.pages_deployments(&account, &p).await.map_err(cf_err) },
            move |result| Message::Cloudflare(CloudflareMsg::PagesDeploymentsLoaded { project: p2.clone(), result }),
        )
    }

    fn cf_select_pages(&mut self, project: &str) -> Task<Message> {
        if self.cloudflare.client.is_none()
            || self
                .cloudflare
                .active_account
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        {
            return Task::none();
        }
        self.cloudflare.selected_pages = Some(project.to_string());
        self.cloudflare.pages_deployments = Load::Loading;
        self.cloudflare.action_error = None;
        self.cf_load_pages_deployments(project)
    }

    fn cf_retry_pages_deployment(&mut self, project: &str, deployment_id: &str) -> Task<Message> {
        if self.cloudflare.busy {
            return Task::none();
        }
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        let project = project.to_string();
        let deployment_id = deployment_id.to_string();
        self.cloudflare.busy = true;
        self.cloudflare.action_error = None;
        Task::perform(
            async move {
                let dep = client
                    .retry_pages_deployment(&account, &project, &deployment_id)
                    .await
                    .map_err(cf_err)?;
                let short = if dep.short_id.trim().is_empty() { deployment_id } else { dep.short_id };
                Ok::<String, String>(format!("Retry requested for deployment {short}."))
            },
            |result| Message::Cloudflare(CloudflareMsg::ActionDone(result)),
        )
    }

    fn cf_rollback_pages_deployment(&mut self, project: &str, deployment_id: &str) -> Task<Message> {
        if self.cloudflare.busy {
            return Task::none();
        }
        let Some(account_id) = self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()) else {
            self.toast_error("Connect a Cloudflare account first.");
            return Task::none();
        };
        if project.trim().is_empty() || deployment_id.trim().is_empty() {
            return Task::none();
        }
        let short: String = deployment_id.chars().take(12).collect();
        self.confirm(
            "Roll back Pages deployment?",
            &format!(
                "Roll back the production site for \"{project}\" to deployment #{short}? The current production deployment is replaced; you can roll forward to another deployment later."
            ),
            "Roll back",
            false,
            PendingAction::RollbackCloudflarePagesDeployment {
                account_id,
                project: project.to_string(),
                deployment_id: deployment_id.to_string(),
            },
        );
        Task::none()
    }

    fn cf_delete_pages_project(&mut self, name: &str) -> Task<Message> {
        let Some(account_id) = self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()) else {
            return Task::none();
        };
        self.confirm(
            "Delete Pages project?",
            &format!(
                "Permanently delete the Pages project \"{name}\" and its deployments? Deployed sites and custom domains will stop serving. This cannot be undone."
            ),
            "Delete project",
            true,
            PendingAction::DeleteCloudflarePagesProject { account_id, name: name.to_string() },
        );
        Task::none()
    }

    // ---------- Tunnels ----------

    fn cf_load_tunnels(&mut self) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        self.cloudflare.tunnels = Load::Loading;
        Task::perform(
            async move { client.tunnels(&account).await.map_err(cf_err) },
            |result| Message::Cloudflare(CloudflareMsg::TunnelsLoaded(result)),
        )
    }

    fn cf_tunnels_loaded(&mut self, result: Result<Vec<crate::cloudflare::CloudflareTunnel>, String>) -> Task<Message> {
        match result {
            Ok(tunnels) => {
                self.cloudflare.last_refreshed = Some(now_ts());
                let valid = self
                    .cloudflare
                    .selected_tunnel
                    .as_ref()
                    .map(|id| tunnels.iter().any(|t| &t.id == id))
                    .unwrap_or(false);
                if !valid {
                    self.cloudflare.selected_tunnel = None;
                    self.cloudflare.tunnel_config = Load::Idle;
                }
                let reload = valid && matches!(self.cloudflare.tunnel_config, Load::Idle);
                let selected = self.cloudflare.selected_tunnel.clone();
                self.cloudflare.tunnels = Load::Ready(tunnels);
                let mut tasks = Vec::new();
                if let Some(id) = selected.filter(|_| reload) {
                    tasks.push(self.cf_load_tunnel_config(&id));
                }
                tasks.push(self.cf_load_tunnel_routes());
                Task::batch(tasks)
            }
            Err(e) => {
                self.cloudflare.tunnels = Load::Failed(e);
                self.cloudflare.selected_tunnel = None;
                self.cloudflare.tunnel_config = Load::Idle;
                self.cloudflare.tunnel_routes = Load::Idle;
                Task::none()
            }
        }
    }

    fn cf_load_tunnel_config(&mut self, tunnel_id: &str) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        self.cloudflare.tunnel_config = Load::Loading;
        let t = tunnel_id.to_string();
        let t2 = tunnel_id.to_string();
        Task::perform(
            async move { client.tunnel_config(&account, &t).await.map_err(cf_err) },
            move |result| Message::Cloudflare(CloudflareMsg::TunnelConfigLoaded { tunnel_id: t2.clone(), result }),
        )
    }

    fn cf_select_tunnel(&mut self, id: &str) -> Task<Message> {
        if self.cloudflare.client.is_none()
            || self
                .cloudflare
                .active_account
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        {
            return Task::none();
        }
        self.cloudflare.selected_tunnel = Some(id.to_string());
        self.cloudflare.tunnel_config = Load::Loading;
        self.cloudflare.action_error = None;
        self.cf_load_tunnel_config(id)
    }

    fn cf_load_tunnel_routes(&mut self) -> Task<Message> {
        let (Some(client), Some(account)) = (
            self.cloudflare.client.clone(),
            self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()),
        ) else {
            return Task::none();
        };
        let Some(tunnels) = self.cloudflare.tunnels.ready().cloned() else {
            self.cloudflare.tunnel_routes = Load::Idle;
            return Task::none();
        };
        if tunnels.is_empty() {
            self.cloudflare.tunnel_routes = Load::Ready(Vec::new());
            return Task::none();
        }
        self.cloudflare.tunnel_routes = Load::Loading;
        let targets: Vec<(String, String)> = tunnels.into_iter().map(|t| (t.id, t.name)).collect();
        Task::perform(
            async move {
                let mut groups: Vec<TunnelRouteGroup> = Vec::with_capacity(targets.len());
                for (tunnel_id, tunnel_name) in targets {
                    match client.tunnel_config(&account, &tunnel_id).await {
                        Ok(config) => groups.push(TunnelRouteGroup {
                            tunnel_id,
                            tunnel_name,
                            routes: parse_tunnel_routes(&config),
                            error: None,
                        }),
                        Err(e) => groups.push(TunnelRouteGroup {
                            tunnel_id,
                            tunnel_name,
                            routes: Vec::new(),
                            error: Some(cf_err(e)),
                        }),
                    }
                }
                Ok::<Vec<TunnelRouteGroup>, String>(groups)
            },
            |result| Message::Cloudflare(CloudflareMsg::TunnelRoutesLoaded(result)),
        )
    }

    fn cf_delete_tunnel(&mut self, id: &str, name: &str) -> Task<Message> {
        let Some(account_id) = self.cloudflare.active_account.clone().filter(|s| !s.trim().is_empty()) else {
            return Task::none();
        };
        self.confirm(
            "Delete Cloudflare Tunnel?",
            &format!(
                "Permanently delete the tunnel \"{name}\"? Connected cloudflared instances lose their connection and its configuration is removed. This cannot be undone."
            ),
            "Delete tunnel",
            true,
            PendingAction::DeleteCloudflareTunnel {
                account_id,
                tunnel_id: id.to_string(),
                name: name.to_string(),
            },
        );
        Task::none()
    }

    // ---------- Analytics ----------

    fn cf_load_analytics(&mut self, zone_id: &str, days: u32) -> Task<Message> {
        let Some(client) = self.cloudflare.client.clone() else {
            return Task::none();
        };
        self.cloudflare.analytics = Load::Loading;
        self.cloudflare.analytics_zone = Some(zone_id.to_string());
        let z2 = zone_id.to_string();
        if zone_id == ALL_ZONES_ANALYTICS {
            let zones = self.cloudflare.zones.ready().cloned().unwrap_or_default();
            if zones.is_empty() {
                self.cloudflare.analytics = Load::Failed("No domains are available for account analytics.".into());
                return Task::none();
            }
            return Task::perform(
                async move {
                    let tasks = zones.into_iter().map(|zone| {
                        let client = client.clone();
                        let zid = zone.id.clone();
                        async move {
                            client
                                .zone_http_analytics(&zid, days)
                                .await
                                .map_err(|e| format!("{} (zone {zid})", cf_err(e)))
                        }
                    });
                    let results = futures::future::join_all(tasks).await;
                    let mut merged: std::collections::BTreeMap<String, crate::cloudflare::AnalyticsPoint> =
                        std::collections::BTreeMap::new();
                    for result in results {
                        let range = result?;
                        for p in range.points {
                            let entry = merged.entry(p.date.clone()).or_insert_with(|| crate::cloudflare::AnalyticsPoint {
                                date: p.date.clone(),
                                ..Default::default()
                            });
                            entry.requests = entry.requests.saturating_add(p.requests);
                            entry.bytes = entry.bytes.saturating_add(p.bytes);
                            entry.cached_requests = entry.cached_requests.saturating_add(p.cached_requests);
                            entry.cached_bytes = entry.cached_bytes.saturating_add(p.cached_bytes);
                            entry.threats = entry.threats.saturating_add(p.threats);
                            entry.page_views = entry.page_views.saturating_add(p.page_views);
                            entry.uniques = entry.uniques.saturating_add(p.uniques);
                        }
                    }
                    let points: Vec<crate::cloudflare::AnalyticsPoint> = merged.into_values().collect();
                    Ok::<crate::cloudflare::AnalyticsRange, String>(crate::cloudflare::AnalyticsRange::from_points(days, points))
                },
                move |result| Message::Cloudflare(CloudflareMsg::AnalyticsLoaded { zone_id: z2.clone(), result }),
            );
        }
        let zone = zone_id.to_string();
        Task::perform(
            async move { client.zone_http_analytics(&zone, days).await.map_err(cf_err) },
            move |result| Message::Cloudflare(CloudflareMsg::AnalyticsLoaded { zone_id: z2.clone(), result }),
        )
    }

    // ---------- Actions ----------

    fn cf_action_done(&mut self, result: Result<String, String>) -> Task<Message> {
        self.cloudflare.busy = false;
        match result {
            Ok(msg) => {
                self.cloudflare.action_error = None;
                self.toast_success(msg);
                self.cf_reload_after_action()
            }
            Err(e) => {
                self.cloudflare.action_error = Some(e.clone());
                self.toast_error(e);
                Task::none()
            }
        }
    }

    fn cf_reload_after_action(&mut self) -> Task<Message> {
        match self.cloudflare.tab {
            CloudflareTab::Dns => match self.cloudflare.selected_zone.clone() {
                Some(zone_id) => self.cf_load_dns(&zone_id),
                None => Task::none(),
            },
            CloudflareTab::Workers => self.cf_load_workers(),
            CloudflareTab::Pages => {
                let mut tasks = vec![self.cf_load_pages()];
                if let Some(project) = self.cloudflare.selected_pages.clone() {
                    self.cloudflare.pages_deployments = Load::Idle;
                    tasks.push(self.cf_load_pages_deployments(&project));
                }
                Task::batch(tasks)
            }
            CloudflareTab::Tunnels => self.cf_load_tunnels(),
            CloudflareTab::Analytics => {
                if let Some(zone_id) = self.cloudflare.analytics_zone.clone() {
                    let days = self.cloudflare.analytics_days;
                    self.cf_load_analytics(&zone_id, days)
                } else {
                    Task::none()
                }
            }
            CloudflareTab::Overview => self.cf_load_resources(),
            CloudflareTab::Accounts => {
                self.cloudflare.credentials = Load::Ready(self.db.cloudflare_credentials());
                Task::none()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_form(rtype: &str, content: &str) -> DnsForm {
        DnsForm {
            open: true,
            rtype: rtype.into(),
            name: "www".into(),
            content: content.into(),
            ttl: "1".into(),
            ..DnsForm::default()
        }
    }

    #[test]
    fn dns_form_builds_valid_input_for_common_types() {
        let input = dns_input_from_form(&base_form("a", " 203.0.113.10 ")).expect("valid A record");
        assert_eq!(input.rtype, "A");
        assert_eq!(input.name, "www");
        assert_eq!(input.content, "203.0.113.10");
        assert_eq!(input.ttl, 1);
        assert!(!input.proxied);

        let mut mx = base_form("MX", "mail.example.com");
        mx.ttl = "3600".into();
        mx.priority = "10".into();
        let input = dns_input_from_form(&mx).expect("valid MX record");
        assert_eq!(input.priority, Some(10));
        assert_eq!(input.ttl, 3600);
        let patch = dns_patch_from_input(&input);
        assert_eq!(patch.priority, Some(10));
        assert_eq!(patch.rtype.as_deref(), Some("MX"));
    }

    #[test]
    fn dns_form_validation_reports_clear_errors() {
        let mut f = base_form("A", "203.0.113.10");
        f.ttl = "99".into();
        assert!(dns_input_from_form(&f).unwrap_err().contains("TTL"));

        let mut f = base_form("MX", "mail.example.com");
        f.priority = "".into();
        assert!(dns_input_from_form(&f).unwrap_err().contains("priority"));

        let mut f = base_form("MX", "mail.example.com");
        f.priority = "70000".into();
        assert!(dns_input_from_form(&f).unwrap_err().contains("Priority"));

        let mut f = base_form("TXT", "v=spf1 -all");
        f.proxied = true;
        let input = dns_input_from_form(&f).expect("TXT cannot be proxied but is valid DNS only");
        assert!(!input.proxied, "proxy must be disabled for non-proxiable record types");
    }

    #[test]
    fn dns_form_requires_valid_content_and_name() {
        assert!(dns_input_from_form(&base_form("A", "not-an-ip")).is_err());
        let mut f = base_form("A", "203.0.113.10");
        f.name = "bad name".into();
        assert!(dns_input_from_form(&f).is_err());
    }
}
