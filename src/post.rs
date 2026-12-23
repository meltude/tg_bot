use teloxide::prelude::*;
use teloxide::types::{FileId, InputFile, InputMedia, InputMediaPhoto, Message, ParseMode, Recipient};

use crate::i18n::Lang;
use crate::store::Submission;

/// Telegram limits, counted in UTF-16 code units after entities are parsed.
/// The credit line is part of the published message, so it counts too.
pub const TEXT_LIMIT: usize = 4096;
pub const CAPTION_LIMIT: usize = 1024;

/// Who suggested the post; used to build the credit line.
#[derive(Clone, Debug)]
pub struct Author {
    pub user_id: i64,
    pub username: Option<String>,
    pub display_name: String,
}

impl Author {
    fn credit_label(lang: Lang) -> &'static str {
        match lang {
            Lang::En => "Sent by:",
            Lang::Ru => "Автор:",
        }
    }

    /// HTML credit line shown at the bottom of the published post.
    /// Uses @username when available, otherwise a `tg://user` link.
    pub fn credit_html(&self, lang: Lang) -> String {
        let label = Self::credit_label(lang);
        match self.username.as_deref().filter(|u| !u.is_empty()) {
            Some(username) => {
                let username = escape_html(username);
                format!("{label} <a href=\"https://t.me/{username}\">@{username}</a>")
            }
            None => format!(
                "{label} <a href=\"tg://user?id={}\">{}</a>",
                self.user_id,
                escape_html(&self.display_name)
            ),
        }
    }

    /// Same credit line as plain text, for length checks.
    pub fn credit_plain(&self, lang: Lang) -> String {
        let label = Self::credit_label(lang);
        match self.username.as_deref().filter(|u| !u.is_empty()) {
            Some(username) => format!("{label} @{username}"),
            None => format!("{label} {}", self.display_name),
        }
    }
}

impl Submission {
    pub fn author(&self) -> Author {
        Author {
            user_id: self.user_id,
            username: self.username.clone(),
            display_name: self.display_name.clone(),
        }
    }
}

/// Escapes text for Telegram's HTML parse mode.
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Final post body: escaped user text + blank line + credit line.
/// Anonymous posts carry no credit line at all.
pub fn render_html(text: &str, author: &Author, lang: Lang, anonymous: bool) -> String {
    if anonymous {
        escape_html(text)
    } else {
        format!("{}\n\n{}", escape_html(text), author.credit_html(lang))
    }
}

/// Visible length of the final post (text + "\n\n" + credit line, unless
/// anonymous) in UTF-16 code units.
pub fn final_length(text: &str, author: &Author, lang: Lang, anonymous: bool) -> usize {
    if anonymous {
        text.encode_utf16().count()
    } else {
        text.encode_utf16().count() + 2 + author.credit_plain(lang).encode_utf16().count()
    }
}

/// Telegram allows 4096 characters for text posts and 1024 for photo captions.
pub fn limit_for(photo_count: usize) -> usize {
    if photo_count == 0 { TEXT_LIMIT } else { CAPTION_LIMIT }
}

/// Sends the final post (exactly as it will appear in the channel, credit line
/// included unless `anonymous`) to any chat: a preview in the user's DM,
/// copies to admins, or the channel itself.
pub async fn send_post(
    bot: &Bot,
    chat: Recipient,
    text: &str,
    photos: &[String],
    author: &Author,
    lang: Lang,
    anonymous: bool,
) -> Result<Vec<Message>, teloxide::RequestError> {
    let html = render_html(text, author, lang, anonymous);
    match photos {
        [] => {
            let msg = bot.send_message(chat, html).parse_mode(ParseMode::Html).await?;
            Ok(vec![msg])
        }
        [photo] => {
            let msg = bot
                .send_photo(chat, InputFile::file_id(FileId(photo.clone())))
                .caption(html)
                .parse_mode(ParseMode::Html)
                .await?;
            Ok(vec![msg])
        }
        many => {
            let mut media: Vec<InputMedia> = Vec::with_capacity(many.len());
            for (index, photo) in many.iter().enumerate() {
                let mut item = InputMediaPhoto::new(InputFile::file_id(FileId(photo.clone())));
                if index == 0 {
                    // A single caption on one item becomes the album's global caption.
                    item = item.caption(html.clone()).parse_mode(ParseMode::Html);
                }
                media.push(InputMedia::Photo(item));
            }
            let messages = bot.send_media_group(chat, media).await?;
            Ok(messages)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn author(username: Option<&str>, name: &str) -> Author {
        Author {
            user_id: 42,
            username: username.map(str::to_string),
            display_name: name.to_string(),
        }
    }

    #[test]
    fn escapes_html() {
        assert_eq!(escape_html("<b>a & b</b>"), "&lt;b&gt;a &amp; b&lt;/b&gt;");
    }

    #[test]
    fn renders_anonymous_without_credit() {
        let a = author(Some("alice"), "Alice <3");
        assert_eq!(
            render_html("Selling <bike> & helmet", &a, Lang::En, true),
            "Selling &lt;bike&gt; &amp; helmet"
        );
        assert_eq!(final_length("hello", &a, Lang::En, true), 5);
    }

    #[test]
    fn renders_english_username_credit() {
        let a = author(Some("alice"), "Alice <3");
        let html = render_html("Selling <bike> & helmet", &a, Lang::En, false);
        assert_eq!(
            html,
            "Selling &lt;bike&gt; &amp; helmet\n\nSent by: <a href=\"https://t.me/alice\">@alice</a>"
        );
        assert_eq!(a.credit_plain(Lang::En), "Sent by: @alice");
    }

    #[test]
    fn renders_russian_username_credit() {
        let a = author(Some("alice"), "Alice");
        let html = render_html("Продаю велосипед", &a, Lang::Ru, false);
        assert_eq!(
            html,
            "Продаю велосипед\n\nАвтор: <a href=\"https://t.me/alice\">@alice</a>"
        );
        assert_eq!(a.credit_plain(Lang::Ru), "Автор: @alice");
    }

    #[test]
    fn renders_name_credit_without_username() {
        let a = author(None, "Bob & Co");
        let html = render_html("Hello", &a, Lang::En, false);
        assert_eq!(
            html,
            "Hello\n\nSent by: <a href=\"tg://user?id=42\">Bob &amp; Co</a>"
        );
        assert_eq!(a.credit_plain(Lang::En), "Sent by: Bob & Co");
    }

    #[test]
    fn counts_final_length() {
        let a = author(Some("alice"), "Alice");
        let en_credit = "Sent by: @alice".encode_utf16().count();
        assert_eq!(final_length("hello", &a, Lang::En, false), 5 + 2 + en_credit);
        let ru_credit = "Автор: @alice".encode_utf16().count();
        assert_eq!(final_length("привет", &a, Lang::Ru, false), 6 + 2 + ru_credit);
    }
}
