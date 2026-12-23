use serde::{Deserialize, Serialize};

/// Bot interface language. On the first `/start` the user picks one explicitly
/// (that choice is stored); until then it is detected from the Telegram
/// `language_code` (`ru*` -> Russian, everything else -> English) and can be
/// changed later with `/language en|ru`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Ru,
}

impl Lang {
    pub fn from_code(code: Option<&str>) -> Self {
        match code {
            Some(code) if code.to_ascii_lowercase().starts_with("ru") => Lang::Ru,
            _ => Lang::En,
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "en" | "english" | "английский" => Some(Lang::En),
            "ru" | "russian" | "русский" => Some(Lang::Ru),
            _ => None,
        }
    }
}

pub fn welcome(lang: Lang, name: &str, channel: &str) -> String {
    match lang {
        Lang::En => format!(
            "<b>Hi, {name}!</b>\n\n\
Send me a post you'd like to see in <b>{channel}</b> and I'll pass it to the admins for review.\n\n\
<b>How to send a post</b>\n\
- <b>Text</b>: just send the text of the post (title, price, description, link...).\n\
- <b>Photo</b>: send a photo with a caption; the caption becomes the post text.\n\
- <b>Album</b>: send up to 10 photos with a caption on the first one.\n\n\
You'll get a preview first. Press <b>Submit for review</b>, and once an admin approves it, the post is published automatically with a mention of your name. Or press <b>Submit anonymously</b>: then your name is shown neither to the admins nor in the channel, and the post is published without a credit line.\n\n\
<b>Commands</b>\n\
/cancel - cancel previews waiting for your confirmation\n\
/my - status of your recent suggestions\n\
/language - change the bot language (en / ru)\n\
/id - show your Telegram user ID\n\
/help - show this message"
        ),
        Lang::Ru => format!(
            "<b>Привет, {name}!</b>\n\n\
Пришлите мне пост, который вы хотите увидеть в <b>{channel}</b>, и я передам его админам на проверку.\n\n\
<b>Как отправить пост</b>\n\
- <b>Текст</b>: просто отправьте текст поста (заголовок, цена, описание, ссылка...).\n\
- <b>Фото</b>: отправьте фото с подписью; подпись станет текстом поста.\n\
- <b>Альбом</b>: отправьте до 10 фото с подписью у первого.\n\n\
Сначала вы увидите предпросмотр. Нажмите <b>Отправить на проверку</b>, и как только админ одобрит пост, он автоматически опубликуется в канале с упоминанием вас. Или нажмите <b>Отправить анонимно</b>: тогда ваше имя не увидят ни админы, ни читатели канала, а пост опубликуется без строки об авторе.\n\n\
<b>Команды</b>\n\
/cancel - отменить предпросмотры, ожидающие подтверждения\n\
/my - статус ваших последних предложений\n\
/language - изменить язык бота (en / ru)\n\
/id - показать ваш Telegram user ID\n\
/help - показать это сообщение"
        ),
    }
}

pub fn preview_text(lang: Lang) -> &'static str {
    match lang {
        Lang::En => {
            "<b>Preview</b>\n\nThis is how your post will look in the channel (with your credit line). Send it to the admins for review, or submit it <b>anonymously</b> - then neither the admins nor the channel readers will see who sent it, and it will be published without the credit line."
        }
        Lang::Ru => {
            "<b>Предпросмотр</b>\n\nТак ваш пост будет выглядеть в канале (со строкой об авторе). Отправить его админам на проверку или <b>анонимно</b> - тогда ни админы, ни читатели канала не узнают, кто его отправил, а пост опубликуется без строки об авторе."
        }
    }
}

/// Shown before the user has chosen a language, so it is bilingual on purpose:
/// each button is labelled with the language name in that language anyway.
pub fn language_prompt() -> &'static str {
    "Please choose your language:\nВыберите язык, пожалуйста:"
}

pub fn btn_english() -> &'static str {
    "English"
}

pub fn btn_russian() -> &'static str {
    "Русский"
}

pub fn btn_submit(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Submit for review",
        Lang::Ru => "Отправить на проверку",
    }
}

pub fn btn_submit_anonymous(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Submit anonymously",
        Lang::Ru => "Отправить анонимно",
    }
}

pub fn btn_cancel(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Cancel",
        Lang::Ru => "Отмена",
    }
}

