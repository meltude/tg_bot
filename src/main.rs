mod bot;
mod config;
mod i18n;
mod post;
mod store;

use std::sync::Arc;

use anyhow::{Context, Result};
use teloxide::prelude::*;

use crate::bot::AppState;
use crate::config::Config;
use crate::store::Store;

#[tokio::main]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let config = Config::from_env().context("Configuration error")?;
    let store = Store::load(&config.data_file)
        .with_context(|| format!("Failed to load data file {}", config.data_file.display()))?;
    log::info!(
        "Loaded {} saved submission(s) from {}",
        store.len(),
        store.path().display()
    );

    let bot = Bot::new(config.bot_token.clone());
    let me = bot
        .get_me()
        .await
        .context("Failed to connect to Telegram — check BOT_TOKEN")?;
    log::info!("Bot started as @{}", me.username());
    log::info!("Publishing to channel: {}", config.channel);
    match bot.get_chat(config.channel.clone()).await {
        Ok(chat) => {
            log::info!(
                "Channel found: {} ({})",
                chat.title().unwrap_or("unnamed"),
                chat.id
            );
            if !chat.is_channel() {
                log::warn!(
                    "{} does not look like a channel. Posts are meant to be published to a channel where the bot is an admin.",
                    config.channel
                );
            }
        }
        Err(err) => log::warn!(
            "Could not access channel {}: {err}. Make sure the bot is an admin in the channel with permission to post messages and that CHANNEL_ID is correct.",
            config.channel
        ),
    }
    if config.admin_ids.is_empty() {
        log::warn!(
            "ADMIN_IDS is empty: nobody can approve posts yet. Send /id to the bot, put your numeric user ID into ADMIN_IDS and restart."
        );
    } else {
        log::info!("Admins: {:?}", config.admin_ids);
    }

    let state = Arc::new(AppState::new(config, store));
    bot::run(bot, state).await
}
