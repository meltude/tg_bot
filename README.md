# olxbuds

Telegram bot (Rust + [teloxide](https://github.com/teloxide/teloxide)) that lets people **suggest posts** for your Telegram channel. You review every suggestion in a private message from the bot and press **Approve & post**; the bot then publishes the post to your channel automatically, with a mention of the person who suggested it.

```
User DM -> preview + [Submit for review] [Cancel]
              | Submit
              v
Admin DM -> copy of the post + [Approve & post] [Reject]
              | Approve
              v
Channel -> published post + "Sent by: @username" (or "Автор: @username")
```

## Features

- **Text posts**, **single photo + caption**, and **photo albums** (up to 10 photos, caption on the first one).
- **Preview first**: the user sees exactly how the post will look (credit line included) before submitting.
- **Admin approval** with inline buttons. Multiple admins are supported: the first decision wins and every admin's message is updated.
- **Credit line** at the bottom of the published post: `Sent by: @username` (or `Автор: @username` in Russian), or a `tg://user?id=...` link with the display name for users without a username.
- **English and Russian**: the bot detects the language from Telegram's `language_code` (`ru*` gets Russian, everyone else English). Any user can override it with `/language en` or `/language ru`. The credit line is written in the submitter's language, and admin review messages use each admin's language.
- **No emojis** anywhere in the bot's messages or buttons.
- **Safe formatting**: user text is HTML-escaped, so `<`, `>`, `&` cannot break the post or inject markup. Newlines and links are kept; Telegram shows its normal link preview for the first link (e.g. an OLX ad).
- **Limits checked up front** (including the credit line): 4096 characters for text posts, 1024 for photo captions.
- **Persistence** in a small JSON file: pending suggestions survive bot restarts and admin buttons keep working. Users can check statuses with `/my`.
- **Failure handling**:
  - If the bot fails to post to the channel (not an admin, wrong channel ID, caption too long, ...), the suggestion stays pending, the admin gets the exact error in DM and can simply press Approve again.
  - If no admin could be reached (nobody started the bot), the submission is rolled back and the user can retry.
  - Max 5 pending suggestions per user to prevent spam.

## Setup (manual run)

### 1. Requirements

- Rust 1.85+ (edition 2024) and a C linker (`cc`, e.g. `gcc`). On NixOS: `nix-shell -p gcc --run 'cargo build --release'` or use the flake (see below).

### 2. Create the bot

1. Open [@BotFather](https://t.me/BotFather) in Telegram, send `/newbot`, choose a name and username.
2. Copy the token (looks like `123456789:AA...`).

### 3. Prepare the channel

1. Add your bot to the channel as an **admin** and enable the **Post messages** permission.
2. Note the channel reference:
   - Public channel: `@my_channel` (or `https://t.me/my_channel` or just `my_channel`).
   - Private channel: its numeric ID, like `-1001234567890`. To find it, forward a channel message to [@RawDataBot](https://t.me/RawDataBot), or stop the bot, post something in the channel and open `https://api.telegram.org/bot<BOT_TOKEN>/getUpdates` and look for `"chat":{"id":-100...}`.

### 4. Configure

```bash
cp .env.example .env
```

Edit `.env`:

| Variable | Required | Description |
| --- | --- | --- |
| `BOT_TOKEN` | yes | Token from @BotFather. |
| `CHANNEL_ID` | yes | `@public_channel` or numeric `-100...` for a private channel. |
| `ADMIN_IDS` | later | Comma-separated numeric Telegram user IDs allowed to approve/reject. Can be left empty for the first run. |
| `DATA_FILE` | no | Where suggestions are stored. Default: `data/submissions.json`. |

Real environment variables override values from `.env`.

### 5. Build and run

```bash
cargo run --release
```

On first start with an empty `ADMIN_IDS` the bot logs a warning but runs normally.

### 6. Register yourself as admin

1. Open a private chat with your bot and press **Start** (the bot must be able to DM you!).
2. Send `/id`; the bot replies with your numeric Telegram user ID.
3. Put that number into `ADMIN_IDS` in `.env` and restart the bot.
4. You should see `Admins: {…}` in the log.

If you use several admins, **every admin must press Start in the bot**: Telegram does not let bots message people who never started them.

### 7. Test it

From your own account (or another one) send the bot a text post or a photo with a caption:

1. The bot replies with a preview and `Submit for review` / `Cancel` buttons.
2. Press **Submit**: every admin gets a copy of the post plus `Approve & post` / `Reject` buttons.
3. Press **Approve & post**: the post appears in the channel with `Sent by: ...`, and the submitter gets a confirmation DM.

## Run on NixOS (flake)

`flake.nix` provides:

- `packages.default` (`olxbuds`) and `apps.default`
- `devShells.default` (Rust toolchain)
- `overlays.default`
- `nixosModules.default` (`services.olxbuds`), which runs the bot as a hardened systemd service with its own system user and `/var/lib/olxbuds` state directory.

### 1. Copy the project to the VPS

Copy the project directory to the VPS, **without** `.env`, `data/`, `bot.log` or `target/` (configuration on the VPS lives in `/etc/olxbuds.env` instead):

```bash
rsync -av --exclude target --exclude .env --exclude data --exclude 'bot.log*' --exclude bot.pid \
  ./ root@YOUR_VPS:/root/olxbuds/
```

Use it as a flake input with `path:/root/olxbuds` (or push it to a git repository and use `git+https://...` / `github:user/repo`).

### 2. Create the secret environment file

`environmentFile` must be a plain absolute path string, not a Nix path, so the token never ends up in `/nix/store`:

```bash
sudo install -m 600 -o root -g root /dev/null /etc/olxbuds.env
sudo nano /etc/olxbuds.env
```

Contents:

```env
BOT_TOKEN=123456789:AA...
CHANNEL_ID=@my_channel
ADMIN_IDS=111111111
```

`DATA_FILE` is set automatically to `/var/lib/olxbuds/submissions.json` by the module, so don't set it in the env file.

### 3. Import the module in your NixOS configuration

`/etc/nixos/flake.nix`:

```nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    olxbuds.url = "path:/root/olxbuds";
  };

  outputs = { self, nixpkgs, olxbuds, ... }: {
    nixosConfigurations.vps = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ./configuration.nix
        olxbuds.nixosModules.default
        {
          services.olxbuds = {
            enable = true;
            environmentFile = "/etc/olxbuds.env";
          };
        }
      ];
    };
  };
}
```

Then:

```bash
sudo nixos-rebuild switch --flake /etc/nixos#vps
```

### 4. Operate it

```bash
systemctl status olxbuds          # service state
journalctl -u olxbuds -f          # live logs
sudo systemctl restart olxbuds    # after editing /etc/olxbuds.env
```

After the first start with `ADMIN_IDS` empty, message the bot `/id` on Telegram, put the number into `/etc/olxbuds.env`, and run `sudo systemctl restart olxbuds`.

Module options (`services.olxbuds.*`):

| Option | Default | Description |
| --- | --- | --- |
| `enable` | `false` | Enable the bot service. |
| `package` | flake's `olxbuds` package | Package to run. |
| `environmentFile` | (required) | Host path (string) to the KEY=VALUE env file, e.g. `/etc/olxbuds.env`. |
| `extraEnvironment` | `{}` | Extra environment variables, e.g. `{ RUST_LOG = "debug"; }`. |
| `user` | `"olxbuds"` | System user; created automatically while left at the default. |
| `group` | `"olxbuds"` | System group; created automatically while left at the default. |

The service runs with `ProtectSystem=strict`, `NoNewPrivileges`, a restricted syscall/address-family set and its state in `/var/lib/olxbuds` (`StateDirectory=olxbuds`). `RUST_LOG=info` and `DATA_FILE=/var/lib/olxbuds/submissions.json` are set by the module.

To update after changing the source: refresh the flake input (`nix flake update olxbuds` in `/etc/nixos`, or re-copy the directory if using `path:`) and rebuild.

## Bot commands

| Command | Who | What it does |
| --- | --- | --- |
| `/start`, `/help` | everyone | Explains how to submit a post. |
| `/cancel` | everyone | Cancels all previews waiting for confirmation in your DM. |
| `/my` | everyone | Shows the status of your last 5 suggestions. |
| `/language en\|ru` | everyone | Shows or changes the bot language for that user. Without an argument it shows the current language. |
| `/id` | everyone | Shows your numeric Telegram user ID (for `ADMIN_IDS`). |

## Good to know

- **Language**: auto-detected from Telegram (`ru*` -> Russian, otherwise English). `/language en` or `/language ru` stores an explicit per-user choice in the data file. The command menu is registered in both languages (`ru` clients get the Russian menu). Users can still write posts in any language; only the bot interface and the credit line are translated.
- **Photo captions** are limited to 1024 characters **including** the credit line (~12-25 characters), text posts to 4096. The bot tells the user how many characters to shorten.
- **Albums** are collected for ~1.5 seconds after the last photo arrives; the caption is taken from the first photo that has one. If no caption was sent, the user is asked to resend the album with a caption on the first photo.
- Only **text** and **photos** are accepted. Videos, documents, stickers, etc. get a short hint.
- **Previews** (before pressing Submit) live in memory: if the bot restarts before the user submits, the preview buttons say the preview expired; the user just sends the post again. Submitted suggestions, language choices and admin buttons are persisted, so those keep working across restarts.
- **Mentions**: if the submitter has a Telegram username, the post says `Sent by: @username` (Russian: `Автор: @username`, clickable). Without a username, the display name is linked as `tg://user?id=<id>`; Telegram may not make that link clickable inside a channel unless the user is a member, but the name is always shown.
- **Channel errors**: if pressing Approve shows "Couldn't post to the channel", read the DM from the bot; it contains Telegram's error. Usual causes: the bot is not an admin in the channel, lacks the "Post messages" permission, or `CHANNEL_ID` is wrong (private channels must use the `-100...` ID, not an invite link).
- **Do not share `.env`** or `/etc/olxbuds.env`: they contain your bot token. `.env`, `data/`, `bot.log`, `bot.pid` and `target/` are in `.gitignore`. The flake package only copies `Cargo.toml`, `Cargo.lock` and `src/` into the build, so a local `.env` is never included in the build.

## Development

```bash
cargo test     # unit tests (i18n, parsing, rendering, store)
cargo build    # debug binary in target/debug/olxbuds
cargo run      # run with .env

nix build      # build the package (runs the test suite)
nix develop    # shell with cargo, rustc, rustfmt, clippy
```

Project layout:

| File | Purpose |
| --- | --- |
| `src/main.rs` | Startup: config, store, Telegram connection, dispatcher. |
| `src/config.rs` | `.env`/environment parsing, channel ID parsing, admin list. |
| `src/i18n.rs` | English and Russian message texts, language detection, command menus. |
| `src/store.rs` | JSON-file persistence of suggestions, statuses and language preferences. |
| `src/post.rs` | Credit line, HTML escaping, post rendering, length checks, sending posts/albums. |
| `src/bot.rs` | Update handlers: commands, preview drafts, album buffering, callbacks, admin review flow. |
| `flake.nix` | Package, dev shell, overlay and the NixOS module (`services.olxbuds`). |
