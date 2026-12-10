// SPDX-License-Identifier: GPL-3.0-or-later
//! The bookmarklet (save-to-paper design §4): `deckle digest watch` listens on
//! `127.0.0.1:47219` by default; the bookmarklet opens `/save?url=…&title=…` in a small popup,
//! which avoids the browser's mixed-content and CORS rules. That page, on the listener's own
//! origin, shows what would be saved and saves it only when its **Save** is pressed, with a
//! `POST` that carries the token and Deckle's own `Origin` (bookmarklet confirm design,
//! `docs/superpowers/specs/2026-11-13-bookmarklet-confirm-design.md`). The bookmarklet itself
//! carries no token: it runs inside the page it's clicked on, which could read it.
//!
//! A second bookmarklet, **Save recipe**, carries the recipe from the page you're looking at
//! (cookbook design §8.3, amended): the page's recipe data travels in the fragment of a popup
//! at `/recipe`, whose own script POSTs it back to this listener, and the listener writes a
//! saved page into the Inbox's `Recipes/` folder. So a site that refuses apps (bot protection)
//! still works, and the listener never waits on the network. A page with no recipe data falls
//! back to `/save?…&kind=recipe`, a `.url` link file the Inbox scan fetches.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::esc;
use crate::inbox::free_name;
use crate::reading::{Added, ReadingQueue};
use crate::sources::feeds::host;
use crate::sources::reading::slug;

pub const PORT: u16 = 47219;

/// What the bookmarklets and the origin check use when `DECKLE_BOOKMARKLET_URL` is unset.
fn loopback_origin() -> String {
    format!("http://127.0.0.1:{PORT}")
}

/// The address the listener binds: `DECKLE_BOOKMARKLET_BIND`, else loopback only. A container
/// sets `0.0.0.0`; nothing else ever exposes the listener beyond this machine.
pub fn bind_address() -> String {
    bind_from(std::env::var("DECKLE_BOOKMARKLET_BIND").ok().as_deref())
}

fn bind_from(var: Option<&str>) -> String {
    match var.map(str::trim) {
        Some(b) if !b.is_empty() => b.to_owned(),
        _ => "127.0.0.1".to_owned(),
    }
}

/// The public origin the bookmarklets talk to: `DECKLE_BOOKMARKLET_URL` (e.g.
/// `https://deckle.home.lan`) without a trailing `/`, else `http://127.0.0.1:47219`.
pub fn origin() -> String {
    origin_from(std::env::var("DECKLE_BOOKMARKLET_URL").ok().as_deref())
}

fn origin_from(var: Option<&str>) -> String {
    match var.map(|u| u.trim().trim_end_matches('/')) {
        Some(u) if !u.is_empty() => u.to_owned(),
        _ => loopback_origin(),
    }
}

/// The origins the `/recipe` POST accepts: the public one, and loopback so setting the URL
/// doesn't lock out local use. The token check is separate and always applies.
fn accepted_origins(public: &str) -> Vec<String> {
    let mut v = vec![public.to_owned()];
    if public != loopback_origin() {
        v.push(loopback_origin());
    }
    v
}

/// The token in `bookmarklet.token` in `dir`, created on first use: 32 hex characters, private
/// to the owner (0600).
///
/// A file that is there but isn't a token, or can't be read, is an error naming it and is
/// never replaced: a new token would break every installed bookmarklet. Only a missing file
/// gets a new token, made whole beside it and linked into place only if still missing, then
/// read back, so two processes starting together end with the same one.
pub fn token(dir: &Path) -> std::io::Result<String> {
    token_with(dir, |from, to| std::fs::hard_link(from, to))
}

/// [`token`] with the hard-link step passed in, so a test can be a file system without them.
fn token_with(
    dir: &Path,
    link: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<String> {
    let path = dir.join("bookmarklet.token");
    let read = || {
        // Another process may have made the file and not written it yet (the create-new step
        // below): an empty file is read again for up to 200 ms before it counts as damaged.
        for _ in 0..10 {
            match std::fs::metadata(&path) {
                Ok(m) if m.len() == 0 => std::thread::sleep(std::time::Duration::from_millis(20)),
                _ => break,
            }
        }
        deckle_core::state_file::read_with(&path, |text| {
            let t = text.trim();
            if t.len() == 32 && t.chars().all(|c| c.is_ascii_hexdigit()) {
                Ok(t.to_owned())
            } else {
                Err("not 32 hex characters".to_owned())
            }
        })
        .map_err(|e| {
            std::io::Error::other(format!(
                "{e} Deleting it makes a new token; every bookmarklet already installed must \
                 then be installed again."
            ))
        })
    };
    if let Some(t) = read()? {
        make_private(&path);
        return Ok(t);
    }
    std::fs::create_dir_all(dir)?;
    let t = format!("{:032x}", rand::random::<u128>());
    // Unique per call, so two threads of one process don't share a temp file.
    let tmp = dir.join(format!(
        ".bookmarklet.token.{}.{:016x}.tmp",
        std::process::id(),
        rand::random::<u64>()
    ));
    write_private(&tmp, t.as_bytes(), false)?;
    let linked = link(&tmp, &path);
    let _ = std::fs::remove_file(&tmp);
    match linked {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        // No hard links on this file system: make the final name only if it is still missing.
        // Another process may read it between the create and the write; it then says so.
        Err(_) => match write_private(&path, t.as_bytes(), true) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        },
    }
    read()?.ok_or_else(|| std::io::Error::other(format!("{}: not made", path.display())))
}