pub fn btn_approve(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Approve & post",
        Lang::Ru => "Одобрить и опубликовать",
    }
}

pub fn btn_reject(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Reject",
        Lang::Ru => "Отклонить",
    }
}

pub fn photo_needs_caption(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Please send the photo again <b>with a caption</b>: the caption is the text of your post.",
        Lang::Ru => "Пожалуйста, отправьте фото ещё раз <b>с подписью</b>: подпись становится текстом поста.",
    }
}

pub fn album_needs_caption(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Please resend the album with a caption on the first photo: the caption is the text of your post.",
        Lang::Ru => "Пожалуйста, отправьте альбом ещё раз с подписью у первого фото: подпись становится текстом поста.",
    }
}

pub fn unsupported_media(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "I can only publish <b>text</b> posts and <b>photos</b> (one photo with a caption, or an album with a caption on the first photo). Please resend your post that way.",
        Lang::Ru => "Я публикую только <b>текстовые</b> посты и <b>фото</b> (одно фото с подписью или альбом, где подпись у первого фото). Пожалуйста, отправьте пост в таком формате.",
    }
}

pub fn text_empty(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Your post text can't be empty. Please send the text of the post.",
        Lang::Ru => "Текст поста не может быть пустым. Пожалуйста, отправьте текст поста.",
    }
}

pub fn too_long(lang: Lang, length: usize, limit: usize, photos: bool, over: usize) -> String {
    match lang {
        Lang::En => {
            let kind = if photos { "Photo captions" } else { "Text posts" };
            format!(
                "Your post is too long: {length} characters, but the limit is {limit} (including the credit line). {kind} can be at most {limit} characters. Please shorten it by {over} characters and send it again."
            )
        }
        Lang::Ru => {
            let kind = if photos { "Подписи к фото" } else { "Текстовые посты" };
            format!(
                "Ваш пост слишком длинный: {length} символов, а лимит - {limit} (включая строку об авторе). {kind} могут быть не длиннее {limit} символов. Сократите его на {over} символов и отправьте снова."
            )
        }
    }
}

pub fn too_many_pending(lang: Lang, pending: usize) -> String {
    match lang {
        Lang::En => format!(
            "You already have {pending} posts waiting for review. Please wait until an admin reviews them before sending more."
        ),
        Lang::Ru => format!(
            "У вас уже {pending} постов ждут проверки. Пожалуйста, дождитесь решения админа, прежде чем отправлять новые."
        ),
    }
}

pub fn unknown_command(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Unknown command. Send /help to see what I can do.",
        Lang::Ru => "Неизвестная команда. Отправьте /help, чтобы узнать, что я умею.",
    }
}

pub fn user_id_info(lang: Lang, user_id: i64) -> String {
    match lang {
        Lang::En => format!(
            "Your Telegram user ID: <code>{user_id}</code>\nChat ID: <code>{user_id}</code>"
        ),
        Lang::Ru => format!(
            "Ваш Telegram user ID: <code>{user_id}</code>\nID чата: <code>{user_id}</code>"
        ),
    }
}

pub fn language_usage(lang: Lang) -> String {
    match lang {
        Lang::En => "Current language: <b>English</b>.\n\nTap a button below to change it, or send <code>/language en</code> or <code>/language ru</code>.".to_string(),
        Lang::Ru => "Текущий язык: <b>русский</b>.\n\nНажмите кнопку ниже, чтобы изменить его, или отправьте <code>/language en</code> или <code>/language ru</code>.".to_string(),
    }
}

pub fn language_invalid(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Unknown language. Use /language en or /language ru.",
        Lang::Ru => "Неизвестный язык. Используйте /language en или /language ru.",
    }
}

pub fn language_changed(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Language set to English.",
        Lang::Ru => "Язык изменён на русский.",
    }
}

pub fn language_save_failed(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Couldn't save the language. Please try again.",
        Lang::Ru => "Не удалось сохранить язык. Попробуйте ещё раз.",
    }
}

pub fn nothing_to_cancel(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Nothing to cancel: you have no previews waiting for confirmation.",
        Lang::Ru => "Нечего отменять: у вас нет предпросмотров, ожидающих подтверждения.",
    }
}

pub fn cancelled_controls(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Cancelled. Nothing was sent.",
        Lang::Ru => "Отменено. Ничего не отправлено.",
    }
}

