use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use teloxide::prelude::*;
use teloxide::types::{
    BotCommand, CallbackQuery, ChatId, InlineKeyboardButton, InlineKeyboardMarkup, MessageId,
    ParseMode, Recipient,
};

use crate::config::Config;
use crate::i18n::{self, Lang};
use crate::post::{Author, escape_html, final_length, limit_for, send_post};
use crate::store::{Status, Store, Submission};

/// How long to wait for more photos of the same album before building a preview.
const ALBUM_DEBOUNCE: Duration = Duration::from_millis(1500);
/// Slightly less than the debounce so the final photo's task always wins.
const ALBUM_SETTLE: Duration = Duration::from_millis(1400);
/// Maximum number of pending suggestions one user may have at the same time.
const MAX_PENDING_PER_USER: usize = 5;
/// How many recent suggestions `/my` shows.
const RECENT_LIMIT: usize = 5;

/// A preview waiting for the user to press "Submit for review" or "Cancel".
pub struct Draft {
    pub user_id: i64,
    pub author: Author,
    pub text: String,
    pub photos: Vec<String>,
    /// (chat_id, message_id) of the message with the Submit / Cancel buttons.
    pub controls: Option<(i64, i32)>,
}

/// Photos of an album collected while Telegram is still sending its parts.
pub struct AlbumBuffer {
    pub author: Author,
    pub lang: Lang,
    pub text: String,
    pub photos: Vec<String>,
    pub last_update: Instant,
}

pub struct AppState {
    pub config: Config,
    pub store: Mutex<Store>,
    pub drafts: Mutex<HashMap<u64, Draft>>,
    pub albums: Mutex<HashMap<(i64, String), AlbumBuffer>>,
    next_draft_id: AtomicU64,
}

impl AppState {
    pub fn new(config: Config, store: Store) -> Self {
        Self {
            config,
            store: Mutex::new(store),
            drafts: Mutex::new(HashMap::new()),
            albums: Mutex::new(HashMap::new()),
            next_draft_id: AtomicU64::new(1),
        }
    }

    fn next_draft_id(&self) -> u64 {
        self.next_draft_id.fetch_add(1, Ordering::Relaxed)
    }
}

/// Registers the command menus (English default, Russian for `ru` clients) and
/// runs the update dispatcher until Ctrl+C.
pub async fn run(bot: Bot, state: Arc<AppState>) -> Result<()> {
    let en_commands: Vec<BotCommand> = i18n::commands(Lang::En)
        .into_iter()
        .map(|(command, description)| BotCommand::new(command, description))
        .collect();
    if let Err(err) = bot.set_my_commands(en_commands).await {
        log::warn!("Could not set the English command menu: {err}");
    }
    let ru_commands: Vec<BotCommand> = i18n::commands(Lang::Ru)
        .into_iter()
        .map(|(command, description)| BotCommand::new(command, description))
        .collect();
    if let Err(err) = bot.set_my_commands(ru_commands).language_code("ru").await {
        log::warn!("Could not set the Russian command menu: {err}");
    }

    let handler = dptree::entry()
        .branch(Update::filter_message().endpoint(handle_message))
        .branch(Update::filter_callback_query().endpoint(handle_callback));

    Dispatcher::builder(bot, handler)
        .dependencies(dptree::deps![state])
        .enable_ctrlc_handler()
        .build()
        .dispatch()
        .await;
    Ok(())
}

/// Resolves the user's UI language and remembers the detected Telegram language
/// so later notifications (which have no incoming update) can be localized.
fn resolve_lang(state: &AppState, user_id: i64, telegram_code: Option<&str>) -> Lang {
    let mut store = state.store.lock().expect("store lock poisoned");
    if let Err(err) = store.remember_lang(user_id, telegram_code) {
        log::warn!("Could not persist language for user {user_id}: {err:#}");
    }
    store.lang_for(user_id, telegram_code)
}

/// Language for a user when we have no incoming update from them.
fn stored_lang(state: &AppState, user_id: i64) -> Lang {
    let store = state.store.lock().expect("store lock poisoned");
    store.preferred_lang(user_id)
}

/// Whether the user has explicitly picked a language yet (as opposed to the
/// auto-detected one). First-time users are asked on `/start`.
fn has_lang_choice(state: &AppState, user_id: i64) -> bool {
    let store = state.store.lock().expect("store lock poisoned");
    store.has_lang_choice(user_id)
}

