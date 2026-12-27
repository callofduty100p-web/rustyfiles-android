//! Privacy helpers for P13: app-lock state/timing, auto-lock, hidden previews and honest
//! explanation metadata.
//!
//! Nothing here fakes platform behaviour:
//! - [`AppLockController`] only tracks lock state and timing. Actual PIN/password/biometric
//!   verification is done by Android (or the host UI); call [`AppLockController::on_unlock_succeeded`]
//!   only after that verification succeeds. While no credential is configured, app lock is
//!   reported as inactive with a warning instead of pretending to lock.
//! - Hidden previews and screenshot blocking are user-preference flags. The platform layer
//!   must apply them (recents preview / `FLAG_SECURE`). The explanations state clearly that
//!   "hidden" is not "encrypted".

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// User-configurable privacy preferences (serializable for settings persistence).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacySettings {
    /// Whether the user asked for app lock.
    pub app_lock_enabled: bool,
    /// Require unlock on a cold start when app lock is active.
    pub lock_on_launch: bool,
    /// Lock as soon as the app goes to the background.
    pub lock_on_background: bool,
    /// Lock when returning to the app after it spent at least this many seconds in background.
    pub lock_after_background_secs: Option<u64>,
    /// Lock after this many seconds without user activity while unlocked.
    pub lock_after_inactivity_secs: Option<u64>,
    /// Hide file names/thumbnails in the recent-apps overview (not encryption).
    pub hidden_previews: bool,
    /// Request screenshot/screen-recording blocking in the app switcher (platform flag only).
    pub block_screenshots: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            app_lock_enabled: false,
            lock_on_launch: true,
            lock_on_background: false,
            lock_after_background_secs: Some(60),
            lock_after_inactivity_secs: Some(300),
            hidden_previews: true,
            block_screenshots: false,
        }
    }
}

/// Snapshot for settings/about UI. Includes warnings for misconfigured states.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivacyStatus {
    /// What the user asked for in settings.
    pub app_lock_enabled: bool,
    /// True only when app lock is enabled *and* a credential is configured.
    pub app_lock_active: bool,
    pub locked: bool,
    pub hidden_previews: bool,
    pub block_screenshots: bool,
    pub credential_configured: bool,
    /// Present when lock is requested but no credential is set up (the app is not locked).
    pub configuration_warning: Option<String>,
}

/// App-lock state machine with background and inactivity timing.
///
/// Time is passed in as [`Instant`] by the caller so the controller never starts timers or
/// background threads. The platform foreground/background callbacks and an activity poke
/// drive it.
#[derive(Debug, Clone)]
pub struct AppLockController {
    settings: PrivacySettings,
    credential_configured: bool,
    locked: bool,
    backgrounded_at: Option<Instant>,
    last_activity_at: Instant,
    last_unlock_at: Option<Instant>,
}

impl AppLockController {
    /// Creates a controller. If app lock is enabled, a credential is configured and
    /// `lock_on_launch` is set, the controller starts locked.
    pub fn new(settings: PrivacySettings, credential_configured: bool, now: Instant) -> Self {
        let active = settings.app_lock_enabled && credential_configured;
        let locked = active && settings.lock_on_launch;
        Self {
            settings,
            credential_configured,
            locked,
            backgrounded_at: None,
            last_activity_at: now,
            last_unlock_at: None,
        }
    }

    /// Current settings.
    pub fn settings(&self) -> &PrivacySettings {
        &self.settings
    }

    /// True when app lock is enabled and a credential exists.
    pub fn app_lock_active(&self) -> bool {
        self.settings.app_lock_enabled && self.credential_configured
    }

    /// True while the app content must be hidden behind the lock screen.
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// Snapshot including the misconfiguration warning.
    pub fn status(&self) -> PrivacyStatus {
        let warning = if self.settings.app_lock_enabled && !self.credential_configured {
            Some(
                "App lock is enabled in settings, but no PIN, password or biometric is set up, so the app is not locked. Set up a device credential or app PIN first."
                    .to_string(),
            )
        } else {
            None
        };
        PrivacyStatus {
            app_lock_enabled: self.settings.app_lock_enabled,
            app_lock_active: self.app_lock_active(),
            locked: self.locked,
            hidden_previews: self.settings.hidden_previews,
            block_screenshots: self.settings.block_screenshots,
            credential_configured: self.credential_configured,
            configuration_warning: warning,
        }
    }

    /// Records user interaction (touch, navigation, typing). Resets inactivity timing.
    pub fn on_user_activity(&mut self, now: Instant) {
        self.last_activity_at = now;
    }

