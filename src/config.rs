use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use teloxide::types::{ChatId, Recipient};

/// Runtime configuration, read from environment variables.
///
/// Values can also be placed in a `.env` file in the working directory; real
/// environment variables take precedence over the file.
#[derive(Clone, Debug)]
pub struct Config {
    pub bot_token: String,
    /// Target channel: `@username` for public channels or a numeric `-100…` ID.
    pub channel: Recipient,
    pub admin_ids: HashSet<i64>,
    pub data_file: PathBuf,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let dotenv = read_dotenv(".env");
        let get = |key: &str| -> Option<String> {
            std::env::var(key)
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| dotenv.get(key).cloned().filter(|v| !v.trim().is_empty()))
        };

        let bot_token = get("BOT_TOKEN")
            .context("BOT_TOKEN is not set. Put the token from @BotFather into the environment or .env")?
            .trim()
            .to_string();

        let channel_raw = get("CHANNEL_ID")
            .context("CHANNEL_ID is not set. Use @channelusername or a numeric channel ID")?;
        let channel = parse_channel(&channel_raw)?;

        // ADMIN_IDS may be empty on the first run: start the bot, send /id to it,
        // then put your numeric user ID here and restart.
        let mut admin_ids = HashSet::new();
        if let Some(admins_raw) = get("ADMIN_IDS") {
            for part in admins_raw.split(',') {
                let part = part.trim();
                if part.is_empty() {
                    continue;
                }
                let id: i64 = part
                    .parse()
                    .with_context(|| format!("ADMIN_IDS contains an invalid user ID: {part:?}"))?;
                if id <= 0 {
                    bail!("ADMIN_IDS must contain positive numeric user IDs, got {id}");
                }
                admin_ids.insert(id);
            }
        }

        let data_file = PathBuf::from(
            get("DATA_FILE").unwrap_or_else(|| "data/submissions.json".to_string()),
        );

        Ok(Self { bot_token, channel, admin_ids, data_file })
    }

    pub fn is_admin(&self, user_id: i64) -> bool {
        self.admin_ids.contains(&user_id)
    }

    /// Public link to the channel, when it has a public username.
    pub fn channel_link(&self) -> Option<String> {
        match &self.channel {
            Recipient::ChannelUsername(name) => {
                Some(format!("https://t.me/{}", name.trim_start_matches('@')))
            }
            Recipient::Id(_) => None,
        }
    }
}

/// Accepts `@name`, `name`, `t.me/name`, `https://t.me/name` or a numeric ID.
pub fn parse_channel(raw: &str) -> Result<Recipient> {
    let raw = raw.trim();
    if raw.is_empty() {
        bail!("CHANNEL_ID is empty");
    }

    if let Ok(id) = raw.parse::<i64>() {
        if id == 0 {
            bail!("CHANNEL_ID {id} is not a valid channel ID");
        }
        return Ok(Recipient::Id(ChatId(id)));
    }

    let name = raw
        .strip_prefix("https://t.me/")
        .or_else(|| raw.strip_prefix("http://t.me/"))
        .or_else(|| raw.strip_prefix("t.me/"))
        .unwrap_or(raw)
        .trim_end_matches('/');
    let name = name.strip_prefix('@').unwrap_or(name);

    if name.is_empty()
        || name.contains('/')
        || name.starts_with("joinchat")
        || name.starts_with('+')
    {
        bail!(
            "CHANNEL_ID {raw:?} is not supported. Use @channelusername (public channel) or a numeric ID like -1001234567890 (private channel)."
        );
    }
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("CHANNEL_ID {raw:?} is not a valid public channel username or numeric ID.");
    }
    Ok(Recipient::ChannelUsername(format!("@{name}")))
}

/// Minimal `.env` reader: `KEY=VALUE` lines, optional `export ` prefix and quotes.
fn read_dotenv(path: &str) -> HashMap<String, String> {
    let mut vars = HashMap::new();
    let Ok(content) = std::fs::read_to_string(path) else {
        return vars;
    };
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let mut value = value.trim();
        if value.len() >= 2
            && ((value.starts_with('"') && value.ends_with('"'))
                || (value.starts_with('\'') && value.ends_with('\'')))
        {
            value = &value[1..value.len() - 1];
        }
        vars.insert(key.to_string(), value.to_string());
    }
    vars
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_channel_variants() {
        for raw in ["@my_channel", "my_channel", "https://t.me/my_channel", "t.me/my_channel/"] {
            match parse_channel(raw).unwrap() {
                Recipient::ChannelUsername(name) => assert_eq!(name, "@my_channel"),
                other => panic!("unexpected recipient: {other:?}"),
            }
        }
        match parse_channel("-1001234567890").unwrap() {
            Recipient::Id(id) => assert_eq!(id.0, -1001234567890),
            other => panic!("unexpected recipient: {other:?}"),
        }
        assert!(parse_channel("https://t.me/+invitehash").is_err());
        assert!(parse_channel("").is_err());
    }
}