/// Inline buttons for choosing English or Russian. Button labels are the
/// language names in their own language, so they work before any choice.
fn language_keyboard() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![vec![
        InlineKeyboardButton::callback(i18n::btn_english(), "lang:en"),
        InlineKeyboardButton::callback(i18n::btn_russian(), "lang:ru"),
    ]])
}

/// Asks the user to pick a preferred language (used on first `/start`).
async fn send_language_prompt(bot: &Bot, chat: Recipient) -> Result<()> {
    bot.send_message(chat, i18n::language_prompt())
        .reply_markup(language_keyboard())
        .await?;
    Ok(())
}

async fn send_welcome(
    bot: &Bot,
    state: &AppState,
    author: &Author,
    lang: Lang,
    chat: Recipient,
) -> Result<()> {
    let name = escape_html(&author.display_name);
    let channel = escape_html(&channel_label(&state.config, lang));
    bot.send_message(chat, i18n::welcome(lang, &name, &channel))
        .parse_mode(ParseMode::Html)
        .await?;
    Ok(())
}

/// Channel name for a chat message. Public channels show their @username; for
/// private channels the fallback fits phrases like "in {channel}" / "в {channel}".
fn channel_label(config: &Config, lang: Lang) -> String {
    match &config.channel {
        Recipient::ChannelUsername(name) => name.clone(),
        Recipient::Id(_) => match lang {
            Lang::En => "the channel".to_string(),
            Lang::Ru => "вашем канале".to_string(),
        },
    }
}

async fn handle_message(bot: Bot, msg: Message, state: Arc<AppState>) -> Result<()> {
    // The bot works in private chats (DMs) only.
    if !msg.chat.is_private() {
        return Ok(());
    }
    let Some(user) = msg.from.as_ref() else {
        return Ok(());
    };
    if user.is_bot {
        return Ok(());
    }
    let user_id = user.id.0 as i64;
    let lang = resolve_lang(&state, user_id, user.language_code.as_deref());
    let author = Author {
        user_id,
        username: user.username.clone(),
        display_name: user.full_name(),
    };
    let chat = Recipient::Id(msg.chat.id);

    if let Some(text) = msg.text() {
        if text.starts_with('/') {
            return handle_command(&bot, &state, &author, lang, chat, text).await;
        }
    }

    // Multi-photo album: buffer the photos and build the preview once the album is complete.
    if let (Some(group_id), Some(photo)) = (msg.media_group_id(), largest_photo(&msg)) {
        let caption = msg.caption().unwrap_or("").to_string();
        buffer_album(
            &bot,
            &state,
            msg.chat.id.0,
            group_id.0.clone(),
            author,
            lang,
            photo,
            caption,
        );
        return Ok(());
    }

    // Single photo with a caption.
    if let Some(photo) = largest_photo(&msg) {
        let caption = msg.caption().unwrap_or("");
        if caption.trim().is_empty() {
            bot.send_message(chat, i18n::photo_needs_caption(lang))
                .parse_mode(ParseMode::Html)
                .await?;
            return Ok(());
        }
        create_draft_preview(&bot, &state, author, lang, caption.to_string(), vec![photo])
            .await?;
        return Ok(());
    }

    // Plain text post.
    if let Some(text) = msg.text() {
        create_draft_preview(&bot, &state, author, lang, text.to_string(), Vec::new()).await?;
        return Ok(());
    }

    // Anything else (video, document, sticker, voice, ...).
    bot.send_message(chat, i18n::unsupported_media(lang))
        .parse_mode(ParseMode::Html)
        .await?;
    Ok(())
}

async fn handle_command(
    bot: &Bot,
    state: &Arc<AppState>,
    author: &Author,
    lang: Lang,
    chat: Recipient,
    text: &str,
) -> Result<()> {
    let Some(command) = parse_command(text) else {
        return Ok(());
    };
    match command.as_str() {
        "start" | "help" => {
            if has_lang_choice(state, author.user_id) {
                send_welcome(bot, state, author, lang, chat).await?;
            } else {
                // First time: ask for the preferred language before the welcome.
                // Once they tap a button, the welcome follows in that language.
                send_language_prompt(bot, chat).await?;
            }
        }
        "id" => {
            bot.send_message(chat, i18n::user_id_info(lang, author.user_id))
                .parse_mode(ParseMode::Html)
                .await?;
        }
        "language" => handle_language_command(bot, state, author, lang, chat, text).await?,
        "cancel" => cancel_drafts(bot, state, author, lang).await?,
        "my" => show_my(bot, state, author, lang, chat).await?,
        _ => {
            bot.send_message(chat, i18n::unknown_command(lang)).await?;
        }
    }
    Ok(())
}

