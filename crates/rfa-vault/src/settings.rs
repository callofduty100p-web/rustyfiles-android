//! Backup profiles, exportable settings and the Android JobScheduler-style hook.
//!
//! This crate never calls Android APIs. A platform adapter implements [`JobScheduler`]
//! (for example using `android.app.job.JobScheduler`) and receives plain data structs.

use crate::backup::BackupError;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Current export format version for [`BackupSettings`].
pub const SETTINGS_FORMAT_VERSION: u32 = 1;
/// Android `JobScheduler` minimum periodic interval. Schedule specs below this are rejected.
pub const MIN_SCHEDULE_INTERVAL_MINUTES: u32 = 15;
/// Maximum accepted profile id length.
pub const MAX_PROFILE_ID_LEN: usize = 128;

/// How a backup profile reconciles the source and destination trees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SyncMode {
    /// Backup source -> destination. Destination extras are never deleted; source deletions
    /// only drop the manifest entry while destination copies are kept.
    #[default]
    OneWay,
    /// Keep both sides in sync. Deletions propagate (to trash) only for unchanged files that
    /// existed in the previous manifest; conflicting edits require a policy decision.
    TwoWay,
    /// Make destination match source. Destination extras/deletions are routed to the trash sink.
    Mirror,
}

/// Whether unchanged files may reuse the previous manifest's hash instead of re-reading them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackupKind {
    /// Reuse the manifest hash when size and side-specific mtime match.
    #[default]
    Incremental,
    /// Hash every file on both sides regardless of the manifest.
    Full,
}

/// A named backup/sync configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupProfile {
    pub id: String,
    pub name: String,
    pub source_root: PathBuf,
    pub destination_root: PathBuf,
    /// If non-empty, only files matching at least one include pattern are processed.
    pub include: Vec<String>,
    /// Files/directories matching any exclude pattern are skipped (directories are pruned).
    pub exclude: Vec<String>,
    pub mode: SyncMode,
    pub kind: BackupKind,
}

/// Checks that a profile id is usable as a scheduler job id and manifest owner.
pub fn validate_profile_id(id: &str) -> Result<(), BackupError> {
    if id.is_empty() || id.len() > MAX_PROFILE_ID_LEN {
        return Err(BackupError::InvalidProfile(format!(
            "profile id must be 1..={MAX_PROFILE_ID_LEN} characters"
        )));
    }
    if !id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return Err(BackupError::InvalidProfile(
            "profile id may contain only ASCII letters, digits, '-' and '_'".into(),
        ));
    }
    Ok(())
}

impl BackupProfile {
    /// Validates profile fields and root relationships (lexical check; planning also checks
    /// canonical paths when the roots exist).
    pub fn validate(&self) -> Result<(), BackupError> {
        validate_profile_id(&self.id)?;
        if self.name.trim().is_empty() {
            return Err(BackupError::InvalidProfile(
                "profile name must not be empty".into(),
            ));
        }
        if self.source_root.as_os_str().is_empty() || self.destination_root.as_os_str().is_empty() {
            return Err(BackupError::InvalidProfile(
                "source and destination roots must not be empty".into(),
            ));
        }
        if self.source_root == self.destination_root {
            return Err(BackupError::InvalidProfile(
                "source and destination roots must differ".into(),
            ));
        }
        if self.destination_root.starts_with(&self.source_root) {
            return Err(BackupError::InvalidProfile(
                "destination root must not be inside the source root".into(),
            ));
        }
        if self.source_root.starts_with(&self.destination_root) {
            return Err(BackupError::InvalidProfile(
                "source root must not be inside the destination root".into(),
            ));
        }
        Ok(())
    }
}

/// Scheduling constraints for a profile. The platform adapter maps these to JobScheduler
/// `JobInfo` constraints; the engine itself never schedules or wakes up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleSpec {
    pub profile_id: String,
    /// Periodic interval in minutes; must be at least [`MIN_SCHEDULE_INTERVAL_MINUTES`].
    pub interval_minutes: u32,
    pub requires_charging: bool,
    pub requires_unmetered: bool,
    pub requires_battery_not_low: bool,
}

/// Exportable/importable backup settings (profiles and schedules). Contains paths and rules
/// only, never file contents or credentials.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupSettings {
    pub format_version: u32,
    pub profiles: Vec<BackupProfile>,
    pub schedules: Vec<ScheduleSpec>,
}