pub fn cancelled_count(lang: Lang, count: usize) -> String {
    match lang {
        Lang::En => format!("Cancelled previews: {count}. Nothing was sent."),
        Lang::Ru => format!("Отменено предпросмотров: {count}. Ничего не отправлено."),
    }
}

pub fn my_empty(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "You haven't sent any suggestions yet. Just send me a text or a photo with a caption to get started!",
        Lang::Ru => "Вы ещё не отправляли предложений. Просто пришлите мне текст или фото с подписью, чтобы начать!",
    }
}

pub fn my_header(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "<b>Your recent suggestions</b>\n\n",
        Lang::Ru => "<b>Ваши последние предложения</b>\n\n",
    }
}

pub fn anonymous_label(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "anonymous",
        Lang::Ru => "анонимно",
    }
}

pub fn status_pending(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Waiting for review",
        Lang::Ru => "Ожидает проверки",
    }
}

pub fn status_approved(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Approved and published",
        Lang::Ru => "Одобрено и опубликовано",
    }
}

pub fn status_rejected(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Rejected",
        Lang::Ru => "Отклонено",
    }
}

pub fn preview_expired(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "This preview has expired. Send your post again to get a new one.",
        Lang::Ru => "Этот предпросмотр устарел. Отправьте пост заново, чтобы получить новый.",
    }
}

pub fn preview_not_yours(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "This preview belongs to someone else.",
        Lang::Ru => "Этот предпросмотр принадлежит другому пользователю.",
    }
}

pub fn preview_already_done(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "This preview was already cancelled or submitted.",
        Lang::Ru => "Этот предпросмотр уже отменён или отправлен.",
    }
}

pub fn sending_to_admins(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Sending your suggestion to the admins...",
        Lang::Ru => "Отправляю ваше предложение админам...",
    }
}

pub fn sending_to_admins_anonymous(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Sending your suggestion to the admins anonymously...",
        Lang::Ru => "Отправляю ваше предложение админам анонимно...",
    }
}

pub fn sent_for_review_anonymous(lang: Lang, id: u64) -> String {
    match lang {
        Lang::En => format!(
            "<b>Sent for review anonymously!</b>\n\nYour suggestion is #{id}. Neither the admins nor the channel readers will see who sent it. You'll get a message here as soon as an admin approves or rejects it."
        ),
        Lang::Ru => format!(
            "<b>Отправлено на проверку анонимно!</b>\n\nВаше предложение - #{id}. Ни админы, ни читатели канала не узнают, кто его отправил. Я напишу вам сюда, как только админ одобрит или отклонит его."
        ),
    }
}

pub fn sent_for_review(lang: Lang, id: u64) -> String {
    match lang {
        Lang::En => format!(
            "<b>Sent for review!</b>\n\nYour suggestion is #{id}. You'll get a message here as soon as an admin approves or rejects it."
        ),
        Lang::Ru => format!(
            "<b>Отправлено на проверку!</b>\n\nВаше предложение - #{id}. Я напишу вам сюда, как только админ одобрит или отклонит его."
        ),
    }
}

pub fn answer_sent(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Sent for review",
        Lang::Ru => "Отправлено на проверку",
    }
}

pub fn answer_cancelled(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Cancelled",
        Lang::Ru => "Отменено",
    }
}

pub fn no_admin_reached(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "No admin could be reached. Please ask the channel owner to open the bot and press /start, then try again.",
        Lang::Ru => "Не удалось связаться ни с одним админом. Попросите владельца канала открыть бота и нажать /start, затем попробуйте снова.",
    }
}

pub fn save_failed(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Couldn't save your suggestion. Please try again in a moment.",
        Lang::Ru => "Не удалось сохранить ваше предложение. Попробуйте ещё раз через минуту.",
    }
}

pub fn admin_only(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Only admins can approve or reject posts.",
        Lang::Ru => "Только админы могут одобрять или отклонять посты.",
    }
}

pub fn already_approved(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "This post was already approved.",
        Lang::Ru => "Этот пост уже одобрен.",
    }
}

pub fn already_rejected(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "This post was already rejected.",
        Lang::Ru => "Этот пост уже отклонён.",
    }
}

pub fn not_found(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "This suggestion no longer exists.",
        Lang::Ru => "Это предложение больше не существует.",
    }
}