/// `/language` shows the current language; `/language ru|en` stores a choice.
async fn handle_language_command(
    bot: &Bot,
    state: &Arc<AppState>,
    author: &Author,
    lang: Lang,
    chat: Recipient,
    text: &str,
) -> Result<()> {
    let argument = text.trim().split_whitespace().nth(1);
    let Some(argument) = argument else {
        bot.send_message(chat, i18n::language_usage(lang))
            .parse_mode(ParseMode::Html)
            .reply_markup(language_keyboard())
            .await?;
        return Ok(());
    };
    let Some(new_lang) = Lang::parse(argument) else {
        bot.send_message(chat, i18n::language_invalid(lang)).await?;
        return Ok(());
    };
    let saved = {
        let mut store = state.store.lock().expect("store lock poisoned");
        store.set_lang_choice(author.user_id, new_lang)
    };
    match saved {
        Ok(()) => {
            bot.send_message(chat, i18n::language_changed(new_lang)).await?;
        }
        Err(err) => {
            log::error!("Failed to save language for user {}: {err:#}", author.user_id);
            bot.send_message(chat, i18n::language_save_failed(lang)).await?;
        }
    }
    Ok(())
}

fn parse_command(text: &str) -> Option<String> {
    let first = text.trim().split_whitespace().next()?;
    let command = first.strip_prefix('/')?;
    // In groups Telegram sends commands as /command@botusername.
    let command = command.split('@').next().unwrap_or("");
    if command.is_empty() {
        None
    } else {
        Some(command.to_ascii_lowercase())
    }
}

fn largest_photo(msg: &Message) -> Option<String> {
    msg.photo()
        .and_then(|sizes| sizes.last())
        .map(|photo| photo.file.id.0.clone())
}

/// Sends the user a preview of the post plus Submit / Cancel buttons, or explains why it can't be submitted.
async fn create_draft_preview(
    bot: &Bot,
    state: &Arc<AppState>,
    author: Author,
    lang: Lang,
    text: String,
    photos: Vec<String>,
) -> Result<()> {
    let chat = Recipient::Id(ChatId(author.user_id));

    if text.trim().is_empty() {
        bot.send_message(chat, i18n::text_empty(lang)).await?;
        return Ok(());
    }

    let limit = limit_for(photos.len());
    // The preview is credited; an anonymous submission only drops the credit
    // line, so it is never longer than what was checked here.
    let length = final_length(&text, &author, lang, false);
    if length > limit {
        let message = i18n::too_long(lang, length, limit, !photos.is_empty(), length - limit);
        bot.send_message(chat, message).await?;
        return Ok(());
    }

    let pending = {
        let store = state.store.lock().expect("store lock poisoned");
        store.pending_count_for_user(author.user_id)
    };
    if pending >= MAX_PENDING_PER_USER {
        bot.send_message(chat, i18n::too_many_pending(lang, pending)).await?;
        return Ok(());
    }

    let draft_id = state.next_draft_id();
    let draft = Draft {
        user_id: author.user_id,
        author: author.clone(),
        text: text.clone(),
        photos: photos.clone(),
        controls: None,
    };
    state
        .drafts
        .lock()
        .expect("drafts lock poisoned")
        .insert(draft_id, draft);

    // Show the post exactly as it will look in the channel.
    if let Err(err) = send_post(bot, chat.clone(), &text, &photos, &author, lang, false).await {
        state.drafts.lock().expect("drafts lock poisoned").remove(&draft_id);
        return Err(anyhow!("failed to send the preview: {err}"));
    }

    let controls = bot
        .send_message(chat, i18n::preview_text(lang))
        .parse_mode(ParseMode::Html)
        .reply_markup(preview_keyboard(draft_id, lang))
        .await?;
    if let Some(draft) = state
        .drafts
        .lock()
        .expect("drafts lock poisoned")
        .get_mut(&draft_id)
    {
        draft.controls = Some((controls.chat.id.0, controls.id.0));
    }
    Ok(())
}

fn preview_keyboard(draft_id: u64, lang: Lang) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback(
            i18n::btn_submit(lang),
            format!("sub:{draft_id}"),
        )],
        vec![InlineKeyboardButton::callback(
            i18n::btn_submit_anonymous(lang),
            format!("anon:{draft_id}"),
        )],
        vec![InlineKeyboardButton::callback(
            i18n::btn_cancel(lang),
            format!("cancel:{draft_id}"),
        )],
    ])
}