/// Validates all profiles and schedules in `settings`.
pub fn validate_settings(settings: &BackupSettings) -> Result<(), BackupError> {
    if settings.format_version != SETTINGS_FORMAT_VERSION {
        return Err(BackupError::InvalidSettings(format!(
            "unsupported settings format version {}",
            settings.format_version
        )));
    }
    let mut ids = std::collections::BTreeSet::new();
    for profile in &settings.profiles {
        profile
            .validate()
            .map_err(|err| BackupError::InvalidSettings(err.to_string()))?;
        if !ids.insert(profile.id.as_str()) {
            return Err(BackupError::InvalidSettings(format!(
                "duplicate profile id '{}'",
                profile.id
            )));
        }
    }
    let mut scheduled = std::collections::BTreeSet::new();
    for schedule in &settings.schedules {
        if !ids.contains(schedule.profile_id.as_str()) {
            return Err(BackupError::InvalidSettings(format!(
                "schedule references unknown profile '{}'",
                schedule.profile_id
            )));
        }
        if schedule.interval_minutes < MIN_SCHEDULE_INTERVAL_MINUTES {
            return Err(BackupError::InvalidSettings(format!(
                "schedule interval {} minutes is below the {} minute minimum",
                schedule.interval_minutes, MIN_SCHEDULE_INTERVAL_MINUTES
            )));
        }
        if !scheduled.insert(schedule.profile_id.as_str()) {
            return Err(BackupError::InvalidSettings(format!(
                "profile '{}' has more than one schedule",
                schedule.profile_id
            )));
        }
    }
    Ok(())
}

/// Serializes settings after validation (pretty JSON, deterministic field order).
pub fn export_settings(settings: &BackupSettings) -> Result<String, BackupError> {
    validate_settings(settings)?;
    Ok(serde_json::to_string_pretty(settings)?)
}

/// Parses and validates settings exported by [`export_settings`].
pub fn import_settings(json: &str) -> Result<BackupSettings, BackupError> {
    let settings: BackupSettings = serde_json::from_str(json).map_err(|err| {
        BackupError::InvalidSettings(format!("cannot parse settings JSON: {err}"))
    })?;
    validate_settings(&settings)?;
    Ok(settings)
}

/// Plain data handed to the platform scheduler. No Android types cross this boundary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledJob {
    pub job_id: String,
    pub profile_id: String,
    pub interval_minutes: u32,
    pub requires_charging: bool,
    pub requires_unmetered: bool,
    pub requires_battery_not_low: bool,
}

/// Scheduler hook implemented by the Android platform layer (for example a small Java/JNI
/// adapter around `JobScheduler`). Implementations must be idempotent per `job_id`.
pub trait JobScheduler: Send + Sync {
    /// Creates or replaces the periodic job.
    fn schedule(&self, job: &ScheduledJob) -> Result<(), String>;
    /// Cancels the job with `job_id`; cancelling a missing job must succeed.
    fn cancel(&self, job_id: &str) -> Result<(), String>;
    /// Returns the currently registered jobs known to the scheduler.
    fn list_scheduled(&self) -> Result<Vec<ScheduledJob>, String>;
}

/// Deterministic job id for a profile.
pub fn job_id_for_profile(profile_id: &str) -> String {
    format!("rfa-backup-{profile_id}")
}

/// Builds the plain scheduler job description for a schedule spec.
pub fn scheduled_job_for(spec: &ScheduleSpec) -> ScheduledJob {
    ScheduledJob {
        job_id: job_id_for_profile(&spec.profile_id),
        profile_id: spec.profile_id.clone(),
        interval_minutes: spec.interval_minutes,
        requires_charging: spec.requires_charging,
        requires_unmetered: spec.requires_unmetered,
        requires_battery_not_low: spec.requires_battery_not_low,
    }
}

/// Pushes every validated schedule in `settings` to the injected scheduler.
///
/// This is the only place that talks to the scheduler hook; callers invoke it when the user
/// saves schedule settings, never on a timer inside this crate.
pub fn apply_schedules(
    scheduler: &dyn JobScheduler,
    settings: &BackupSettings,
) -> Result<Vec<ScheduledJob>, BackupError> {
    validate_settings(settings)?;
    let mut applied = Vec::with_capacity(settings.schedules.len());
    for spec in &settings.schedules {
        let job = scheduled_job_for(spec);
        scheduler.schedule(&job).map_err(|message| {
            BackupError::Scheduler(format!("schedule '{}': {message}", job.job_id))
        })?;
        applied.push(job);
    }
    Ok(applied)
}

