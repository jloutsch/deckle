# Deckle in a container

The Daily on a home server: a small Linux container that builds your paper every morning and
emails it to your Kindle, with nothing running on your Mac or PC. The Deckle app runs in your
browser on port 8080 ([below](#the-web-app)). This page covers Docker,
Docker Compose and Unraid. [docs/daily.md](daily.md) has every setting; this page is only what
differs in the container.

## What it does and doesn't do

- **Does:** the whole Daily. Sources, sections, the front page, the puzzle, the Morgue, your saved
  reading (the bookmarklet and the Inbox folder), and export folders. The paper is built on the
  schedule you set.
- **The app in a browser.** The same app as on the desktop, served on port 8080 behind a
  password. Without the password it stays off and the Daily runs on its own.
- **Kindle, by email only.** A container has no USB Kindle, so the paper reaches a Kindle through
  [Email to Kindle](daily.md#email-to-kindle-opt-in). It builds without Kindle Previewer.
- **Kindle books with the built-in converter (beta).** Kindle Previewer only runs on Mac and
  Windows, so books are made into Kindle books (KFX) in the container by Deckle's
  [built-in converter](books.md#the-built-in-converter-beta), and each says so on its row. Its
  copy of the paper shows the weather strip a line a day. Comics and fixed-layout EPUBs for a
  Kindle need Previewer: each fails on its own with that reason, and the other books still go.
- **No keychain.** Passwords come from environment variables (below).

## Quick start

Copy [`docker/compose.example.yml`](../docker/compose.example.yml) to `compose.yml`, set `TZ`,
the two paths and `DECKLE_WEB_PASSWORD`, then:

```sh
docker compose up -d
docker compose logs deckle
```

Open `http://<server>:8080` and log in with that password.

The image is `ghcr.io/casavargas/deckle`. `:latest` is the newest published release; `:<version>`
(for example `:0.16.1`, no leading `v`) pins one.

| Setting | Default | |
|---|---|---|
| `PUID`, `PGID` | `99`, `100` | The user and group files are written as. Unraid's `nobody:users`. |
| `TZ` | `UTC` | Papers print on this zone's clock. Use a name like `America/New_York`. |
| `DECKLE_WEB_PASSWORD` | unset | The web UI's password. Unset, the web UI stays off ([below](#the-web-app)). |
| `DECKLE_WEB_AUTH` | unset | `none`: no login, only behind a proxy that logs you in ([below](#no-login-behind-a-proxy)). |
| `DECKLE_WEB_PORT` | `8080` | The web UI's port inside the container. |
| `DECKLE_WEB_BIND` | `0.0.0.0` | The address the web UI listens on inside the container. Outside the image the default is `127.0.0.1`. |
| `DECKLE_WEB_ROOTS` | unset | More folders for the web UI's file picker, `:`-separated ([below](#files-uploads-and-downloads)). |
| `DECKLE_WEB_TRUSTED_PROXIES` | unset | Your reverse proxy's address or range, `,`-separated, so logins are counted per client ([below](#the-password)). |
| `DECKLE_WEB_HOSTS` | unset | Public host names you reach the web UI under, `,`-separated ([below](#the-names-it-answers-to)). |
| `DECKLE_SMTP_PASSWORD` | unset | The password for `[email]`. |
| `DECKLE_SITE_PASSWORD_<SITE>` | unset | A paper you subscribe to ([below](#email-to-kindle-and-passwords)). |
| `DECKLE_BOOKMARKLET_URL` | unset | The address your browser reaches the bookmarklet at ([below](#the-bookmarklet-over-your-network)). |
| `DECKLE_READER_SERVER_URL` | unset | The address your e-readers reach the reader server at, shown in the app ([below](#koreader-over-wi-fi)). |

| Folder | Holds |
|---|---|
| `/config` | `deckle/digest.toml`, papers, state |
| `/data` | `Deckle/`: the Morgue, the Inbox, export folders |

Port `8080` is the web UI. Port `47219` is the bookmarklet's listener; publish it only if you
use the bookmarklet. Port `47220` is the reader server; publish it only if you turn it on.

With plain `docker run`, add `--stop-timeout 90`. A running edition gets up to 60 seconds to
finish when the container stops; the compose file's `stop_grace_period: 90s` covers that and
the watcher's shutdown.

The entrypoint sets the time zone, creates the `PUID`/`PGID` user, and runs Deckle as that user;
`docker exec deckle deckle …` and Unraid's console run it as that user too.
It changes the owner of the top of `/config` and `/data`, and only when it differs. If you change
`PUID` or `PGID` on an existing install, `chown -R` the folders yourself.

## Unraid

In the **Apps** tab, search for **Deckle** and install it. The template maps `/config` to
`/mnt/user/appdata/deckle` and `/data` to `/mnt/user/deckle`, sets `PUID` 99 and `PGID` 100, and
gives the stop timeout. Pick your `TZ`, set the web UI password and, for email, fill in the masked
email password field. The WebUI menu item opens the app on port 8080. The ports for the
bookmarklet, KOReader over Wi-Fi and KOReader's calibre connection are under **Show more
settings**.

The template is edited here, in [`docker/unraid/deckle.xml`](../docker/unraid/deckle.xml), and
copied to [CasaVargas/deckle-unraid](https://github.com/CasaVargas/deckle-unraid), the repository
Community Applications reads.

## First start

The first start writes a starter `/config/deckle/digest.toml` and says so in the log:

```
deckle-entrypoint: wrote a starter /config/deckle/digest.toml — edit it, then restart
```

Edit it (your place, feeds, the `[schedule]` time, `[email]`) in the web UI's Daily tab, or the
file and then restart the container. Its settings are the same as the desktop app's
([daily.md](daily.md)). Papers and the Morgue go under
`/data/Deckle/` unless you point them elsewhere.

## The schedule and catch-up

The container's command, `deckle serve`, runs the web UI and `deckle digest daemon` together.
The daemon is a clock for the container, where there's no launchd or Task Scheduler. A paper prints at its `[schedule] at`, on time to within 15
minutes, at any hour.

If the container was down at press time, it catches up a missed edition after a restart, but only
before 12:00 local time, and never sends a second copy of a paper it already printed.

A paper that fails is tried again every 15 minutes, until noon or for six hours after its press
time, whichever is later. A paper whose press time comes while another paper is still building
prints when that build finishes, within the same six hours.

Change the time without editing the file by hand:

```sh
docker exec deckle deckle digest schedule --at 05:30
docker exec deckle deckle digest schedule --off
docker exec deckle deckle digest stop        # skip the next paper; --undo restarts the presses
```

`schedule` edits `digest.toml` and the daemon picks the change up within a minute. Nothing is
installed in the container.

Start-up also lists any configured path that can't exist in the container, such as a Mac or
Windows folder. The paper still builds; fix the line in `digest.toml`.

## Email to Kindle and passwords

Follow [Email to Kindle](daily.md#email-to-kindle-opt-in) for the `[email]` block and for adding
the `from` address to Amazon's Approved Personal Document E-mail List. The one difference is the
password. The container never uses a keychain, so:

- Put the SMTP password in `DECKLE_SMTP_PASSWORD`.
- `deckle digest email password` and `deckle digest subscribe` refuse to store a password in the
  container and name the variable to set.
- For a [paper you subscribe to](daily.md#papers-you-subscribe-to), add the `[[subscriptions]]`
  block to `digest.toml` by hand, and set `DECKLE_SITE_PASSWORD_<SITE>`. The name is the site in
  capitals with every other character turned into `_`: `gazette.example` is
  `DECKLE_SITE_PASSWORD_GAZETTE_EXAMPLE`.

`docker exec deckle deckle digest email test` sends the test page.

## The web app

The app you know from the desktop, in a browser: the Daily, the Cookbook, the library and its
books. Set `DECKLE_WEB_PASSWORD` and open `http://<server>:8080`. The log says

```
web UI on http://0.0.0.0:8080
```

Without a password the log says `web UI off: …` and why, and the daemon runs as before. An
install set up before the web UI keeps working with no change.

### The password

There are no user accounts: one password logs you in. Use 12 or more characters; a shorter one
works, with a warning in the log. A login lasts 30 days in that browser, but logins are kept in
memory, so restarting the container logs everyone out. Five wrong passwords from one address
are free; after that the address waits 1 s, then 2, 4, … up to five minutes, and gets "too many
failed logins from here" meanwhile. Someone guessing from another address never keeps you out.
Failed logins are logged with the address they came from.

Behind a reverse proxy, every login comes from the proxy's address, so one wrong guess from
anywhere would slow everyone's. Set `DECKLE_WEB_TRUSTED_PROXIES` to the proxy's address (or
range, e.g. `172.18.0.5` or `10.0.0.0/24`) and Deckle counts each client by the address the
proxy puts in `X-Forwarded-For`. List only your proxies: not a whole Docker network, where a
client connecting directly can appear as the network's gateway. Without the setting the header
is ignored, and the log says so once when it sees one.

The web UI speaks plain HTTP. For anything beyond your home network, put it behind a reverse
proxy with TLS (Traefik, Caddy, nginx, Nginx Proxy Manager, Unraid's SWAG); the login cookie is
marked `Secure` when the proxy sends `X-Forwarded-Proto: https`. Live progress comes over a
Server-Sent Events stream, `/api/events`, sent with `X-Accel-Buffering: no` so nginx-based proxies
(Nginx Proxy Manager, SWAG) pass it through as it arrives; any other proxy must not buffer it.

### No login, behind a proxy

`DECKLE_WEB_AUTH=none` turns the login off, for a proxy that does its own (Authelia, Authentik,
an SSO the proxy enforces). Only then: never publish the port directly, and let only the proxy
reach it.

### The names it answers to

The web UI answers to an IP address, `localhost`, a name without a dot (`tower`), and names
ending `.local`, `.home.arpa`, `.internal` or `.localhost` (`tower.local`). Any other name gets
"this server doesn't answer to that host name", because a web page you visit could otherwise
point a name it owns at your server and drive it (DNS rebinding). With a password this is
checked at login only; with `DECKLE_WEB_AUTH=none`, on every request.

If you reach it under a public name, such as `books.example.com` through a proxy that passes the
name on, list it: `DECKLE_WEB_HOSTS=books.example.com`. A proxy that sends its own internal name
or address instead (nginx's default) needs nothing.

### What's off in the container

These stay visible in the app, each with a one-line reason:

- **Comics and fixed-layout EPUBs for a Kindle** need Kindle Previewer, which only runs on Mac
  and Windows. Other Kindle books are made by the built-in converter (beta).
- **The Devices tab** needs an e-reader plugged in. Passing a USB device through to the
  container is best-effort; email the paper instead.
- **Password fields that would use a keychain**: set the environment variables
  ([below](#email-to-kindle-and-passwords)).
- **Show in folder**: there's no file manager to open. Download the file instead.
- **In-app updates**: pull a newer image tag and recreate the container.
- **Choosing programs**: the web app can't change which Kindle Previewer or calibredb the server
  runs. Set `previewer_path` in `/config/deckle/settings.json` or `calibredb` in
  `/config/deckle/calibre-writeback.json`; both are found by themselves when unset.

### Files, uploads and downloads

The file picker shows the server's folders, not your computer's: `/config`, `/data`, and any
folders in `DECKLE_WEB_ROOTS`, separated by `:` (paths inside the container, so mount them
first, e.g. `-v /mnt/user/books:/books` and `DECKLE_WEB_ROOTS=/books`). Nothing outside them is
shown or served, and nothing the web app does reads, writes or deletes outside them: a book, a
folder to send to, a backup, the Inbox, the Morgue, an export folder, the library. A folder saved
before (or typed into a config file) that lies outside stops working in the web app, and the log
names the setting; the desktop app is unchanged. The web app never writes into Deckle's own
settings folder, `/config/deckle`.

A file you upload from your computer lands in `/data/Deckle/Uploads/<id>/<name>`, up to 512 MiB
each. Uploads aren't cleaned up automatically: delete old ones from `/data/Deckle/Uploads` when
you no longer need them. Anything the app "saves" is written to `/data/Deckle/Exports` and
downloaded to your browser.

## The bookmarklet over your network

Copy the bookmarklet from `docker exec deckle deckle save --bookmarklet`, from the web app
(the Daily tab's Reading room shows it as a button to drag), or from the desktop app. `docker exec
deckle deckle save --bookmarklet --page > bookmarklets.html` writes the install page instead. By default it points at `127.0.0.1:47219`, which is your own computer, not the server. To
use it from another machine:

1. Publish the port (`"47219:47219"` in compose).
2. Set `DECKLE_BOOKMARKLET_URL` to the address your browser uses. It must be a bare origin,
   `scheme://host[:port]`: no path and no trailing slash. For example `http://tower.local:47219`.
3. Copy the bookmarklet again, so it carries that address.

The token is still required. Anyone on your network who has it can add to tomorrow's paper, so
don't expose the port to the internet.

A browser may block a call to an `http://` address from an `https://` page. If saving from some
sites fails that way, put the listener behind a reverse proxy with TLS and set
`DECKLE_BOOKMARKLET_URL` to its `https://` address. Or skip the bookmarklet and drop links
(`.webloc`, `.url`, `.txt`) and saved pages into `/data/Deckle/Inbox`.

## KOReader over Wi-Fi

Turn on **KOReader over Wi-Fi** in the Daily tab's Delivery (or `[reader_server] enabled = true`)
and set its password there or with `docker exec deckle deckle reader-server password`. Then:

1. Publish the port (`"47220:47220"` in compose).
2. Set `DECKLE_READER_SERVER_URL` to the address your e-readers use, e.g.
   `http://tower.local:47220`, so the app shows URLs that work. Inside the container Deckle only
   sees its own address.

It's plain HTTP, meant for your home network or Tailscale. Don't expose the port to the internet.

## KOReader's calibre connection

Turn on **KOReader's calibre connection** in Delivery (or `[wireless] enabled = true`), and send
books from Settings → KOReader or `docker exec deckle deckle wireless queue any /books/dune.epub`.

- Publish its port (`"9090:9090"` in compose). On the reader, Tools → calibre → Wireless
  settings → Server address: the server's own address and `9090`. The app shows the
  container's address, which the reader can't reach.
- A reader finds calibre by a UDP broadcast, and broadcasts don't cross Docker's default
  network. To have readers find Deckle by themselves, run the container with
  `network_mode: host` (and drop the `ports:` list).
- Only readers on your home network are answered: through Docker that is the bridge's address,
  which is private, so publish the port on your LAN only.

## Moving from the desktop app

1. Copy the desktop's config folder (the one holding `digest.toml`; `deckle digest init` prints
   its path, and on a Mac it's `~/Library/Application Support/deckle`) to `/config/deckle`.
   Copy over SMB, or after copying from a root shell run `chown -R 99:100` (your `PUID:PGID`)
   on what you copied, so the container's user can write it.
2. Start the container and read the log. It lists each configured path that can't exist there.
   Re-point each one at `/data/…`.
3. Move passwords into environment variables.
4. So two installs never print or claim the same paper, turn off **Fresh-paper requests**
   (Delivery → Bundle export) on the desktop and stop its schedule: `deckle digest schedule --off`.

Mount your old Morgue under `/data/Deckle` if you want the history.

## The AI editor, with Ollama beside it

The Daily's optional editor (`[llm]` in `digest.toml`; see the README) can run on a model in
a second container, so nothing leaves your server. The compose file carries an `ollama`
service behind the `ai` profile, and `DECKLE_OLLAMA_URL` already points Deckle at it:

```sh
docker compose --profile ai up -d
```

Then in the web app choose **Settings → AI → On the server**: the checklist finds Ollama,
**Download** pulls the model into the `./ollama` folder, and **Try it** proves it answers. Every
paper with the editor on follows that choice. The same from the shell:

```sh
docker compose exec deckle deckle llm pull     # qwen3:4b, about 2.6 GB
docker compose exec deckle deckle llm check    # running, installed, answers
```

A paper that should use a different service names it in its own table (`provider`, `model`,
`endpoint` under `[llm]`). A CPU-only server builds the paper's edit in a few minutes; a GPU
passed to the `ollama` service (see Ollama's image notes) in well under one. The model stays
in `./ollama` across updates. `DECKLE_OLLAMA_URL` (or an `OLLAMA_HOST` that is a URL) is where
Deckle looks whenever the setting leaves the address blank.

## Linux without Docker

The release has `deckle-<version>-x86_64-unknown-linux-gnu.tar.gz` and
`deckle-<version>-aarch64-unknown-linux-gnu.tar.gz`: the command line, with PDFium beside it.
They need glibc 2.35 or newer (Ubuntu 22.04, Debian 12) and `libdbus-1-3`. Run
`deckle digest daemon` under your own supervisor, with `DECKLE_DAEMON=1` set so it behaves as
the container does. Kindle book conversion is still unavailable. The web UI comes only with the
image.
Set `DECKLE_BOOKMARKLET_BIND=0.0.0.0` to reach the bookmarklet over your network. `TZ` sets the
daemon's clock.