fn review_keyboard(submission_id: u64, lang: Lang) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![vec![
        InlineKeyboardButton::callback(
            i18n::btn_approve(lang),
            format!("approve:{submission_id}"),
        ),
        InlineKeyboardButton::callback(
            i18n::btn_reject(lang),
            format!("reject:{submission_id}"),
        ),
    ]])
}

#[allow(clippy::too_many_arguments)]
fn buffer_album(
    bot: &Bot,
    state: &Arc<AppState>,
    chat_id: i64,
    group_id: String,
    author: Author,
    lang: Lang,
    photo: String,
    caption: String,
) {
    let key = (chat_id, group_id);
    {
        let mut albums = state.albums.lock().expect("albums lock poisoned");
        let buffer = albums.entry(key.clone()).or_insert_with(|| AlbumBuffer {
            author: author.clone(),
            lang,
            text: String::new(),
            photos: Vec::new(),
            last_update: Instant::now(),
        });
        // Telegram sends the caption only with the first item; keep the first non-empty one.
        if buffer.text.trim().is_empty() && !caption.trim().is_empty() {
            buffer.text = caption;
        }
        buffer.photos.push(photo);
        buffer.last_update = Instant::now();
    }

    // Every part of the album spawns a task; only the task started by the last
    // part sees an unchanged buffer after the debounce and builds the preview.
    let bot = bot.clone();
    let state = Arc::clone(state);
    tokio::spawn(async move {
        tokio::time::sleep(ALBUM_DEBOUNCE).await;
        let ready = {
            let mut albums = state.albums.lock().expect("albums lock poisoned");
            match albums.get(&key) {
                Some(buffer) if buffer.last_update.elapsed() >= ALBUM_SETTLE => {
                    albums.remove(&key)
                }
                _ => None,
            }
        };
        let Some(buffer) = ready else {
            return;
        };
        let AlbumBuffer {
            author,
            lang,
            text,
            photos,
            ..
        } = buffer;
        if text.trim().is_empty() {
            let chat = Recipient::Id(ChatId(chat_id));
            if let Err(err) = bot.send_message(chat, i18n::album_needs_caption(lang)).await {
                log::warn!("Could not ask user {chat_id} for an album caption: {err}");
            }
            return;
        }
        if let Err(err) = create_draft_preview(&bot, &state, author, lang, text, photos).await {
            log::error!("Failed to create an album preview for user {chat_id}: {err:#}");
        }
    });
}

async fn cancel_drafts(
    bot: &Bot,
    state: &Arc<AppState>,
    author: &Author,
    lang: Lang,
) -> Result<()> {
    let removed: Vec<Draft> = {
        let mut drafts = state.drafts.lock().expect("drafts lock poisoned");
        let ids: Vec<u64> = drafts
            .iter()
            .filter(|(_, draft)| draft.user_id == author.user_id)
            .map(|(id, _)| *id)
            .collect();
        ids.into_iter().filter_map(|id| drafts.remove(&id)).collect()
    };

    let chat = Recipient::Id(ChatId(author.user_id));
    if removed.is_empty() {
        bot.send_message(chat, i18n::nothing_to_cancel(lang)).await?;
        return Ok(());
    }

    for draft in &removed {
        if let Some((chat_id, message_id)) = draft.controls {
            edit_controls(
                bot,
                chat_id,
                message_id,
                i18n::cancelled_controls(lang),
                None,
            )
            .await;
        }
    }
    bot.send_message(chat, i18n::cancelled_count(lang, removed.len()))
        .await?;
    Ok(())
}

async fn show_my(
    bot: &Bot,
    state: &Arc<AppState>,
    author: &Author,
    lang: Lang,
    chat: Recipient,
) -> Result<()> {
    let recent = {
        let store = state.store.lock().expect("store lock poisoned");
        store.recent_for_user(author.user_id, RECENT_LIMIT)
    };

    let text = if recent.is_empty() {
        i18n::my_empty(lang).to_string()
    } else {
        let mut out = String::from(i18n::my_header(lang));
        for submission in recent {
            let status = match submission.status {
                Status::Pending => i18n::status_pending(lang),
                Status::Approved => i18n::status_approved(lang),
                Status::Rejected => i18n::status_rejected(lang),
            };
            let anonymous = if submission.anonymous {
                format!(" ({})", i18n::anonymous_label(lang))
            } else {
                String::new()
            };
            out.push_str(&format!("#{} - {}{}\n", submission.id, status, anonymous));
        }
        out
    };

    bot.send_message(chat, text)
        .parse_mode(ParseMode::Html)
        .await?;
    Ok(())
}