    /// Reports that the app moved to the background.
    pub fn on_background(&mut self, now: Instant) {
        self.backgrounded_at = Some(now);
        if self.app_lock_active() && self.settings.lock_on_background {
            self.locked = true;
        }
    }

    /// Reports that the app returned to the foreground.
    ///
    /// Locks if the app spent at least `lock_after_background_secs` in the background.
    /// Resets inactivity timing when the app is still unlocked.
    pub fn on_foreground(&mut self, now: Instant) {
        if let Some(backgrounded_at) = self.backgrounded_at.take() {
            let background_timed_out = self
                .settings
                .lock_after_background_secs
                .map(|secs| {
                    now.saturating_duration_since(backgrounded_at) >= Duration::from_secs(secs)
                })
                .unwrap_or(false);
            if self.app_lock_active() && !self.locked && background_timed_out {
                self.locked = true;
            }
        }
        if !self.locked {
            self.last_activity_at = now;
        }
    }

    /// Periodic inactivity check; call from the UI tick or on resume.
    ///
    /// Returns true if this call changed the state to locked.
    pub fn tick(&mut self, now: Instant) -> bool {
        if !self.app_lock_active() || self.locked {
            return false;
        }
        let inactivity_timed_out = self
            .settings
            .lock_after_inactivity_secs
            .map(|secs| {
                now.saturating_duration_since(self.last_activity_at) >= Duration::from_secs(secs)
            })
            .unwrap_or(false);
        if inactivity_timed_out {
            self.locked = true;
            return true;
        }
        false
    }

    /// Locks now (manual lock button or policy). Does nothing without an active credential,
    /// so a misconfigured lock cannot lock the user out.
    pub fn lock_now(&mut self) {
        if self.app_lock_active() {
            self.locked = true;
        }
    }

    /// Must be called **after** Android/UI credential verification succeeds.
    ///
    /// This method does not verify any PIN, password or biometric itself; it only updates
    /// lock state and timing.
    pub fn on_unlock_succeeded(&mut self, now: Instant) {
        if self.credential_configured {
            self.locked = false;
            self.backgrounded_at = None;
            self.last_activity_at = now;
            self.last_unlock_at = Some(now);
        }
    }

    /// Updates whether a device credential or app PIN/password exists.
    ///
    /// Removing the credential disables locking and unlocks (there is nothing left to verify
    /// against). Adding a credential while app lock is enabled does not lock immediately; the
    /// next launch, background transition or inactivity timeout applies it.
    pub fn set_credential_configured(&mut self, configured: bool, now: Instant) {
        self.credential_configured = configured;
        if !configured {
            self.locked = false;
        } else {
            self.last_activity_at = now;
        }
    }

    /// Applies new settings. Disabling app lock (or having no credential) unlocks and clears
    /// pending timing. Enabling lock does not lock immediately.
    pub fn update_settings(&mut self, settings: PrivacySettings, now: Instant) {
        let was_active = self.app_lock_active();
        self.settings = settings;
        let now_active = self.app_lock_active();
        if !now_active {
            self.locked = false;
            self.backgrounded_at = None;
        } else if !was_active {
            self.locked = false;
        }
        self.last_activity_at = now;
    }

    /// Whether the platform should hide file names/thumbnails in the recents overview.
    pub fn should_hide_previews(&self) -> bool {
        self.settings.hidden_previews
    }

    /// Whether the platform should apply screenshot/screen-recording blocking.
    pub fn should_block_screenshots(&self) -> bool {
        self.settings.block_screenshots
    }

    /// Last successful unlock time, if any.
    pub fn last_unlock_at(&self) -> Option<Instant> {
        self.last_unlock_at
    }
}

/// Honest, user-facing explanation metadata for privacy features.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyExplanation {
    /// Stable feature identifier.
    pub feature: String,
    pub title: String,
    pub summary: String,
    /// What the feature does protect.
    pub protects: Vec<String>,
    /// What the feature does not protect. Shown alongside the summary.
    pub limitations: Vec<String>,
}

fn string_list(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_string()).collect()
}

