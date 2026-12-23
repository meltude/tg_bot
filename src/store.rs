use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pending,
    Approved,
    Rejected,
}

/// A control message (with Approve/Reject buttons) sent to an admin.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AdminMessage {
    pub chat_id: i64,
    pub message_id: i32,
}

/// A post suggestion submitted by a user.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Submission {
    pub id: u64,
    pub user_id: i64,
    #[serde(default)]
    pub username: Option<String>,
    pub display_name: String,
    /// Language the submitter used; used for the credit line and notifications.
    #[serde(default)]
    pub lang: Lang,
    /// Submitted anonymously: published without a credit line and shown to
    /// admins without the author's name/username/user ID. `user_id` is still
    /// kept internally (pending limit, `/my`, decision notification).
    #[serde(default)]
    pub anonymous: bool,
    /// Post text, or the caption when `photos` is non-empty.
    pub text: String,
    /// Telegram file IDs of attached photos.
    #[serde(default)]
    pub photos: Vec<String>,
    pub status: Status,
    pub created_at: i64,
    /// Admin control messages so every admin's message can be updated after a decision.
    #[serde(default)]
    pub admin_messages: Vec<AdminMessage>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoreData {
    #[serde(default)]
    next_id: u64,
    #[serde(default)]
    submissions: Vec<Submission>,
    /// Explicit language chosen with `/language`.
    #[serde(default)]
    lang_choices: HashMap<i64, Lang>,
    /// Last language seen from Telegram, so the bot can localize messages that
    /// are sent without an incoming update from that user (review DMs, etc.).
    #[serde(default)]
    lang_cache: HashMap<i64, Lang>,
}

/// Tiny JSON-file backed store. All access goes through a `Mutex<Store>`.
pub struct Store {
    path: PathBuf,
    data: StoreData,
}