async fn handle_callback(bot: Bot, query: CallbackQuery, state: Arc<AppState>) -> Result<()> {
    let Some(data) = query.data.as_deref() else {
        return answer_query(&bot, &query, "", false).await;
    };
    let Some((action, raw)) = data.split_once(':') else {
        return answer_query(&bot, &query, "", false).await;
    };
    let actor_id = query.from.id.0 as i64;
    let lang = resolve_lang(&state, actor_id, query.from.language_code.as_deref());

    // Language buttons carry "en"/"ru" instead of a numeric ID.
    if action == "lang" {
        return handle_lang_choice(&bot, &state, &query, actor_id, lang, raw).await;
    }

    let Ok(id) = raw.parse::<u64>() else {
        return answer_query(&bot, &query, "", false).await;
    };
    match action {
        "sub" => handle_submit(&bot, &state, &query, actor_id, lang, false, id).await,
        "anon" => handle_submit(&bot, &state, &query, actor_id, lang, true, id).await,
        "cancel" => handle_cancel(&bot, &state, &query, actor_id, lang, id).await,
        "approve" => handle_review(&bot, &state, &query, actor_id, lang, true, id).await,
        "reject" => handle_review(&bot, &state, &query, actor_id, lang, false, id).await,
        _ => answer_query(&bot, &query, "", false).await,
    }
}

/// (chat_id, message_id) of the message a callback was pressed on, if any.
fn query_message_target(query: &CallbackQuery) -> Option<(i64, i32)> {
    let message = query.message.as_ref()?;
    Some((message.chat().id.0, message.id().0))
}

/// User tapped a language button (first-`/start` prompt or `/language`).
/// Stores the choice, replaces the prompt with a confirmation, and - for a
/// first-time user - follows up with the welcome in the chosen language.
async fn handle_lang_choice(
    bot: &Bot,
    state: &Arc<AppState>,
    query: &CallbackQuery,
    actor_id: i64,
    lang: Lang,
    raw: &str,
) -> Result<()> {
    let Some(new_lang) = Lang::parse(raw) else {
        return answer_query(bot, query, i18n::language_invalid(lang), true).await;
    };
    let first_choice = !has_lang_choice(state, actor_id);
    // Scope the guard so it is dropped before any `.await` below.
    let saved = {
        let mut store = state.store.lock().expect("store lock poisoned");
        store.set_lang_choice(actor_id, new_lang)
    };
    if let Err(err) = saved {
        log::error!("Failed to save language for user {actor_id}: {err:#}");
        return answer_query(bot, query, i18n::language_save_failed(lang), true).await;
    }
    answer_query(bot, query, "", false).await?;

    let confirmation = i18n::language_changed(new_lang);
    let mut edited = false;
    if let Some((chat_id, message_id)) = query_message_target(query) {
        edited = bot
            .edit_message_text(
                Recipient::Id(ChatId(chat_id)),
                MessageId(message_id),
                confirmation,
            )
            .parse_mode(ParseMode::Html)
            .reply_markup(InlineKeyboardMarkup::default())
            .await
            .is_ok();
        if !edited {
            log::warn!("Could not edit the language prompt of user {actor_id}");
        }
    }
    if !edited
        && let Err(err) = bot
            .send_message(Recipient::Id(ChatId(actor_id)), confirmation)
            .await
    {
        log::warn!("Could not confirm the language choice of user {actor_id}: {err}");
    }

    if first_choice {
        let author = Author {
            user_id: actor_id,
            username: query.from.username.clone(),
            display_name: query.from.full_name(),
        };
        if let Err(err) = send_welcome(
            bot,
            state,
            &author,
            new_lang,
            Recipient::Id(ChatId(actor_id)),
        )
        .await
        {
            log::warn!("Could not send the welcome to user {actor_id}: {err}");
        }
    }
    Ok(())
}

async fn answer_query(
    bot: &Bot,
    query: &CallbackQuery,
    text: &str,
    alert: bool,
) -> Result<()> {
    let mut request = bot.answer_callback_query(query.id.clone());
    if !text.is_empty() {
        request = request.text(text.to_string());
    }
    if alert {
        request = request.show_alert(true);
    }
    if let Err(err) = request.await {
        log::warn!("answer_callback_query failed: {err}");
    }
    Ok(())
}