/// An older token readable by others is made owner-only. A failure leaves it as it was.
fn make_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = std::fs::metadata(path)
            && m.permissions().mode() & 0o077 != 0
        {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// `bytes` to `path`, 0600, synced; with `new`, only when `path` doesn't exist yet.
fn write_private(path: &Path, bytes: &[u8], new: bool) -> std::io::Result<()> {
    use std::io::Write;
    write_private_with(path, new, |f| {
        f.write_all(bytes)?;
        f.sync_all()
    })
}

/// [`write_private`] with the write passed in, so a test can make it fail.
fn write_private_with(
    path: &Path,
    new: bool,
    write: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut open = std::fs::OpenOptions::new();
    open.write(true);
    if new {
        open.create_new(true);
    } else {
        open.create(true).truncate(true);
    }
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let mut f = open.open(path)?;
    let written = write(&mut f);
    // A file this call made and couldn't fill is removed, so no empty token is left behind.
    if new && written.is_err() {
        drop(f);
        let _ = std::fs::remove_file(path);
    }
    written
}

/// The popup script. It carries no token: the page it runs in could read it.
fn script(origin: &str) -> String {
    format!(
        "javascript:(()=>{{window.open('{origin}/save?url='+\
         encodeURIComponent(location.href)+'&title='+encodeURIComponent(document.title),\
         'deckle','width=420,height=240')}})()"
    )
}

/// The bookmarklet to drag to the bookmarks bar.
pub fn javascript() -> String {
    script(&origin())
}

/// **Save recipe**: the page's `ld+json` blocks that mention `Recipe`, with its address, title,
/// canonical, `og:image` and `og:site_name`, as JSON in the fragment of a `/recipe` popup.
/// Nothing else leaves the page. With no such block, the address alone (`kind=recipe`).
pub fn recipe_javascript() -> String {
    recipe_script(&origin())
}

fn recipe_script(origin: &str) -> String {
    format!(
        "javascript:(()=>{{const q=s=>document.querySelector(s),u=encodeURIComponent,\
         o='{origin}',b=[...document.querySelectorAll('script[type=\"application/ld+json\"]')]\
         .map(s=>s.textContent).filter(t=>t.includes('Recipe'));\
         window.open(b.length?o+'/recipe\\x23'+u(JSON.stringify({{url:location.href,\
         title:document.title,canonical:(q('link[rel=canonical]')||{{}}).href||'',\
         image:(q('meta[property=\"og:image\"]')||{{}}).content||'',\
         site:(q('meta[property=\"og:site_name\"]')||{{}}).content||'',blocks:b}})):\
         o+'/save?kind=recipe&url='+u(location.href)+'&title='+u(document.title),\
         'deckle','width=420,height=240')}})()"
    )
}

/// The install page (welcome design §4.2): both bookmarklets as real links to drag to the
/// bookmarks bar, how to show the bar in each browser (the one the page is open in picked out),
/// and *Copy* for a browser that won't take a drag. The desktop app writes it to a file and
/// opens it; like the bookmarklets, it carries no token.
pub fn install_page() -> String {
    install_page_with(&javascript(), &recipe_javascript())
}

fn install_page_with(paper: &str, recipe: &str) -> String {
    // Save recipe quotes its selectors, so each goes into its attribute escaped.
    let (paper, recipe) = (esc(paper), esc(recipe));
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>Deckle bookmarklets</title>\
         <style>body{{font:17px/1.5 Georgia,serif;margin:0;color:#1f1b16;background:#f6f3ee}}\
         main{{max-width:560px;margin:0 auto;padding:48px 24px}}\
         h1{{font-size:26px;margin:0 0 6px}}h2{{font-size:17px;margin:28px 0 6px}}\
         p{{margin:0 0 12px}}.muted{{color:#7a7169}}.small{{font-size:14px}}\
         .row{{display:flex;align-items:center;gap:14px;margin:14px 0 6px}}\
         a.bm{{display:inline-block;padding:9px 18px;border-radius:9px;background:#b5533c;\
         color:#fff;font-weight:700;text-decoration:none;cursor:grab;user-select:none}}\
         a.bm:active{{cursor:grabbing}}\
         button{{font:inherit;font-size:14px;padding:4px 12px;border:1px solid #d9d2c7;\
         border-radius:8px;background:#fffdf9;color:#1f1b16;cursor:pointer}}\
         ol{{padding-left:20px}}li{{margin:4px 0}}li.you{{font-weight:700}}\
         li.you::after{{content:\" \\2190  this browser\";font-weight:400;color:#7a7169}}\
         </style></head><body><main>\
         <h1>Deckle's bookmarklets</h1>\
         <p class=\"muted\">Drag each button to your bookmarks bar. They work while Deckle's \
         morning schedule is on.</p>\
         <h2>Save to paper</h2>\
         <p>On any article, click it: the story is in tomorrow's paper, whole, with its photos.</p>\
         <div class=\"row\"><a class=\"bm\" href=\"{paper}\" onclick=\"return false\">Save to paper</a>\
         <button data-copy=\"{paper}\">Copy</button></div>\
         <h2>Save recipe</h2>\
         <p>On a recipe page, click it: the recipe goes to your cookbook, taken from the page \
         you're looking at.</p>\
         <div class=\"row\"><a class=\"bm\" href=\"{recipe}\" onclick=\"return false\">Save recipe</a>\
         <button data-copy=\"{recipe}\">Copy</button></div>\
         <h2>Can't see your bookmarks bar?</h2>\
         <ol>\
         <li id=\"safari\">Safari: View &rarr; Show Favorites Bar (&#8679;&#8984;B).</li>\
         <li id=\"chrome\">Chrome and Edge: View &rarr; Always Show Bookmarks Bar \
         (&#8679;&#8984;B on a Mac, Ctrl+Shift+B on Windows).</li>\
         <li id=\"firefox\">Firefox: right-click the toolbar &rarr; Bookmarks Toolbar &rarr; Always Show.</li>\
         </ol>\
         <p class=\"muted small\">If a drag won't take, Copy one, make a new bookmark and paste it \
         as the address. Each sends only the page's address and title to Deckle on this computer, \
         never its contents.</p>\
         </main><script>\
         const ua=navigator.userAgent,id=/Firefox\\//.test(ua)?'firefox':/Chrome\\/|Edg\\//.test(ua)?'chrome':\
         /Safari\\//.test(ua)?'safari':'';if(id)document.getElementById(id).className='you';\
         for(const b of document.querySelectorAll('button[data-copy]'))b.onclick=()=>\
         navigator.clipboard.writeText(b.dataset.copy).then(()=>{{b.textContent='Copied';\
         setTimeout(()=>b.textContent='Copy',2000)}});\
         </script></body></html>"
    )
}

/// The most a carried recipe may weigh, and the most blocks it may bring.
const MAX_CARRIED: usize = 4 * 1024 * 1024;
const MAX_BLOCKS: usize = 20;

/// What **Save recipe** carries from the page (all but `url` may be empty).
#[derive(serde::Deserialize)]
struct Carried {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    canonical: String,
    #[serde(default)]
    image: String,
    #[serde(default)]
    site: String,
    #[serde(default)]
    blocks: Vec<String>,
}

/// An address Deckle can keep: `http(s)`, no control characters (a line break would smuggle a
/// second address into a link file).
fn web_address(u: &str) -> bool {
    (u.starts_with("http://") || u.starts_with("https://")) && !u.chars().any(char::is_control)
}

/// The `/recipe` popup: reads the recipe from its own fragment, clears it, and POSTs it here
/// when **Save** is pressed, then shows the answer. `token` is 32 hex characters, so it needs no
/// escaping; this page is on the listener's origin, so the page that opened it can't read it.
fn recipe_popup(token: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Deckle</title>\
         <style>body{{font:16px Georgia,serif;margin:24px;color:#1f1b16;background:#f6f3ee}}\
         h1{{font-size:20px;margin:0 0 8px}}p{{margin:0 0 16px;color:#7a7169}}\
         button{{font:inherit;padding:4px 14px}}</style></head><body>\
         <h1 id=\"h\">Save this recipe to your cookbook?</h1><p id=\"d\"></p>\
         <button id=\"s\" autofocus>Save</button> <button onclick=\"window.close()\">Close</button>\
         <script>const show=(h,d,ok)=>{{document.getElementById('h').textContent=h;\
         document.getElementById('d').textContent=d;if(ok)setTimeout(()=>window.close(),2500)}};\
         const f=location.hash.slice(1);history.replaceState(null,'',location.pathname+location.search);\
         const btn=document.getElementById('s');\
         if(!f){{btn.remove();show('Not saved','The page sent nothing: run `deckle save --bookmarklet` again.')}}\
         else{{try{{document.getElementById('d').textContent=JSON.parse(decodeURIComponent(f)).title||''}}catch(e){{}}\
         btn.onclick=()=>{{btn.disabled=true;fetch('/recipe?token={token}',{{method:'POST',\
         headers:{{'Content-Type':'application/json'}},body:decodeURIComponent(f)}})\
         .then(r=>r.json().then(m=>{{btn.remove();show(m.heading,m.detail,r.ok)}}))\
         .catch(()=>show('Not saved','Deckle didn\\'t answer: is `deckle digest watch` running?'))}}}}\
         </script></body></html>"
    )
}

/// `{{"heading", "detail"}}` for the popup.
fn answer(heading: &str, detail: &str) -> String {
    serde_json::json!({ "heading": heading, "detail": detail }).to_string()
}

/// The saved page a carried recipe becomes: the blocks re-serialized with every `<` escaped
/// (nothing can close the script), the rest escaped, and `deckle:source` naming the address.
fn carried_page(c: &Carried, blocks: &[serde_json::Value]) -> String {
    let mut head = format!(
        "<meta charset=\"utf-8\">\n<meta name=\"deckle:source\" content=\"{}\">\n<title>{}</title>\n",
        esc(&c.url),
        esc(c.title.trim())
    );
    let canonical = if web_address(&c.canonical) {
        &c.canonical
    } else {
        &c.url
    };
    head.push_str(&format!(
        "<link rel=\"canonical\" href=\"{}\">\n",
        esc(canonical)
    ));
    if !c.image.trim().is_empty() {
        head.push_str(&format!(
            "<meta property=\"og:image\" content=\"{}\">\n",
            esc(c.image.trim())
        ));
    }
    if !c.site.trim().is_empty() {
        head.push_str(&format!(
            "<meta property=\"og:site_name\" content=\"{}\">\n",
            esc(c.site.trim())
        ));
    }
    for b in blocks {
        head.push_str(&format!(
            "<script type=\"application/ld+json\">{}</script>\n",
            b.to_string().replace('<', "\\u003c")
        ));
    }
    format!("<!doctype html>\n<html><head>\n{head}</head><body></body></html>\n")
}

/// Writes `name` into `recipes_inbox` whole (written aside, then renamed), under a free name.
fn write_whole(recipes_inbox: &Path, name: &str, body: &str) -> Result<(), String> {
    std::fs::create_dir_all(recipes_inbox).map_err(|e| e.to_string())?;
    let dest = free_name(recipes_inbox, name);
    let part = recipes_inbox.join(format!(".{}.part", rand::random::<u64>()));
    std::fs::write(&part, body)
        .and_then(|()| std::fs::rename(&part, &dest))
        .map_err(|e| {
            let _ = std::fs::remove_file(&part);
            e.to_string()
        })
}

/// One `/recipe` request → status, content type and body. `GET` is the popup, which saves
/// nothing until its button is pressed;
/// `POST` carries the recipe as JSON, from the listener's own origin only, and becomes
/// `<slug>.html` in `recipes_inbox` for the Inbox scan. Nothing is fetched here.
pub fn handle_recipe(
    method: &str,
    query: &str,
    origin: Option<&str>,
    body: &[u8],
    token: &str,
    recipes_inbox: &Path,
) -> (u16, &'static str, String) {
    handle_recipe_for(
        method,
        query,
        origin,
        body,
        token,
        recipes_inbox,
        &accepted_origins(&loopback_origin()),
    )
}

/// [`handle_recipe`] with the origins a `POST` may come from.
pub fn handle_recipe_for(
    method: &str,
    query: &str,
    origin: Option<&str>,
    body: &[u8],
    token: &str,
    recipes_inbox: &Path,
    accepted: &[String],
) -> (u16, &'static str, String) {
    const HTML: &str = "text/html; charset=utf-8";
    const JSON: &str = "application/json";
    let ok_token = query
        .split('&')
        .find_map(|kv| kv.strip_prefix("token="))
        .map(decode)
        .as_deref()
        == Some(token);
    let stale = "This bookmarklet is out of date: run `deckle save --bookmarklet` again.";
    match method {
        "GET" => (200, HTML, recipe_popup(token)),
        "POST" => {
            if !ok_token {
                return (403, JSON, answer("Not saved", stale));
            }
            if !origin.is_some_and(|o| accepted.iter().any(|a| a == o)) {
                return (
                    403,
                    JSON,
                    answer("Not saved", "Only Deckle's own page can save here."),
                );
            }
            let unreadable = || {
                (
                    400,
                    JSON,
                    answer("Not saved", "Deckle couldn't read what the page sent."),
                )
            };
            if body.len() > MAX_CARRIED {
                return (
                    413,
                    JSON,
                    answer("Not saved", "That page's recipe data is too big to carry."),
                );
            }
            let Ok(c) = serde_json::from_slice::<Carried>(body) else {
                return unreadable();
            };
            if !web_address(&c.url) {
                return (
                    400,
                    JSON,
                    answer("Not saved", "That page has no web address Deckle can keep."),
                );
            }
            let blocks: Vec<serde_json::Value> = c
                .blocks
                .iter()
                .take(MAX_BLOCKS)
                .filter_map(|b| serde_json::from_str(b).ok())
                .collect();
            if blocks.is_empty() {
                return unreadable();
            }
            let name = format!("{}.html", recipe_slug(&c.url, Some(c.title.as_str())));
            match write_whole(recipes_inbox, &name, &carried_page(&c, &blocks)) {
                Ok(()) => (
                    200,
                    JSON,
                    answer("Sent to your cookbook", "It appears after the next scan."),
                ),
                Err(e) => (500, JSON, answer("Not saved", &e)),
            }
        }
        _ => (404, HTML, page("Not found", "")),
    }
}

/// `%XX` and `+` decoding of one query value.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            // On bytes: `%` before a multi-byte character isn't a str boundary (#63).
            b'%' => match b
                .get(i + 1..i + 3)
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                Some(v) => {
                    out.push(v);
                    i += 2;
                }
                None => out.push(b'%'),
            },
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn page(heading: &str, detail: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Deckle</title>\
         <style>body{{font:16px Georgia,serif;margin:24px;color:#1f1b16;background:#f6f3ee}}\
         h1{{font-size:20px;margin:0 0 8px}}p{{margin:0 0 16px;color:#7a7169}}\
         button{{font:inherit;padding:4px 14px}}</style></head><body>\
         <h1>{}</h1><p>{}</p><button onclick=\"window.close()\">Close</button>\
         <script>setTimeout(()=>window.close(),2500)</script></body></html>",
        esc(heading),
        esc(detail)
    )
}

/// The link file's name: the title as a slug, else the address's host.
fn recipe_slug(url: &str, title: Option<&str>) -> String {
    match title.filter(|t| t.chars().any(char::is_alphanumeric)) {
        Some(t) => slug(t),
        None => slug(host(url)),
    }
}

/// Writes `<recipes_inbox>/<slug>.url` for the Inbox scan to pick up, under a name that is
/// free. The file appears whole (written aside, then renamed), so a scan never reads half.
fn write_recipe_link(recipes_inbox: &Path, url: &str, title: Option<&str>) -> Result<(), String> {
    write_whole(
        recipes_inbox,
        &format!("{}.url", recipe_slug(url, title)),
        &format!("[InternetShortcut]\r\nURL={url}\r\n"),
    )
}

/// The `/save` confirmation: what would be saved, and a **Save** that posts it back here with
/// the token. On the listener's origin, so the page the bookmarklet ran in can't read it.
fn confirm_page(token: &str, url: &str, title: Option<&str>, kind: &str) -> String {
    let heading = if kind == "recipe" {
        "Save this recipe to your cookbook?"
    } else {
        "Save this to tomorrow's paper?"
    };
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Deckle</title>\
         <style>body{{font:16px Georgia,serif;margin:24px;color:#1f1b16;background:#f6f3ee}}\
         h1{{font-size:20px;margin:0 0 8px}}p{{margin:0 0 16px;color:#7a7169;overflow-wrap:anywhere}}\
         button{{font:inherit;padding:4px 14px}}</style></head><body>\
         <h1>{}</h1><p>{}</p>\
         <form method=\"post\" action=\"/save\">\
         <input type=\"hidden\" name=\"token\" value=\"{}\">\
         <input type=\"hidden\" name=\"url\" value=\"{}\">\
         <input type=\"hidden\" name=\"title\" value=\"{}\">\
         <input type=\"hidden\" name=\"kind\" value=\"{}\">\
         <button type=\"submit\" autofocus>Save</button> \
         <button type=\"button\" onclick=\"window.close()\">Close</button></form></body></html>",
        esc(heading),
        esc(title.filter(|t| !t.is_empty()).unwrap_or(url)),
        esc(token),
        esc(url),
        esc(title.unwrap_or("")),
        esc(kind),
    )
}

/// The value of `name` in `a=1&b=2` (a query or a form body), decoded.
fn field(pairs: &str, name: &str) -> Option<String> {
    pairs
        .split('&')
        .find_map(|kv| kv.strip_prefix(&format!("{name}=")))
        .map(decode)
}

/// One `/save` request → status and HTML body. `GET` (what the bookmarklet opens) saves
/// nothing: it answers the confirmation page. `POST` (that page's **Save**) needs the token and
/// Deckle's own `Origin`; then an article is queued for the paper, or with `kind=recipe` a link
/// file goes into `recipes_inbox`. Nothing is fetched here.
#[allow(clippy::too_many_arguments)]
pub fn handle_for(
    request_line: &str,
    origin: Option<&str>,
    body: &[u8],
    token: &str,
    queue: &ReadingQueue,
    recipes_inbox: &Path,
    accepted: &[String],
    now: DateTime<Utc>,
) -> (u16, String) {
    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return (404, page("Not found", ""));
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/save" {
        return (404, page("Not found", ""));
    }
    let form = String::from_utf8_lossy(body);
    let pairs: &str = match method {
        "GET" => query,
        "POST" => &form,
        _ => return (404, page("Not found", "")),
    };
    let stale = "This bookmarklet is out of date: run `deckle save --bookmarklet` again.";
    let no_address = || {
        (
            400,
            page(
                "Not saved",
                "That page has no web address Deckle can fetch.",
            ),
        )
    };
    let Some(url) = field(pairs, "url").filter(|u| web_address(u)) else {
        return no_address();
    };
    let title = field(pairs, "title").filter(|t| !t.is_empty());
    let kind = match field(pairs, "kind").as_deref() {
        None | Some("") | Some("article") => "article",
        Some("recipe") => "recipe",
        Some(_) => return (400, page("Not saved", stale)),
    };
    if method == "GET" {
        return (200, confirm_page(token, &url, title.as_deref(), kind));
    }
    if field(pairs, "token").as_deref() != Some(token)
        || !origin.is_some_and(|o| accepted.iter().any(|a| a == o))
    {
        return (
            403,
            page("Not saved", "Only Deckle's own page can save here."),
        );
    }
    if kind == "recipe" {
        return match write_recipe_link(recipes_inbox, &url, title.as_deref()) {
            Ok(()) => (
                200,
                page("Sent to your cookbook", "It appears after the next scan."),
            ),
            Err(e) => (500, page("Not saved", &e)),
        };
    }
    match queue.add_url(&url, title.as_deref(), "bookmarklet", now) {
        Ok(Added::New(_)) => (
            200,
            page(
                "Saved to tomorrow's paper",
                title.as_deref().unwrap_or(&url),
            ),
        ),
        Ok(Added::Duplicate(_)) => (200, page("Already saved", title.as_deref().unwrap_or(&url))),
        Err(e) => (500, page("Not saved", &e)),
    }
}

/// [`handle_for`] with the loopback origins (`DECKLE_BOOKMARKLET_URL` unset).
pub fn handle(
    request_line: &str,
    origin: Option<&str>,
    body: &[u8],
    token: &str,
    queue: &ReadingQueue,
    recipes_inbox: &Path,
    now: DateTime<Utc>,
) -> (u16, String) {
    handle_for(
        request_line,
        origin,
        body,
        token,
        queue,
        recipes_inbox,
        &accepted_origins(&loopback_origin()),
        now,
    )
}

/// One request as the listener reads it: the method, the target, the `Origin` header and the
/// body (`Content-Length` bytes, at most [`MAX_CARRIED`] + 1, so an oversize body is noticed
/// without reading it all).
struct Request {
    line: String,
    origin: Option<String>,
    body: Vec<u8>,
}

/// Reads from `stream` until `until`, however the bytes arrive: a read timeout alone restarts
/// with every byte, so a client sending one at a time held up every other (#63).
struct Deadline<'a> {
    stream: &'a std::net::TcpStream,
    until: std::time::Instant,
}

impl Read for Deadline<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self
            .until
            .saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        (&*self.stream).read(buf)
    }
}

/// The request on `stream`, or None when it isn't whole within `within`.
fn read_request(stream: &std::net::TcpStream, within: Duration) -> Option<Request> {
    let deadline = Deadline {
        stream,
        until: std::time::Instant::now() + within,
    };
    let mut reader = BufReader::new(deadline.take(MAX_CARRIED as u64 + 64 * 1024));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut origin = None;
    let mut length = 0usize;
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).ok()? == 0 || h.trim_end().is_empty() {
            break;
        }
        if let Some((name, value)) = h.split_once(':') {
            match name.trim().to_ascii_lowercase().as_str() {
                "origin" => origin = Some(value.trim().to_owned()),
                "content-length" => length = value.trim().parse().unwrap_or(0),
                _ => {}
            }
        }
    }
    let mut body = Vec::new();
    let _ = (&mut reader)
        .take(length.min(MAX_CARRIED + 1) as u64)
        .read_to_end(&mut body);
    Some(Request {
        line: line.trim_end().to_owned(),
        origin,
        body,
    })
}

/// Serves the bookmarklets on `bind_address():PORT`, one request per connection, until the
/// process ends. Errors only when the port can't be bound.
pub fn serve(queue: ReadingQueue, token: String, recipes_inbox: PathBuf) -> std::io::Result<()> {
    let listener = TcpListener::bind((bind_address(), PORT))?;
    let accepted = accepted_origins(&origin());
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let Some(req) = read_request(&stream, Duration::from_secs(5)) else {
            continue;
        };
        let mut parts = req.line.split_whitespace();
        let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let (status, kind, body) = if path == "/recipe" {
            handle_recipe_for(
                method,
                query,
                req.origin.as_deref(),
                &req.body,
                &token,
                &recipes_inbox,
                &accepted,
            )
        } else {
            let (status, body) = handle_for(
                &req.line,
                req.origin.as_deref(),
                &req.body,
                &token,
                &queue,
                &recipes_inbox,
                &accepted,
                Utc::now(),
            );
            (status, "text/html; charset=utf-8", body)
        };
        let reason = match status {
            200 => "OK",
            400 => "Bad Request",
            403 => "Forbidden",
            413 => "Payload Too Large",
            500 => "Internal Server Error",
            _ => "Not Found",
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status} {reason}\r\nContent-Type: {kind}\r\n\
             Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::reading::ReadingQueue;

    fn now() -> chrono::DateTime<chrono::Utc> {
        "2026-10-20T14:03:11Z".parse().unwrap()
    }

    const ORIGIN: Option<&str> = Some("http://127.0.0.1:47219");

    /// What the bookmarklet opens.
    fn get(q: &ReadingQueue, inbox: &Path, query: &str) -> (u16, String) {
        handle(
            &format!("GET /save?{query} HTTP/1.1"),
            None,
            b"",
            "abc",
            q,
            inbox,
            now(),
        )
    }

    /// What the confirmation page's Save sends.
    fn post(q: &ReadingQueue, inbox: &Path, body: &str, origin: Option<&str>) -> (u16, String) {
        handle(
            "POST /save HTTP/1.1",
            origin,
            body.as_bytes(),
            "abc",
            q,
            inbox,
            now(),
        )
    }

    #[test]
    fn opening_asks_first_and_saves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        // Old bookmarklets still carry a token: it's ignored, and the same page appears.
        for query in [
            "url=https%3A%2F%2Fex.com%2Fa%3Fx%3D1&title=A%20%26%20B",
            "token=old&url=https%3A%2F%2Fex.com%2Fa%3Fx%3D1&title=A%20%26%20B",
        ] {
            let (status, body) = get(&q, dir.path(), query);
            assert_eq!(status, 200);
            assert!(
                body.contains("Save this to tomorrow&#39;s paper?"),
                "{body}"
            );
            assert!(body.contains("A &amp; B"), "title is escaped: {body}");
            assert!(body.contains("name=\"token\" value=\"abc\""), "{body}");
            assert!(body.contains("method=\"post\" action=\"/save\""), "{body}");
        }
        assert!(q.load().is_empty());
    }

    #[test]
    fn saving_from_deckles_page_queues_and_says_saved() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        let body = "token=abc&url=https%3A%2F%2Fex.com%2Fa%3Fx%3D1&title=A+%26+B&kind=";
        let (status, page) = post(&q, dir.path(), body, ORIGIN);
        assert_eq!(status, 200);
        assert!(page.contains("Saved to tomorrow&#39;s paper"), "{page}");
        let e = &q.load()[0];
        assert_eq!(e.url.as_deref(), Some("https://ex.com/a?x=1"));
        assert_eq!(e.title.as_deref(), Some("A & B"));
        assert_eq!(e.source, "bookmarklet");
        let (_, again) = post(&q, dir.path(), body, ORIGIN);
        assert!(again.contains("Already saved"), "{again}");
    }

    /// An older token readable by others is made private when it is read.
    #[cfg(unix)]
    #[test]
    fn an_existing_token_is_made_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bookmarklet.token");
        std::fs::write(&path, "0123456789abcdef0123456789abcdef\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            token(dir.path()).unwrap(),
            "0123456789abcdef0123456789abcdef"
        );
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    /// On a file system without hard links the token is still made, on its final name.
    #[test]
    fn a_token_is_made_without_hard_links() {
        let dir = tempfile::tempdir().unwrap();
        let no_links = |_: &Path, _: &Path| -> std::io::Result<()> {
            Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "no hard links here",
            ))
        };
        let t = token_with(dir.path(), no_links).unwrap();
        assert_eq!(t.len(), 32);
        assert_eq!(token(dir.path()).unwrap(), t);
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(left, ["bookmarklet.token"], "no temp file left");
    }

    /// A new file whose write fails is removed: an empty token file would block every start
    /// until someone deleted it.
    #[test]
    fn a_new_token_file_whose_write_fails_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bookmarklet.token");
        let e = write_private_with(&path, true, |_| Err(std::io::Error::other("disk full")));
        assert!(e.is_err());
        assert!(!path.exists());
    }

    /// Another process has made the file but not written it yet: the read waits a little
    /// instead of calling it damaged.
    #[test]
    fn a_token_still_being_written_is_waited_for() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bookmarklet.token");
        std::fs::write(&path, b"").unwrap();
        let writer = {
            let path = path.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(60));
                std::fs::write(&path, "0123456789abcdef0123456789abcdef").unwrap();
            })
        };
        assert_eq!(
            token(dir.path()).unwrap(),
            "0123456789abcdef0123456789abcdef"
        );
        writer.join().unwrap();
        let copies = std::fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".damaged-"))
            .count();
        assert_eq!(copies, 0);
    }

    /// An empty file that stays empty is still damaged, and kept.
    #[test]
    fn an_empty_token_that_stays_empty_is_damaged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bookmarklet.token");
        std::fs::write(&path, b"").unwrap();
        assert!(token(dir.path()).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"");
    }

    /// Threads of one process starting together end with one token and no error.
    #[test]
    fn threads_starting_together_share_one_token() {
        for _ in 0..20 {
            let dir = tempfile::tempdir().unwrap();
            let tokens: Vec<String> = std::thread::scope(|s| {
                let handles: Vec<_> = (0..8).map(|_| s.spawn(|| token(dir.path()))).collect();
                handles
                    .into_iter()
                    .map(|h| h.join().unwrap().unwrap())
                    .collect()
            });
            assert!(tokens.iter().all(|t| *t == tokens[0]), "{tokens:?}");
        }
    }

    #[test]
    fn saving_needs_the_token_and_deckles_own_origin() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        let url = "url=https%3A%2F%2Fex.com";
        for (body, origin) in [
            (format!("token=nope&{url}"), ORIGIN),
            (url.to_owned(), ORIGIN),
            (format!("token=abc&{url}"), None),
            (format!("token=abc&{url}"), Some("https://evil.example")),
        ] {
            assert_eq!(
                post(&q, dir.path(), &body, origin).0,
                403,
                "{body} {origin:?}"
            );
        }
        assert!(q.load().is_empty());
    }

    #[test]
    fn other_methods_and_paths_are_404() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        for line in ["PUT /save HTTP/1.1", "GET /other HTTP/1.1", "garbage"] {
            assert_eq!(
                handle(line, ORIGIN, b"", "abc", &q, dir.path(), now()).0,
                404,
                "{line}"
            );
        }
    }

    #[test]
    fn token_is_created_once_and_reused_and_no_bookmarklet_carries_it() {
        let dir = tempfile::tempdir().unwrap();
        let a = token(dir.path()).unwrap();
        assert_eq!(a.len(), 32);
        assert_eq!(token(dir.path()).unwrap(), a);
        assert!(javascript().contains("127.0.0.1:47219/save?url="));
        for js in [javascript(), recipe_javascript(), install_page()] {
            assert!(!js.contains("token"), "{js}");
        }
    }

    fn recipe_files(inbox: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(inbox)
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    #[test]
    fn recipe_kind_writes_url_file() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        let inbox = dir.path().join("Inbox/Recipes");
        let query = "kind=recipe&url=https%3A%2F%2Fex.com%2Fr%3Fx%3D1&title=Mom%27s%20Best%20Pie%20%26%20More";
        let (status, page) = get(&q, &inbox, query);
        assert_eq!(status, 200);
        assert!(
            page.contains("Save this recipe to your cookbook?"),
            "{page}"
        );
        assert!(!inbox.exists(), "asking writes nothing");
        let body = format!("token=abc&{query}");
        let (status, page) = post(&q, &inbox, &body, ORIGIN);
        assert_eq!(status, 200);
        assert!(page.contains("Sent to your cookbook"), "{page}");
        assert!(page.contains("It appears after the next scan."), "{page}");
        assert_eq!(recipe_files(&inbox), ["mom-s-best-pie-more.url"]);
        // Never fetched, never queued for the paper.
        assert!(q.load().is_empty());
        // Exactly what the Inbox scan reads back.
        let file = inbox.join("mom-s-best-pie-more.url");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "[InternetShortcut]\r\nURL=https://ex.com/r?x=1\r\n"
        );
        assert_eq!(
            crate::inbox::urls_in(&file, "url").unwrap(),
            ["https://ex.com/r?x=1"]
        );
        // The same title again gets its own name.
        post(&q, &inbox, &body, ORIGIN);
        assert_eq!(
            recipe_files(&inbox),
            ["mom-s-best-pie-more (2).url", "mom-s-best-pie-more.url"]
        );
    }

    #[test]
    fn recipe_file_is_named_for_the_host_without_a_title() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        for body in [
            "token=abc&kind=recipe&url=https%3A%2F%2Fwww.ex.com%2Fr",
            "token=abc&kind=recipe&url=https%3A%2F%2Fwww.ex.com%2Fr&title=%20%21%21",
        ] {
            assert_eq!(post(&q, dir.path(), body, ORIGIN).0, 200);
        }
        assert_eq!(recipe_files(dir.path()), ["ex-com (2).url", "ex-com.url"]);
    }

    #[test]
    fn recipe_kind_needs_token_and_origin() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        let inbox = dir.path().join("Recipes");
        for (body, origin) in [
            ("token=nope&kind=recipe&url=https%3A%2F%2Fex.com", ORIGIN),
            ("kind=recipe&url=https%3A%2F%2Fex.com", ORIGIN),
            ("token=abc&kind=recipe&url=https%3A%2F%2Fex.com", None),
        ] {
            assert_eq!(post(&q, &inbox, body, origin).0, 403, "{body}");
        }
        assert!(!inbox.exists(), "nothing written");
    }

    #[test]
    fn recipe_kind_refuses_what_cannot_be_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        let inbox = dir.path().join("Recipes");
        for query in [
            "kind=recipe&url=about%3Ablank",
            // a line break would add a second address to the link file
            "kind=recipe&url=https%3A%2F%2Fex.com%2F%0D%0AURL%3Dhttps%3A%2F%2Fevil.test",
            "kind=cake&url=https%3A%2F%2Fex.com",
        ] {
            assert_eq!(get(&q, &inbox, query).0, 400, "{query}");
            let body = format!("token=abc&{query}");
            assert_eq!(post(&q, &inbox, &body, ORIGIN).0, 400, "{query}");
        }
        assert!(recipe_files(&inbox).is_empty());
        assert!(q.load().is_empty());
    }

    #[test]
    fn plain_save_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let q = ReadingQueue::new(dir.path().join("reading.jsonl"));
        let inbox = dir.path().join("Recipes");
        let (status, page) = post(&q, &inbox, "token=abc&url=https%3A%2F%2Fex.com%2Fa", ORIGIN);
        assert_eq!(status, 200);
        assert!(page.contains("Saved to tomorrow&#39;s paper"), "{page}");
        assert_eq!(q.load().len(), 1);
        assert!(
            !inbox.exists(),
            "an article never touches the cookbook's folder"
        );
    }

    #[test]
    fn recipe_javascript_carries_the_recipe_or_falls_back_to_the_address() {
        let js = recipe_javascript();
        assert!(js.starts_with("javascript:"), "{js}");
        assert!(js.contains("127.0.0.1:47219"), "{js}");
        assert!(
            js.contains(r"/recipe\x23'+u("),
            "the data rides in the fragment: {js}"
        );
        // A `javascript:` bookmark is a URL: a literal `#` would end it, a `%` would be decoded.
        assert!(!js.contains('#') && !js.contains('%'), "{js}");
        assert!(js.contains(r#"script[type="application/ld+json"]"#), "{js}");
        assert!(
            js.contains("t.includes('Recipe')"),
            "only blocks that mention a recipe: {js}"
        );
        assert!(js.contains("/save?kind=recipe&url="), "the fallback: {js}");
        for never in [
            "innerHTML",
            "outerHTML",
            "innerText",
            "cookie",
            "localStorage",
            "fetch(",
        ] {
            assert!(!js.contains(never), "{never}: {js}");
        }
        assert!(!js.contains('\n'), "one line, so it pastes as a bookmark");
        assert!(!javascript().contains("kind="), "the paper's is unchanged");
    }

    #[test]
    fn the_install_page_carries_both_bookmarklets_as_links() {
        let page = install_page();
        let paper = esc(&javascript());
        let recipe = esc(&recipe_javascript());
        assert!(page.contains(&format!("href=\"{paper}\"")), "{page}");
        assert!(page.contains(&format!("href=\"{recipe}\"")), "{page}");
        assert!(page.contains(&format!("data-copy=\"{paper}\"")), "{page}");
        assert!(page.contains(&format!("data-copy=\"{recipe}\"")), "{page}");
        // Save recipe quotes its selectors: unescaped, the attribute would end there.
        assert!(recipe_javascript().contains('"'));
        assert!(
            recipe.contains("&quot;") && !recipe.contains('"'),
            "{recipe}"
        );
        for b in ["safari", "chrome", "firefox"] {
            assert!(page.contains(&format!("id=\"{b}\"")), "{b}");
        }
        assert!(page.contains("Drag each button to your bookmarks bar"));
        assert!(!page.contains('\n'), "one line, as the popups are");
    }

    #[test]
    fn javascript_uses_public_url() {
        let o = origin_from(Some("https://deckle.home.lan/"));
        assert_eq!(o, "https://deckle.home.lan", "trailing slash stripped");
        assert!(script(&o).contains("https://deckle.home.lan/save?url="));
        assert!(recipe_script(&o).contains("o='https://deckle.home.lan',"));
    }

    #[test]
    fn unset_or_blank_env_keeps_loopback() {
        assert_eq!(origin_from(None), "http://127.0.0.1:47219");
        assert_eq!(origin_from(Some("  ")), "http://127.0.0.1:47219");
        assert_eq!(bind_from(None), "127.0.0.1");
        assert_eq!(bind_from(Some("")), "127.0.0.1");
        assert_eq!(bind_from(Some("0.0.0.0")), "0.0.0.0");
    }

    #[test]
    fn origin_check_accepts_public_url_and_loopback_only() {
        let dir = tempfile::tempdir().unwrap();
        let accepted = accepted_origins(&origin_from(Some("https://deckle.home.lan/")));
        let body = carried("https://ex.test/pie", &["{\"@type\":\"Recipe\"}"]);
        let post = |o: Option<&str>, token: &str| {
            handle_recipe_for(
                "POST",
                &format!("token={token}"),
                o,
                &body,
                "abc",
                dir.path(),
                &accepted,
            )
            .0
        };
        assert_eq!(post(Some("https://deckle.home.lan"), "abc"), 200);
        assert_eq!(post(ORIGIN, "abc"), 200, "loopback still works");
        assert_eq!(post(Some("https://evil.test"), "abc"), 403);
        assert_eq!(post(None, "abc"), 403);
        assert_eq!(
            post(Some("https://deckle.home.lan"), "nope"),
            403,
            "token still required"
        );
    }

    fn carried(url: &str, blocks: &[&str]) -> Vec<u8> {
        serde_json::json!({"url": url, "title": "Pie & <b>Co</b>", "canonical": "javascript:alert(1)",
            "image": "https://img.test/p.jpg\"><x", "site": "Ex", "blocks": blocks})
        .to_string()
        .into_bytes()
    }

    const PIE: &str =
        r#"{"@type":"Recipe","name":"Pie","description":"</script><script>alert(1)</script>"}"#;

    #[test]
    fn the_recipe_popup_opens_without_a_token_and_saves_on_its_button() {
        let dir = tempfile::tempdir().unwrap();
        // Old bookmarklets send a token, new ones none: the same popup either way.
        for query in ["", "token=old"] {
            let (status, kind, body) = handle_recipe("GET", query, None, b"", "abc", dir.path());
            assert_eq!((status, kind), (200, "text/html; charset=utf-8"));
            assert!(body.contains("fetch('/recipe?token=abc'"), "{body}");
            assert!(body.contains("location.hash"), "{body}");
            assert!(body.contains("btn.onclick="), "posts only on Save: {body}");
        }
        assert_eq!(
            handle_recipe("PUT", "token=abc", ORIGIN, b"", "abc", dir.path()).0,
            404
        );
        assert!(recipe_files(dir.path()).is_empty());
    }

    #[test]
    fn a_carried_recipe_becomes_a_saved_page() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("Recipes");
        let body = carried("https://ex.com/pie", &["not json", PIE]);
        let (status, kind, answer) =
            handle_recipe("POST", "token=abc", ORIGIN, &body, "abc", &inbox);
        assert_eq!((status, kind), (200, "application/json"), "{answer}");
        assert!(answer.contains("Sent to your cookbook"), "{answer}");
        assert_eq!(recipe_files(&inbox), ["pie-b-co-b.html"]);
        let html = std::fs::read_to_string(inbox.join("pie-b-co-b.html")).unwrap();
        assert!(
            html.contains(r#"<meta name="deckle:source" content="https://ex.com/pie">"#),
            "{html}"
        );
        // A canonical that isn't a web address is replaced by the page's own.
        assert!(
            html.contains(r#"<link rel="canonical" href="https://ex.com/pie">"#),
            "{html}"
        );
        assert!(
            html.contains("<title>Pie &amp; &lt;b&gt;Co&lt;/b&gt;</title>"),
            "{html}"
        );
        assert!(
            html.contains(r#"content="https://img.test/p.jpg&quot;&gt;&lt;x""#),
            "{html}"
        );
        // The block is re-serialized, every `<` escaped; the one that wasn't JSON is dropped.
        assert_eq!(html.matches("<script").count(), 1, "{html}");
        assert!(
            html.contains(r#"\u003c/script>\u003cscript>alert(1)\u003c/script>"#),
            "{html}"
        );
        assert!(!html.contains("not json"), "{html}");
    }

    #[test]
    fn a_carried_recipe_is_refused_unless_it_is_whole_and_from_deckle() {
        let dir = tempfile::tempdir().unwrap();
        let inbox = dir.path().join("Recipes");
        let good = carried("https://ex.com/pie", &[PIE]);
        let cases: [(&str, Option<&str>, Vec<u8>, u16); 8] = [
            ("token=nope", ORIGIN, good.clone(), 403),
            ("", ORIGIN, good.clone(), 403),
            ("token=abc", None, good.clone(), 403),
            ("token=abc", Some("https://evil.test"), good.clone(), 403),
            ("token=abc", ORIGIN, b"{not json".to_vec(), 400),
            ("token=abc", ORIGIN, carried("about:blank", &[PIE]), 400),
            (
                "token=abc",
                ORIGIN,
                carried("https://ex.com/\r\nURL=https://evil.test", &[PIE]),
                400,
            ),
            (
                "token=abc",
                ORIGIN,
                carried("https://ex.com/pie", &["nope"]),
                400,
            ),
        ];
        for (query, origin, body, want) in cases {
            let (status, _, answer) = handle_recipe("POST", query, origin, &body, "abc", &inbox);
            assert_eq!(status, want, "{query} {origin:?}: {answer}");
        }
        let big = vec![b' '; MAX_CARRIED + 1];
        assert_eq!(
            handle_recipe("POST", "token=abc", ORIGIN, &big, "abc", &inbox).0,
            413
        );
        assert!(recipe_files(&inbox).is_empty(), "nothing written");
    }

    #[test]
    fn a_percent_before_a_multibyte_character_is_kept_not_a_panic() {
        // #63: this panicked the listener's thread before the token was even checked
        assert_eq!(decode("a%é"), "a%é");
        assert_eq!(decode("%€x"), "%€x");
        assert_eq!(decode("%41%2"), "A%2");
        assert_eq!(decode("a+b%20c"), "a b c");
    }

    #[test]
    fn a_client_sending_a_byte_at_a_time_is_cut_off_at_the_deadline() {
        // #63: the read timeout restarted on every byte, so one slow client held up the next
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let slow = std::thread::spawn(move || {
            let mut c = std::net::TcpStream::connect(addr).unwrap();
            for b in b"GET /save?url=x HTTP/1.1\r\n" {
                if c.write_all(&[*b]).is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let (stream, _) = listener.accept().unwrap();
        let started = std::time::Instant::now();
        let req = read_request(&stream, Duration::from_millis(300));
        assert!(
            req.is_none(),
            "a request not whole by the deadline is dropped"
        );
        assert!(
            started.elapsed() < Duration::from_millis(900),
            "{:?}",
            started.elapsed()
        );
        drop(stream);
        slow.join().unwrap();
    }
}
