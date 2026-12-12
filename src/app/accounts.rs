use crate::*;

impl NebulaApp {
    pub(crate) fn start_sign_in(&mut self) {
        if self.auth_rx.is_some() {
            return;
        }
        self.auth_pending = None;
        self.status = "Starting Microsoft sign-in...".to_string();
        self.auth_rx = Some(auth::spawn_login());
    }

    /// Removes the active account; the next saved one (if any) becomes active.
    pub(crate) fn sign_out(&mut self) {
        match auth::clear_session() {
            Ok(()) => {
                self.session = auth::load_session().ok().flatten();
                self.accounts = auth::list_accounts();
                self.status = match &self.session {
                    Some(s) => format!("Switched to {}.", s.name),
                    None => "Signed out.".to_string(),
                };
            }
            Err(e) => self.status = format!("Sign-out error: {e:#}"),
        }
    }

    pub(crate) fn switch_account(&mut self, uuid: &str) {
        match auth::set_active(uuid) {
            Ok(Some(session)) => {
                self.status = format!("Switched to {}.", session.name);
                self.session = Some(session);
            }
            Ok(None) => self.status = "That account no longer exists.".to_string(),
            Err(e) => self.status = format!("Could not switch account: {e:#}"),
        }
        self.accounts = auth::list_accounts();
    }

    pub(crate) fn open_offline_dialog(&mut self) {
        self.offline_open = true;
        self.offline_name.clear();
        self.offline_err.clear();
        self.offline_fresh = true;
    }

    pub(crate) fn add_offline_account(&mut self) {
        match auth::add_offline(&self.offline_name) {
            Ok(session) => {
                self.status = format!("Added offline account {}.", session.name);
                self.session = Some(session);
                self.offline_open = false;
                self.accounts = auth::list_accounts();
            }
            Err(e) => self.offline_err = format!("{e:#}"),
        }
    }
}