impl Store {
    pub fn load(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let data = if path.exists() {
            let content = fs::read_to_string(&path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            if content.trim().is_empty() {
                StoreData::default()
            } else {
                serde_json::from_str::<StoreData>(&content)
                    .with_context(|| format!("failed to parse {}", path.display()))?
            }
        } else {
            StoreData::default()
        };

        let mut store = Self { path, data };
        // Keep IDs unique even if the counter was lost or edited by hand.
        let max_id = store.data.submissions.iter().map(|s| s.id).max().unwrap_or(0);
        if store.data.next_id < max_id {
            store.data.next_id = max_id;
        }
        Ok(store)
    }

    pub fn len(&self) -> usize {
        self.data.submissions.len()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("failed to create {}", parent.display()))?;
            }
        }
        let json = serde_json::to_string_pretty(&self.data)?;
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        fs::write(&tmp, json).with_context(|| format!("failed to write {}", tmp.display()))?;
        fs::rename(&tmp, &self.path)
            .with_context(|| format!("failed to replace {}", self.path.display()))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_submission(
        &mut self,
        user_id: i64,
        username: Option<String>,
        display_name: String,
        lang: Lang,
        anonymous: bool,
        text: String,
        photos: Vec<String>,
    ) -> Result<Submission> {
        // Anonymous submissions don't retain identifying fields at all.
        let (username, display_name) = if anonymous {
            (None, String::new())
        } else {
            (username, display_name)
        };
        self.data.next_id += 1;
        let submission = Submission {
            id: self.data.next_id,
            user_id,
            username,
            display_name,
            lang,
            anonymous,
            text,
            photos,
            status: Status::Pending,
            created_at: now_unix(),
            admin_messages: Vec::new(),
        };
        self.data.submissions.push(submission.clone());
        if let Err(err) = self.save() {
            // Roll back the in-memory change so the store stays consistent with disk.
            self.data.submissions.pop();
            self.data.next_id -= 1;
            return Err(err);
        }
        Ok(submission)
    }

    pub fn get(&self, id: u64) -> Option<&Submission> {
        self.data.submissions.iter().find(|s| s.id == id)
    }

    /// Moves a pending submission to `to`. Returns the updated submission only
    /// if it was pending; returns `None` when missing or already resolved.
    pub fn resolve(&mut self, id: u64, to: Status) -> Result<Option<Submission>> {
        debug_assert!(to != Status::Pending);
        let Some(submission) = self.data.submissions.iter_mut().find(|s| s.id == id) else {
            return Ok(None);
        };
        if submission.status != Status::Pending {
            return Ok(None);
        }
        let previous = submission.status;
        submission.status = to;
        let updated = submission.clone();
        if let Err(err) = self.save() {
            if let Some(submission) = self.data.submissions.iter_mut().find(|s| s.id == id) {
                submission.status = previous;
            }
            return Err(err);
        }
        Ok(Some(updated))
    }

    /// Puts an approved submission back to pending after publishing failed.
    pub fn revert_to_pending(&mut self, id: u64) -> Result<()> {
        let Some(submission) = self.data.submissions.iter_mut().find(|s| s.id == id) else {
            bail!("submission #{id} not found");
        };
        if submission.status != Status::Approved {
            return Ok(());
        }
        submission.status = Status::Pending;
        self.save()
    }

    /// Deletes a submission (used to roll back when no admin could be reached).
    pub fn remove(&mut self, id: u64) -> Result<()> {
        let before = self.data.submissions.len();
        self.data.submissions.retain(|s| s.id != id);
        if self.data.submissions.len() == before {
            return Ok(());
        }
        if let Err(err) = self.save() {
            // The in-memory state is still valid; report the persistence failure.
            log::error!("Failed to persist removal of submission #{id}: {err:#}");
            return Err(err);
        }
        Ok(())
    }

    pub fn add_admin_message(&mut self, id: u64, chat_id: i64, message_id: i32) -> Result<()> {
        let Some(submission) = self.data.submissions.iter_mut().find(|s| s.id == id) else {
            bail!("submission #{id} not found");
        };
        submission.admin_messages.push(AdminMessage { chat_id, message_id });
        self.save()
    }

    /// Effective UI language for a user given their Telegram `language_code`.
    /// An explicit `/language` choice wins over auto-detection.
    pub fn lang_for(&self, user_id: i64, telegram_code: Option<&str>) -> Lang {
        self.data
            .lang_choices
            .get(&user_id)
            .copied()
            .unwrap_or_else(|| Lang::from_code(telegram_code))
    }

    /// Remembers the detected Telegram language for later messages to this user.
    /// Does nothing for users who have already chosen a language explicitly.
    pub fn remember_lang(&mut self, user_id: i64, telegram_code: Option<&str>) -> Result<()> {
        if self.data.lang_choices.contains_key(&user_id) {
            return Ok(());
        }
        let detected = Lang::from_code(telegram_code);
        if self.data.lang_cache.get(&user_id) == Some(&detected) {
            return Ok(());
        }
        self.data.lang_cache.insert(user_id, detected);
        self.save()
    }

    /// Stores an explicit `/language` choice.
    pub fn set_lang_choice(&mut self, user_id: i64, lang: Lang) -> Result<()> {
        self.data.lang_choices.insert(user_id, lang);
        self.data.lang_cache.insert(user_id, lang);
        let result = self.save();
        if result.is_err() {
            // Keep memory and disk consistent on failure.
            self.data.lang_choices.remove(&user_id);
        }
        result
    }

    /// Whether the user has explicitly chosen a language (via the first-`/start`
    /// prompt or `/language`). Auto-detected languages in `lang_cache` don't count.
    pub fn has_lang_choice(&self, user_id: i64) -> bool {
        self.data.lang_choices.contains_key(&user_id)
    }

    /// Language for messages sent without an incoming update (admin review DMs).
    pub fn preferred_lang(&self, user_id: i64) -> Lang {
        self.data
            .lang_choices
            .get(&user_id)
            .or_else(|| self.data.lang_cache.get(&user_id))
            .copied()
            .unwrap_or_default()
    }

    pub fn pending_count_for_user(&self, user_id: i64) -> usize {
        self.data
            .submissions
            .iter()
            .filter(|s| s.user_id == user_id && s.status == Status::Pending)
            .count()
    }

    /// Newest submissions by a user first.
    pub fn recent_for_user(&self, user_id: i64, limit: usize) -> Vec<Submission> {
        let mut items: Vec<Submission> = self
            .data
            .submissions
            .iter()
            .filter(|s| s.user_id == user_id)
            .cloned()
            .collect();
        items.sort_by(|a, b| b.id.cmp(&a.id));
        items.truncate(limit);
        items
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("olxbuds-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join("submissions.json")
    }

    #[test]
    fn create_resolve_and_reload() {
        let path = temp_path("resolve");
        let mut store = Store::load(&path).unwrap();
        let sub = store
            .create_submission(
                1,
                Some("alice".into()),
                "Alice".into(),
                Lang::En,
                false,
                "hello".into(),
                vec![],
            )
            .unwrap();
        assert_eq!(sub.id, 1);
        assert_eq!(sub.lang, Lang::En);
        assert!(!sub.anonymous);
        assert_eq!(sub.username.as_deref(), Some("alice"));
        assert_eq!(store.pending_count_for_user(1), 1);

        let approved = store.resolve(1, Status::Approved).unwrap().unwrap();
        assert_eq!(approved.status, Status::Approved);
        // Resolving twice does nothing.
        assert!(store.resolve(1, Status::Rejected).unwrap().is_none());

        let reloaded = Store::load(&path).unwrap();
        assert_eq!(reloaded.get(1).unwrap().status, Status::Approved);
        assert_eq!(reloaded.len(), 1);

        // Reverting works only for approved submissions.
        let mut store = reloaded;
        store.revert_to_pending(1).unwrap();
        assert_eq!(store.get(1).unwrap().status, Status::Pending);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn ids_keep_increasing_after_removal() {
        let path = temp_path("ids");
        let mut store = Store::load(&path).unwrap();
        store
            .create_submission(1, None, "A".into(), Lang::Ru, false, "one".into(), vec![])
            .unwrap();
        store.remove(1).unwrap();
        let second = store
            .create_submission(1, None, "A".into(), Lang::Ru, false, "two".into(), vec![])
            .unwrap();
        assert_eq!(second.id, 2);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn anonymous_submission_drops_identity_and_persists() {
        let path = temp_path("anon");
        let mut store = Store::load(&path).unwrap();
        let sub = store
            .create_submission(
                7,
                Some("alice".into()),
                "Alice".into(),
                Lang::En,
                true,
                "secret".into(),
                vec![],
            )
            .unwrap();
        assert!(sub.anonymous);
        assert_eq!(sub.username, None);
        assert_eq!(sub.display_name, "");
        assert_eq!(sub.user_id, 7);

        let reloaded = Store::load(&path).unwrap();
        let saved = reloaded.get(sub.id).unwrap();
        assert!(saved.anonymous);
        assert_eq!(saved.username, None);
        assert_eq!(saved.display_name, "");

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn old_data_without_anonymous_field_loads() {
        // Submissions saved before the anonymous flag existed have no such field.
        let path = temp_path("legacy");
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(
            &path,
            r#"{"next_id":1,"submissions":[{"id":1,"user_id":1,"username":"bob","display_name":"Bob","lang":"en","text":"hi","status":"pending","created_at":0}]}"#,
        )
        .unwrap();
        let store = Store::load(&path).unwrap();
        assert!(!store.get(1).unwrap().anonymous);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn language_detection_cache_and_override() {
        let path = temp_path("langs");
        let mut store = Store::load(&path).unwrap();
        assert_eq!(store.lang_for(10, Some("ru")), Lang::Ru);
        assert_eq!(store.lang_for(10, Some("en")), Lang::En);
        assert_eq!(store.preferred_lang(10), Lang::En);
        assert!(!store.has_lang_choice(10));

        // Detected language is cached for later messages without an update,
        // but caching it is not an explicit choice (first /start still prompts).
        store.remember_lang(10, Some("ru")).unwrap();
        assert_eq!(store.preferred_lang(10), Lang::Ru);
        assert!(!store.has_lang_choice(10));
        // Re-detecting a different Telegram language updates the cache.
        store.remember_lang(10, Some("en-US")).unwrap();
        assert_eq!(store.preferred_lang(10), Lang::En);

        // Explicit choice wins over Telegram's language code and persists.
        store.set_lang_choice(10, Lang::Ru).unwrap();
        assert!(store.has_lang_choice(10));
        assert_eq!(store.lang_for(10, Some("en")), Lang::Ru);
        store.remember_lang(10, Some("en")).unwrap();
        assert_eq!(store.preferred_lang(10), Lang::Ru);

        let reloaded = Store::load(&path).unwrap();
        assert_eq!(reloaded.lang_for(10, Some("en")), Lang::Ru);
        assert_eq!(reloaded.preferred_lang(99), Lang::En);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