/// Explanations for all privacy features. UI must show the summary and limitations verbatim
/// (translated if needed) so "hidden" is never presented as "encrypted".
pub fn privacy_explanations() -> Vec<PrivacyExplanation> {
    vec![
        PrivacyExplanation {
            feature: "hidden_previews".into(),
            title: "Hide previews in recent apps".into(),
            summary: "Hidden previews hide file names and thumbnails in the recent-apps overview. Hidden is not encrypted: files on storage stay exactly as they are.".into(),
            protects: string_list(&["File names and thumbnails in the recent-apps overview and app-switcher snapshots."]),
            limitations: string_list(&[
                "This does not encrypt any file. Other apps with storage access can still read unencrypted files.",
                "A screen recording or screenshot taken while the file is open is not affected unless screenshot blocking is also enabled.",
                "To actually encrypt files, add them to the encrypted vault.",
            ]),
        },
        PrivacyExplanation {
            feature: "app_lock".into(),
            title: "App lock".into(),
            summary: "App lock requires your PIN, password or biometric before showing RustyFiles content. It does not encrypt files.".into(),
            protects: string_list(&["Opening the app or returning to it after the auto-lock delay."]),
            limitations: string_list(&[
                "Files stay readable by other apps and by tools that access storage directly.",
                "Verification is performed by Android or the app PIN screen; if no credential is set up, app lock stays inactive and says so.",
                "Notifications shown by other apps are not covered.",
            ]),
        },
        PrivacyExplanation {
            feature: "screenshots".into(),
            title: "Block screenshots".into(),
            summary: "Asks Android to block screenshots and screen recordings of the app window.".into(),
            protects: string_list(&["New screenshots and screen recordings of the RustyFiles window while the flag is applied."]),
            limitations: string_list(&[
                "Only works while the platform applies the secure-window flag; external cameras can still photograph the screen.",
                "Does not encrypt files or change recent-apps data on its own.",
            ]),
        },
        PrivacyExplanation {
            feature: "vault".into(),
            title: "Encrypted vault".into(),
            summary: "Files added to the vault are encrypted with AES-256-GCM using a random key per file. Only files inside the vault are encrypted.".into(),
            protects: string_list(&["File contents and file names of entries stored in the vault."]),
            limitations: string_list(&[
                "Original files outside the vault remain unencrypted until they are deleted by you.",
                "File sizes (and approximate chunk count) are visible to someone who can read the vault folder.",
                "If the vault password, recovery password and recovery file are all lost, the vault cannot be recovered.",
                "Legacy vaults derive password keys with PBKDF2-HMAC-SHA256; new or migrated vaults can use Argon2id. The default `Vault::create` API keeps PBKDF2 for backward compatibility until the caller selects Argon2id.",
            ]),
        },
        PrivacyExplanation {
            feature: "local_only".into(),
            title: "Stays on this device".into(),
            summary: "Vault, privacy and backup features work offline. There is no account, no cloud service and no telemetry.".into(),
            protects: string_list(&["Vault and backup processing stays on the device unless you choose a network destination yourself."]),
            limitations: string_list(&["Backups written to SD cards, USB or network storage are only as private as that destination (use the vault or the backup transform hook for encryption)."]),
        },
    ]
}