/// Cancels the scheduled job for `profile_id`.
pub fn cancel_schedule(scheduler: &dyn JobScheduler, profile_id: &str) -> Result<(), BackupError> {
    validate_profile_id(profile_id).map_err(|err| BackupError::InvalidSettings(err.to_string()))?;
    let job_id = job_id_for_profile(profile_id);
    scheduler
        .cancel(&job_id)
        .map_err(|message| BackupError::Scheduler(format!("cancel '{job_id}': {message}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn profile(id: &str) -> BackupProfile {
        BackupProfile {
            id: id.to_string(),
            name: "Photos".into(),
            source_root: PathBuf::from("/storage/emulated/0/DCIM"),
            destination_root: PathBuf::from("/storage/emulated/0/Backups/DCIM"),
            include: vec!["*.jpg".into()],
            exclude: vec!["*.tmp".into()],
            mode: SyncMode::OneWay,
            kind: BackupKind::Incremental,
        }
    }

    #[test]
    fn settings_export_import_round_trip() {
        let settings = BackupSettings {
            format_version: SETTINGS_FORMAT_VERSION,
            profiles: vec![profile("photos")],
            schedules: vec![ScheduleSpec {
                profile_id: "photos".into(),
                interval_minutes: 60,
                requires_charging: true,
                requires_unmetered: true,
                requires_battery_not_low: true,
            }],
        };
        let json = export_settings(&settings).expect("export");
        let parsed = import_settings(&json).expect("import");
        assert_eq!(parsed, settings);
    }

    #[test]
    fn settings_validation_rejects_bad_input() {
        let mut s = BackupSettings {
            format_version: 2,
            profiles: vec![profile("photos")],
            schedules: vec![],
        };
        assert!(matches!(
            export_settings(&s),
            Err(BackupError::InvalidSettings(_))
        ));
        assert!(matches!(
            import_settings("{\"format_version\": 99}"),
            Err(_)
        ));
        s.format_version = SETTINGS_FORMAT_VERSION;
        s.schedules = vec![ScheduleSpec {
            profile_id: "photos".into(),
            interval_minutes: 5,
            requires_charging: false,
            requires_unmetered: false,
            requires_battery_not_low: false,
        }];
        assert!(matches!(
            validate_settings(&s),
            Err(BackupError::InvalidSettings(_))
        ));

        let mut dup = s.clone();
        dup.schedules[0].interval_minutes = 30;
        dup.profiles.push(profile("photos"));
        assert!(matches!(
            validate_settings(&dup),
            Err(BackupError::InvalidSettings(_))
        ));

        let mut unknown = s;
        unknown.schedules[0].interval_minutes = 30;
        unknown.schedules[0].profile_id = "missing".into();
        assert!(matches!(
            validate_settings(&unknown),
            Err(BackupError::InvalidSettings(_))
        ));

        assert!(import_settings("not json").is_err());
    }

    #[test]
    fn profile_validation_rejects_overlapping_roots_and_bad_ids() {
        let mut p = profile("photos");
        assert!(p.validate().is_ok());

        p.destination_root = PathBuf::from("/storage/emulated/0/DCIM/Backups");
        assert!(matches!(p.validate(), Err(BackupError::InvalidProfile(_))));

        let mut p = profile("photos");
        p.source_root = p.destination_root.clone();
        assert!(matches!(p.validate(), Err(BackupError::InvalidProfile(_))));

        let mut p = profile("bad id/with spaces");
        assert!(matches!(p.validate(), Err(BackupError::InvalidProfile(_))));
        p.id = "ok_id-1".into();
        p.name = "  ".into();
        assert!(matches!(p.validate(), Err(BackupError::InvalidProfile(_))));
    }

    #[derive(Default)]
    struct FakeScheduler {
        jobs: Mutex<Vec<ScheduledJob>>,
    }

    impl JobScheduler for FakeScheduler {
        fn schedule(&self, job: &ScheduledJob) -> Result<(), String> {
            let mut jobs = self.jobs.lock().map_err(|_| "poisoned".to_string())?;
            jobs.retain(|existing| existing.job_id != job.job_id);
            jobs.push(job.clone());
            Ok(())
        }
        fn cancel(&self, job_id: &str) -> Result<(), String> {
            let mut jobs = self.jobs.lock().map_err(|_| "poisoned".to_string())?;
            jobs.retain(|existing| existing.job_id != job_id);
            Ok(())
        }
        fn list_scheduled(&self) -> Result<Vec<ScheduledJob>, String> {
            let jobs = self.jobs.lock().map_err(|_| "poisoned".to_string())?;
            Ok(jobs.clone())
        }
    }

    #[test]
    fn schedules_are_handed_to_scheduler_hook_and_cancelled() {
        let scheduler = FakeScheduler::default();
        let settings = BackupSettings {
            format_version: SETTINGS_FORMAT_VERSION,
            profiles: vec![profile("photos")],
            schedules: vec![ScheduleSpec {
                profile_id: "photos".into(),
                interval_minutes: 15,
                requires_charging: true,
                requires_unmetered: true,
                requires_battery_not_low: false,
            }],
        };
        let jobs = apply_schedules(&scheduler, &settings).expect("apply schedules");
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].job_id, "rfa-backup-photos");
        let listed = scheduler.list_scheduled().expect("list");
        assert_eq!(listed, jobs);
        cancel_schedule(&scheduler, "photos").expect("cancel");
        assert!(scheduler.list_scheduled().expect("list").is_empty());
        // Cancelling again is idempotent.
        cancel_schedule(&scheduler, "photos").expect("cancel again");
    }
}