/// User pressed "Submit for review" (`anonymous == false`) or "Submit
/// anonymously" (`anonymous == true`). Wraps the draft into a submission and
/// copies it to all admins.
#[allow(clippy::too_many_arguments)]
async fn handle_submit(
    bot: &Bot,
    state: &Arc<AppState>,
    query: &CallbackQuery,
    actor_id: i64,
    lang: Lang,
    anonymous: bool,
    draft_id: u64,
) -> Result<()> {
    enum SubmitError {
        TooManyPending(usize),
        Save(anyhow::Error),
    }

    let draft = {
        let mut drafts = state.drafts.lock().expect("drafts lock poisoned");
        let owner = drafts.get(&draft_id).map(|draft| draft.user_id);
        match owner {
            Some(owner) if owner == actor_id => Ok(drafts.remove(&draft_id)),
            Some(_) => Err(i18n::preview_not_yours(lang)),
            None => Err(i18n::preview_expired(lang)),
        }
    };

    let draft = match draft {
        Ok(Some(draft)) => draft,
        Ok(None) => {
            return answer_query(bot, query, i18n::preview_expired(lang), true).await;
        }
        Err(message) => return answer_query(bot, query, message, true).await,
    };

    let created = {
        let mut store = state.store.lock().expect("store lock poisoned");
        let pending = store.pending_count_for_user(actor_id);
        if pending >= MAX_PENDING_PER_USER {
            Err(SubmitError::TooManyPending(pending))
        } else {
            store
                .create_submission(
                    draft.user_id,
                    draft.author.username.clone(),
                    draft.author.display_name.clone(),
                    lang,
                    anonymous,
                    draft.text.clone(),
                    draft.photos.clone(),
                )
                .map_err(SubmitError::Save)
        }
    };

    let submission = match created {
        Ok(submission) => submission,
        Err(SubmitError::TooManyPending(pending)) => {
            // Give the draft back so the user can press Submit again later.
            state
                .drafts
                .lock()
                .expect("drafts lock poisoned")
                .insert(draft_id, draft);
            return answer_query(bot, query, &i18n::too_many_pending(lang, pending), true).await;
        }
        Err(SubmitError::Save(err)) => {
            log::error!("Failed to save submission: {err:#}");
            state
                .drafts
                .lock()
                .expect("drafts lock poisoned")
                .insert(draft_id, draft);
            return answer_query(bot, query, i18n::save_failed(lang), true).await;
        }
    };

    if let Some((chat_id, message_id)) = draft.controls {
        let text = if anonymous {
            i18n::sending_to_admins_anonymous(lang)
        } else {
            i18n::sending_to_admins(lang)
        };
        edit_controls(bot, chat_id, message_id, text, None).await;
    }

    // Send the final post to every admin with Approve / Reject buttons.
    let admin_ids: Vec<i64> = state.config.admin_ids.iter().copied().collect();
    let mut delivered = 0usize;
    for admin_id in admin_ids {
        let admin_chat = Recipient::Id(ChatId(admin_id));
        let admin_lang = stored_lang(state, admin_id);
        if let Err(err) = send_post(
            bot,
            admin_chat.clone(),
            &submission.text,
            &submission.photos,
            &submission.author(),
            submission.lang,
            submission.anonymous,
        )
        .await
        {
            log::warn!(
                "Could not send the preview of suggestion #{} to admin {admin_id}: {err}",
                submission.id
            );
            continue;
        }

        let controls = bot
            .send_message(admin_chat, admin_review_text(state, &submission, admin_lang))
            .parse_mode(ParseMode::Html)
            .reply_markup(review_keyboard(submission.id, admin_lang))
            .await;
        match controls {
            Ok(controls) => {
                delivered += 1;
                let mut store = state.store.lock().expect("store lock poisoned");
                if let Err(err) = store.add_admin_message(submission.id, admin_id, controls.id.0) {
                    log::error!(
                        "Could not record the admin control message for suggestion #{}: {err:#}",
                        submission.id
                    );
                }
            }
            Err(err) => log::warn!(
                "Could not send the review controls of suggestion #{} to admin {admin_id}: {err}",
                submission.id
            ),
        }
    }

    if delivered == 0 {
        // Typical reason: no admin has pressed /start in the bot yet, so the bot can't DM them.
        log::error!(
            "Suggestion #{} could not be delivered to any admin; rolling it back.",
            submission.id
        );
        {
            let mut store = state.store.lock().expect("store lock poisoned");
            if let Err(err) = store.remove(submission.id) {
                log::error!(
                    "Failed to remove undeliverable suggestion #{}: {err:#}",
                    submission.id
                );
            }
        }
        let controls = draft.controls;
        state
            .drafts
            .lock()
            .expect("drafts lock poisoned")
            .insert(draft_id, draft);
        if let Some((chat_id, message_id)) = controls {
            edit_controls(
                bot,
                chat_id,
                message_id,
                i18n::preview_text(lang),
                Some(preview_keyboard(draft_id, lang)),
            )
            .await;
        }
        return answer_query(bot, query, i18n::no_admin_reached(lang), true).await;
    }

    if let Some((chat_id, message_id)) = draft.controls {
        let text = if anonymous {
            i18n::sent_for_review_anonymous(lang, submission.id)
        } else {
            i18n::sent_for_review(lang, submission.id)
        };
        edit_controls(bot, chat_id, message_id, &text, None).await;
    }
    answer_query(bot, query, i18n::answer_sent(lang), false).await
}