pub fn decision_save_failed(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Couldn't save the decision. Please try again.",
        Lang::Ru => "Не удалось сохранить решение. Попробуйте ещё раз.",
    }
}

pub fn admin_review(
    lang: Lang,
    id: u64,
    name: &str,
    username: &str,
    user_id: i64,
    channel: &str,
) -> String {
    match lang {
        Lang::En => format!(
            "<b>Suggestion #{id}</b>\n\nFrom: {name}{username}\nUser ID: <code>{user_id}</code>\n\nPublish this post to <b>{channel}</b>?"
        ),
        Lang::Ru => format!(
            "<b>Предложение #{id}</b>\n\nОт: {name}{username}\nUser ID: <code>{user_id}</code>\n\nОпубликовать этот пост в <b>{channel}</b>?"
        ),
    }
}

pub fn admin_review_anonymous(lang: Lang, id: u64, channel: &str) -> String {
    match lang {
        Lang::En => format!(
            "<b>Suggestion #{id}</b>\n\nFrom: <b>anonymous</b> (identity hidden)\n\nPublish this post to <b>{channel}</b>?"
        ),
        Lang::Ru => format!(
            "<b>Предложение #{id}</b>\n\nОт: <b>анонимно</b> (автор скрыт)\n\nОпубликовать этот пост в <b>{channel}</b>?"
        ),
    }
}

pub fn approved_controls(lang: Lang, channel: &str, id: u64) -> String {
    match lang {
        Lang::En => format!("<b>Approved</b> - published to {channel}. (Suggestion #{id})"),
        Lang::Ru => format!("<b>Одобрено</b> - опубликовано в {channel}. (Предложение #{id})"),
    }
}

pub fn rejected_controls(lang: Lang, id: u64) -> String {
    match lang {
        Lang::En => format!("<b>Rejected</b> - not published. (Suggestion #{id})"),
        Lang::Ru => format!("<b>Отклонено</b> - не опубликовано. (Предложение #{id})"),
    }
}

pub fn approved_notify(lang: Lang, id: u64, link: Option<&str>) -> String {
    let mut text = match lang {
        Lang::En => format!("Your suggestion #{id} was approved and published!"),
        Lang::Ru => format!("Ваше предложение #{id} одобрено и опубликовано!"),
    };
    if let Some(link) = link {
        match lang {
            Lang::En => text.push_str(&format!(" View the channel: {link}")),
            Lang::Ru => text.push_str(&format!(" Посмотреть канал: {link}")),
        }
    }
    text
}

pub fn rejected_notify(lang: Lang, id: u64) -> String {
    match lang {
        Lang::En => format!(
            "Your suggestion #{id} was reviewed but not approved this time. Feel free to send another one!"
        ),
        Lang::Ru => format!(
            "Ваше предложение #{id} рассмотрено, но в этот раз не одобрено. Можете отправить новое!"
        ),
    }
}

pub fn publish_failed_dm(lang: Lang, id: u64, error: &str) -> String {
    match lang {
        Lang::En => format!(
            "Couldn't post suggestion #{id} to the channel:\n<code>{error}</code>\n\nMake sure I'm an admin in the channel with permission to post messages, then press Approve again."
        ),
        Lang::Ru => format!(
            "Не удалось опубликовать предложение #{id} в канале:\n<code>{error}</code>\n\nУбедитесь, что я админ в канале с правом публикации сообщений, и нажмите «Одобрить» ещё раз."
        ),
    }
}

pub fn publish_failed_answer(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Couldn't post to the channel. Check your DM for details.",
        Lang::Ru => "Не удалось опубликовать в канале. Подробности - в личных сообщениях.",
    }
}

pub fn published_answer(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Published to the channel",
        Lang::Ru => "Опубликовано в канале",
    }
}

pub fn rejected_answer(lang: Lang) -> &'static str {
    match lang {
        Lang::En => "Rejected",
        Lang::Ru => "Отклонено",
    }
}