/// Looks up one explanation by feature id.
pub fn explanation_for(feature: &str) -> Option<PrivacyExplanation> {
    privacy_explanations()
        .into_iter()
        .find(|explanation| explanation.feature == feature)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn protected_settings() -> PrivacySettings {
        PrivacySettings {
            app_lock_enabled: true,
            ..PrivacySettings::default()
        }
    }

    #[test]
    fn no_credential_never_fakes_a_lock() {
        let now = Instant::now();
        let settings = PrivacySettings {
            app_lock_enabled: true,
            lock_on_launch: true,
            lock_on_background: true,
            ..PrivacySettings::default()
        };
        let mut controller = AppLockController::new(settings, false, now);
        assert!(!controller.app_lock_active());
        assert!(!controller.is_locked());
        controller.lock_now();
        assert!(!controller.is_locked());
        controller.on_background(now);
        assert!(!controller.is_locked());
        controller.on_foreground(now + Duration::from_secs(600));
        assert!(!controller.is_locked());
        let status = controller.status();
        assert!(status.app_lock_enabled);
        assert!(!status.app_lock_active);
        assert!(!status.locked);
        assert!(status.configuration_warning.is_some());
    }

    #[test]
    fn launch_lock_and_unlock_flow() {
        let t0 = Instant::now();
        let mut controller = AppLockController::new(protected_settings(), true, t0);
        assert!(controller.app_lock_active());
        assert!(controller.is_locked(), "lock_on_launch should start locked");
        assert!(controller.status().configuration_warning.is_none());

        controller.lock_now();
        assert!(controller.is_locked());

        controller.on_unlock_succeeded(t0 + Duration::from_secs(1));
        assert!(!controller.is_locked());
        assert_eq!(
            controller.last_unlock_at(),
            Some(t0 + Duration::from_secs(1))
        );

        controller.lock_now();
        assert!(controller.is_locked());
    }

    #[test]
    fn background_lock_immediate_and_delayed() {
        let t0 = Instant::now();

        // Immediate lock on background.
        let mut immediate = PrivacySettings {
            app_lock_enabled: true,
            lock_on_launch: false,
            lock_on_background: true,
            ..PrivacySettings::default()
        };
        let mut controller = AppLockController::new(immediate.clone(), true, t0);
        assert!(!controller.is_locked());
        controller.on_background(t0 + Duration::from_secs(1));
        assert!(controller.is_locked());
        controller.on_unlock_succeeded(t0 + Duration::from_secs(2));
        assert!(!controller.is_locked());

        // Delayed lock: 60 seconds in background triggers, 59 does not.
        immediate.lock_on_background = false;
        immediate.lock_after_background_secs = Some(60);
        let mut delayed = AppLockController::new(immediate, true, t0);
        assert!(!delayed.is_locked());
        delayed.on_background(t0 + Duration::from_secs(10));
        delayed.on_foreground(t0 + Duration::from_secs(69));
        assert!(!delayed.is_locked(), "59 seconds should not lock");
        delayed.on_background(t0 + Duration::from_secs(70));
        delayed.on_foreground(t0 + Duration::from_secs(130));
        assert!(delayed.is_locked(), "60 seconds should lock");

        // Disabled delay option never locks on background.
        let none = PrivacySettings {
            app_lock_enabled: true,
            lock_on_launch: false,
            lock_on_background: false,
            lock_after_background_secs: None,
            ..PrivacySettings::default()
        };
        let mut never = AppLockController::new(none, true, t0);
        never.on_background(t0);
        never.on_foreground(t0 + Duration::from_secs(86_400));
        assert!(!never.is_locked());
    }

    #[test]
    fn inactivity_timeout_locks_once() {
        let t0 = Instant::now();
        let settings = PrivacySettings {
            app_lock_enabled: true,
            lock_on_launch: false,
            lock_on_background: false,
            lock_after_background_secs: None,
            lock_after_inactivity_secs: Some(300),
            ..PrivacySettings::default()
        };
        let mut controller = AppLockController::new(settings, true, t0);
        assert!(!controller.tick(t0 + Duration::from_secs(299)));
        controller.on_user_activity(t0 + Duration::from_secs(100));
        assert!(!controller.tick(t0 + Duration::from_secs(399)));
        assert!(controller.tick(t0 + Duration::from_secs(400)));
        assert!(controller.is_locked());
        // Already locked: further ticks report no transition.
        assert!(!controller.tick(t0 + Duration::from_secs(1000)));

        // Activity while locked must not unlock.
        controller.on_user_activity(t0 + Duration::from_secs(1001));
        assert!(controller.is_locked());
    }

    #[test]
    fn settings_and_credential_updates() {
        let t0 = Instant::now();
        let mut controller = AppLockController::new(PrivacySettings::default(), false, t0);
        assert!(!controller.app_lock_active());

        let settings = PrivacySettings {
            app_lock_enabled: true,
            ..PrivacySettings::default()
        };
        controller.update_settings(settings, t0);
        assert!(!controller.app_lock_active(), "still no credential");

        controller.set_credential_configured(true, t0);
        assert!(controller.app_lock_active());
        assert!(
            !controller.is_locked(),
            "enabling does not lock immediately"
        );
        controller.lock_now();
        assert!(controller.is_locked());

        controller.set_credential_configured(false, t0);
        assert!(!controller.is_locked(), "removing credential unlocks");

        controller.set_credential_configured(true, t0);
        controller.lock_now();
        assert!(controller.is_locked());
        controller.update_settings(PrivacySettings::default(), t0);
        assert!(!controller.is_locked(), "disabling app lock unlocks");
    }

    #[test]
    fn hidden_previews_are_a_flag_and_explanations_say_not_encrypted() {
        let t0 = Instant::now();
        let mut controller = AppLockController::new(PrivacySettings::default(), false, t0);
        assert!(controller.should_hide_previews());
        assert!(!controller.should_block_screenshots());

        let settings = PrivacySettings {
            hidden_previews: false,
            block_screenshots: true,
            ..PrivacySettings::default()
        };
        controller.update_settings(settings, t0);
        assert!(!controller.should_hide_previews());
        assert!(controller.should_block_screenshots());

        let hidden = explanation_for("hidden_previews").expect("explanation");
        let text = format!(
            "{} {} {}",
            hidden.summary,
            hidden.protects.join(" "),
            hidden.limitations.join(" ")
        )
        .to_lowercase();
        assert!(
            text.contains("not encrypted"),
            "must say hidden is not encrypted: {text}"
        );
        assert!(text.contains("does not encrypt"));

        let all = privacy_explanations();
        assert!(all.iter().any(|e| e.feature == "vault"));
        assert!(all.iter().any(|e| e.feature == "local_only"));
        for explanation in &all {
            assert!(!explanation.summary.is_empty());
            assert!(!explanation.limitations.is_empty());
        }
    }
}