async fn handle_cancel(
    bot: &Bot,
    state: &Arc<AppState>,
    query: &CallbackQuery,
    actor_id: i64,
    lang: Lang,
    draft_id: u64,
) -> Result<()> {
    let removed = {
        let mut drafts = state.drafts.lock().expect("drafts lock poisoned");
        let owner = drafts.get(&draft_id).map(|draft| draft.user_id);
        match owner {
            Some(owner) if owner == actor_id => Ok(drafts.remove(&draft_id)),
            Some(_) => Err(i18n::preview_not_yours(lang)),
            None => Err(i18n::preview_already_done(lang)),
        }
    };

    let draft = match removed {
        Ok(Some(draft)) => draft,
        Ok(None) => {
            return answer_query(bot, query, i18n::preview_already_done(lang), true).await;
        }
        Err(message) => return answer_query(bot, query, message, true).await,
    };

    if let Some((chat_id, message_id)) = draft.controls {
        edit_controls(bot, chat_id, message_id, i18n::cancelled_controls(lang), None).await;
    }
    answer_query(bot, query, i18n::answer_cancelled(lang), false).await
}

/// Admin pressed Approve or Reject on a submission.
#[allow(clippy::too_many_arguments)]
async fn handle_review(
    bot: &Bot,
    state: &Arc<AppState>,
    query: &CallbackQuery,
    actor_id: i64,
    lang: Lang,
    approve: bool,
    submission_id: u64,
) -> Result<()> {
    if !state.config.is_admin(actor_id) {
        return answer_query(bot, query, i18n::admin_only(lang), true).await;
    }

    let target = if approve { Status::Approved } else { Status::Rejected };
    let resolved: Result<Option<Submission>, &'static str> = {
        let mut store = state.store.lock().expect("store lock poisoned");
        match store.resolve(submission_id, target) {
            Ok(Some(submission)) => Ok(Some(submission)),
            Ok(None) => {
                let message = match store.get(submission_id).map(|submission| submission.status) {
                    Some(Status::Approved) => i18n::already_approved(lang),
                    Some(Status::Rejected) => i18n::already_rejected(lang),
                    _ => i18n::not_found(lang),
                };
                Err(message)
            }
            Err(err) => {
                log::error!("Failed to update submission #{submission_id}: {err:#}");
                Err(i18n::decision_save_failed(lang))
            }
        }
    };

    let submission = match resolved {
        Ok(Some(submission)) => submission,
        Ok(None) => return answer_query(bot, query, i18n::not_found(lang), true).await,
        Err(message) => return answer_query(bot, query, message, true).await,
    };

    if !approve {
        finish_review(bot, state, &submission, false).await;
        notify_submitter(bot, state, &submission, false).await;
        return answer_query(bot, query, i18n::rejected_answer(lang), false).await;
    }

    // Publish to the channel. On failure, put the submission back to pending so the admin can retry.
    match send_post(
        bot,
        state.config.channel.clone(),
        &submission.text,
        &submission.photos,
        &submission.author(),
        submission.lang,
        submission.anonymous,
    )
    .await
    {
        Ok(_) => {
            finish_review(bot, state, &submission, true).await;
            notify_submitter(bot, state, &submission, true).await;
            answer_query(bot, query, i18n::published_answer(lang), false).await
        }
        Err(err) => {
            log::error!(
                "Failed to publish submission #{} to the channel: {err}",
                submission.id
            );
            {
                let mut store = state.store.lock().expect("store lock poisoned");
                if let Err(revert_err) = store.revert_to_pending(submission.id) {
                    log::error!(
                        "Failed to revert submission #{} to pending: {revert_err:#}",
                        submission.id
                    );
                }
            }
            let details = i18n::publish_failed_dm(lang, submission.id, &escape_html(&err.to_string()));
            let admin_chat = Recipient::Id(ChatId(actor_id));
            if let Err(send_err) = bot
                .send_message(admin_chat, details)
                .parse_mode(ParseMode::Html)
                .await
            {
                log::warn!("Could not send the publish error to admin {actor_id}: {send_err}");
            }
            answer_query(bot, query, i18n::publish_failed_answer(lang), true).await
        }
    }
}