/// Command menu entries (command without slash, description).
pub fn commands(lang: Lang) -> Vec<(&'static str, &'static str)> {
    match lang {
        Lang::En => vec![
            ("start", "How to submit a post"),
            ("cancel", "Cancel previews waiting for your confirmation"),
            ("my", "Status of your recent suggestions"),
            ("language", "Change the bot language (en / ru)"),
            ("help", "Help"),
            ("id", "Show your Telegram user ID"),
        ],
        Lang::Ru => vec![
            ("start", "Как отправить пост"),
            ("cancel", "Отменить предпросмотры, ожидающие подтверждения"),
            ("my", "Статус ваших последних предложений"),
            ("language", "Изменить язык бота (en / ru)"),
            ("help", "Справка"),
            ("id", "Показать ваш Telegram user ID"),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_language_from_code() {
        assert_eq!(Lang::from_code(Some("ru")), Lang::Ru);
        assert_eq!(Lang::from_code(Some("ru-RU")), Lang::Ru);
        assert_eq!(Lang::from_code(Some("en-US")), Lang::En);
        assert_eq!(Lang::from_code(Some("uk")), Lang::En);
        assert_eq!(Lang::from_code(None), Lang::En);
    }

    #[test]
    fn parses_language_names() {
        assert_eq!(Lang::parse("EN"), Some(Lang::En));
        assert_eq!(Lang::parse(" ru "), Some(Lang::Ru));
        assert_eq!(Lang::parse("de"), None);
    }

    #[test]
    fn translations_have_no_emojis() {
        // Guard against emoji accidentally creeping back into bot texts.
        let is_emoji = |c: char| {
            let cp = c as u32;
            (0x1F000..=0x1FAFF).contains(&cp) || (0x2600..=0x27BF).contains(&cp)
        };
        for lang in [Lang::En, Lang::Ru] {
            let mut samples: Vec<String> = vec![
                welcome(lang, "Name", "@channel"),
                preview_text(lang).to_string(),
                language_prompt().to_string(),
                btn_english().to_string(),
                btn_russian().to_string(),
                anonymous_label(lang).to_string(),
                btn_submit_anonymous(lang).to_string(),
                btn_submit(lang).to_string(),
                btn_cancel(lang).to_string(),
                btn_approve(lang).to_string(),
                btn_reject(lang).to_string(),
                photo_needs_caption(lang).to_string(),
                album_needs_caption(lang).to_string(),
                unsupported_media(lang).to_string(),
                text_empty(lang).to_string(),
                too_long(lang, 2000, 1024, true, 976),
                too_many_pending(lang, 5),
                unknown_command(lang).to_string(),
                user_id_info(lang, 1),
                language_usage(lang),
                language_invalid(lang).to_string(),
                language_changed(lang).to_string(),
                language_save_failed(lang).to_string(),
                nothing_to_cancel(lang).to_string(),
                cancelled_controls(lang).to_string(),
                cancelled_count(lang, 2),
                my_empty(lang).to_string(),
                my_header(lang).to_string(),
                status_pending(lang).to_string(),
                status_approved(lang).to_string(),
                status_rejected(lang).to_string(),
                preview_expired(lang).to_string(),
                preview_not_yours(lang).to_string(),
                preview_already_done(lang).to_string(),
                sending_to_admins(lang).to_string(),
                sending_to_admins_anonymous(lang).to_string(),
                sent_for_review(lang, 1),
                sent_for_review_anonymous(lang, 1),
                answer_sent(lang).to_string(),
                answer_cancelled(lang).to_string(),
                no_admin_reached(lang).to_string(),
                save_failed(lang).to_string(),
                admin_only(lang).to_string(),
                already_approved(lang).to_string(),
                already_rejected(lang).to_string(),
                not_found(lang).to_string(),
                decision_save_failed(lang).to_string(),
                admin_review(lang, 1, "Name", " (@user)", 1, "@channel"),
                admin_review_anonymous(lang, 1, "@channel"),
                approved_controls(lang, "@channel", 1),
                rejected_controls(lang, 1),
                approved_notify(lang, 1, Some("https://t.me/channel")),
                rejected_notify(lang, 1),
                publish_failed_dm(lang, 1, "error"),
                publish_failed_answer(lang).to_string(),
                published_answer(lang).to_string(),
                rejected_answer(lang).to_string(),
            ];
            samples.extend(commands(lang).into_iter().flat_map(|(c, d)| [c.to_string(), d.to_string()]));
            for sample in samples {
                if let Some(bad) = sample.chars().find(|c| is_emoji(*c)) {
                    panic!("emoji {bad:?} found in {lang:?} text: {sample}");
                }
            }
        }
    }
}