/// Edits every admin's control message to show the final decision and removes the buttons.
async fn finish_review(bot: &Bot, state: &AppState, submission: &Submission, approved: bool) {
    for message in &submission.admin_messages {
        let lang = stored_lang(state, message.chat_id);
        let text = if approved {
            let channel = escape_html(&channel_label(&state.config, lang));
            i18n::approved_controls(lang, &channel, submission.id)
        } else {
            i18n::rejected_controls(lang, submission.id)
        };
        edit_controls(bot, message.chat_id, message.message_id, &text, None).await;
    }
}

async fn notify_submitter(bot: &Bot, state: &AppState, submission: &Submission, approved: bool) {
    let chat = Recipient::Id(ChatId(submission.user_id));
    let lang = submission.lang;
    let text = if approved {
        let link = state.config.channel_link();
        i18n::approved_notify(lang, submission.id, link.as_deref())
    } else {
        i18n::rejected_notify(lang, submission.id)
    };
    if let Err(err) = bot.send_message(chat, text).await {
        log::warn!(
            "Could not notify submitter {} about suggestion #{}: {err}",
            submission.user_id,
            submission.id
        );
    }
}

fn admin_review_text(state: &AppState, submission: &Submission, lang: Lang) -> String {
    let channel = escape_html(&channel_label(&state.config, lang));
    if submission.anonymous {
        // Don't leak who sent it: no name, username or user ID for admins.
        return i18n::admin_review_anonymous(lang, submission.id, &channel);
    }
    let author = submission.author();
    let username = match author.username.as_deref().filter(|name| !name.is_empty()) {
        Some(username) => format!(" (@{})", escape_html(username)),
        None => String::new(),
    };
    let name = escape_html(&author.display_name);
    i18n::admin_review(lang, submission.id, &name, &username, submission.user_id, &channel)
}

/// Replaces the text of a control message and sets (or removes) its inline keyboard.
async fn edit_controls(
    bot: &Bot,
    chat_id: i64,
    message_id: i32,
    text: &str,
    keyboard: Option<InlineKeyboardMarkup>,
) {
    let markup = keyboard.unwrap_or_default();
    let request = bot
        .edit_message_text(
            Recipient::Id(ChatId(chat_id)),
            MessageId(message_id),
            text.to_string(),
        )
        .parse_mode(ParseMode::Html)
        .reply_markup(markup);
    if let Err(err) = request.await {
        log::warn!("Failed to edit control message {chat_id}/{message_id}: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teloxide::types::InlineKeyboardButtonKind;

    fn callback_datas(keyboard: &InlineKeyboardMarkup) -> Vec<String> {
        keyboard
            .inline_keyboard
            .iter()
            .flatten()
            .filter_map(|button| match &button.kind {
                InlineKeyboardButtonKind::CallbackData(data) => Some(data.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn language_keyboard_offers_english_and_russian() {
        assert_eq!(
            callback_datas(&language_keyboard()),
            ["lang:en".to_string(), "lang:ru".to_string()]
        );
    }

    #[test]
    fn preview_keyboard_offers_anonymous_submit() {
        assert_eq!(
            callback_datas(&preview_keyboard(7, Lang::En)),
            [
                "sub:7".to_string(),
                "anon:7".to_string(),
                "cancel:7".to_string()
            ]
        );
    }

    #[test]
    fn parses_commands() {
        assert_eq!(parse_command("/start").as_deref(), Some("start"));
        assert_eq!(parse_command("/my@olxbuds_bot").as_deref(), Some("my"));
        assert_eq!(parse_command("  /HELP extra"), Some("help".to_string()));
        assert_eq!(parse_command("/language ru").as_deref(), Some("language"));
        assert_eq!(parse_command("hello"), None);
        assert_eq!(parse_command("/"), None);
    }
}
