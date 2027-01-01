//! A Model Context Protocol server over standard input and output, so an agent can manage feeds and their scripts.

use laravel::db::col;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};

use crate::actions::feeds::{
    self, FeedChanges, MAX_FOLDER_CHARACTERS, MAX_WATCHLIST_FEEDS, NewFeed, Refresh, Watching, Watchlist,
};
use crate::models::{Entry, Feed};
use crate::support::feed_credentials::{Change, Credentials, Parts};
use crate::support::feed_document::{FeedItem, MAX_URL_CHARACTERS};
use crate::support::feed_script::{MAX_SCRIPT_CHARACTERS, ScriptFeed};
use crate::support::github_releases::{self, Collects};

const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const PARSE_ERROR: i64 = -32700;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const DEFAULT_ENTRIES: u64 = 30;
const MAX_ENTRIES: u64 = 200;

const INSTRUCTIONS: &str = r#"Watcher is a feed reader. Use these tools to watch feeds (any RSS, Atom or JSON Feed address, a GitHub repository as `owner/repo`, which collects its published releases unless `collects` is `tags`, or a GitHub issue or pull request as its address or `owner/repo#123`, which gets a new entry each time its status changes), to group feeds in folders and to give a feed a script.

A script is Rhai and runs once per entry. It sees `entry` (`title`, `url`, `author`, `content`, `categories` as an array of strings (the labels, for a GitHub issue), `prerelease` as a boolean that only GitHub releases set, `published_at` as an ISO 8601 string) and `feed` (`title`, `url`). When the script's value is `false` the entry is discarded; any other value keeps it. Assigning `entry.title`, `entry.url`, `entry.author` or `entry.content` changes what is stored.

Examples: `!entry.prerelease` discards GitHub pre-releases; `!entry.title.to_lower().contains("-rc")` discards by title.

Call `preview_script` before saving a script to check what it keeps and discards.

A feed that is not public takes `auth` (basic, bearer or a custom header). Credentials are stored encrypted and never returned: ask the user for them, do not guess, and do not put a secret in the feed address instead."#;

/// Answers one message per line until standard input closes. Standard output carries
/// nothing but protocol messages; logs go to standard error.
pub async fn serve() -> laravel::Result<()> {
    tracing::info!("mcp server started");
    answer(BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await?;
    tracing::info!("mcp server stopped");

    Ok(())
}

/// Writes one response line for every request line read, until the input ends.
pub async fn answer(input: impl AsyncBufRead + Unpin, mut output: impl AsyncWrite + Unpin) -> laravel::Result<()> {
    let mut lines = input.lines();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }

        if let Some(response) = handle_line(&line).await {
            let mut payload = serde_json::to_vec(&response)?;
            payload.push(b'\n');
            output.write_all(&payload).await?;
            output.flush().await?;
        }
    }

    Ok(())
}

pub async fn handle_line(line: &str) -> Option<Value> {
    match serde_json::from_str(line) {
        Ok(message) => handle(message).await,
        Err(_) => Some(failure(Value::Null, PARSE_ERROR, "Parse error")),
    }
}

/// The response to one JSON-RPC message, or nothing for a notification.
pub async fn handle(message: Value) -> Option<Value> {
    let method = message.get("method")?.as_str()?;
    let id = message.get("id")?.clone();
    let parameters = message.get("params").cloned().unwrap_or(Value::Null);

    let result = match method {
        "initialize" => Ok(initialize(&parameters)),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => call_tool(parameters).await,
        _ => Err((METHOD_NOT_FOUND, "Method not found".to_owned())),
    };

    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => failure(id, code, &message),
    })
}

fn failure(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialize(parameters: &Value) -> Value {
    let requested = parameters.get("protocolVersion").and_then(Value::as_str);
    let version = PROTOCOL_VERSIONS
        .into_iter()
        .find(|version| Some(*version) == requested)
        .unwrap_or(PROTOCOL_VERSIONS[0]);

    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": "watcher", "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn tool_definitions() -> Value {
    let feed_id = json!({ "type": "integer", "description": "The feed's id, from list_feeds." });
    let script = json!({ "type": "string", "description": "Rhai source, run once per entry." });
    let folder = json!({
        "type": "string",
        "maxLength": MAX_FOLDER_CHARACTERS,
        "description": "The folder the feed is grouped under. A new name creates it; empty means no folder.",
    });
    let collects = json!({
        "type": "string",
        "enum": ["releases", "tags"],
        "description": "For a GitHub repository: its published releases (the default) or every tag.",
    });

    let auth = json!({
        "type": "object",
        "description": "What the feed needs to be sent with every request. Only for https addresses. Stored encrypted and never returned: feeds only say `authenticated`. `kind` none removes stored credentials.",
        "properties": {
            "kind": { "type": "string", "enum": ["none", "basic", "bearer", "header"] },
            "username": { "type": "string", "description": "For basic." },
            "password": { "type": "string", "description": "For basic." },
            "token": { "type": "string", "description": "For bearer." },
            "name": { "type": "string", "description": "For header: the header's name, such as X-API-Key." },
            "value": { "type": "string", "description": "For header." },
        },
        "required": ["kind"],
    });

    json!([
        {
            "name": "list_feeds",
            "description": "Every watched feed with its script, entry counts and last refresh error.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "add_feed",
            "description": "Start watching a feed. `url` is a feed address, a GitHub repository as owner/repo, or a GitHub issue or pull request (its address or owner/repo#123). Fails when the address does not serve a feed. An optional script is applied to the first fetch. A repository that has never published a release is watched through its tags; `tags_instead` says so.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": { "type": "string" },
                    "title": { "type": "string", "description": "Replaces the title the feed gives itself." },
                    "folder": folder,
                    "script": script,
                    "collects": collects,
                    "auth": auth,
                },
                "required": ["url"],
            },
        },
        {
            "name": "preview_script",
            "description": "Run a script against what a feed serves right now and return what it keeps and discards. Stores nothing. Give `feed_id` for a watched feed or `url` for any feed address.",
            "inputSchema": {
                "type": "object",
                "properties": { "feed_id": feed_id, "url": { "type": "string" }, "script": script },
                "required": ["script"],
            },
        },
        {
            "name": "update_feed",
            "description": "Rename a feed, move it to a folder, replace its script, pause or resume it, or move a GitHub repository between releases and tags. An empty script removes it. Changes are applied to stored entries at once. A paused feed keeps its entries but is not refreshed on its own or by refresh_feeds without a feed_id.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "feed_id": feed_id,
                    "title": { "type": "string" },
                    "folder": folder,
                    "script": script,
                    "collects": collects,
                    "paused": { "type": "boolean" },
                    "auth": auth,
                },
                "required": ["feed_id"],
            },
        },
        {
            "name": "remove_feed",
            "description": "Stop watching a feed and delete its entries.",
            "inputSchema": { "type": "object", "properties": { "feed_id": feed_id }, "required": ["feed_id"] },
        },
        {
            "name": "refresh_feeds",
            "description": "Fetch one feed now, or every feed that is not paused when `feed_id` is left out.",
            "inputSchema": { "type": "object", "properties": { "feed_id": feed_id } },
        },
        {
            "name": "list_entries",
            "description": "Stored entries, newest first, without their content.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "feed_id": feed_id,
                    "unread_only": { "type": "boolean" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": MAX_ENTRIES, "default": DEFAULT_ENTRIES },
                },
            },
        },
        {
            "name": "export_feeds",
            "description": "Every feed's address, title, folder and script, in the shape import_feeds takes.",
            "inputSchema": { "type": "object", "properties": {} },
        },
        {
            "name": "import_feeds",
            "description": "Add several feeds at once and give the ones already watched the listed title, folder and script. Removes nothing. Feeds that cannot be imported are reported under `skipped`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "feeds": {
                        "type": "array",
                        "maxItems": MAX_WATCHLIST_FEEDS,
                        "items": {
                            "type": "object",
                            "properties": { "url": { "type": "string" }, "title": { "type": "string" }, "folder": folder, "script": script },
                            "required": ["url"],
                        },
                    },
                },
                "required": ["feeds"],
            },
        },
    ])
}

/// What a tool tells the agent: its result, or why it could not do what was asked.
type ToolOutcome = Result<Value, String>;

async fn call_tool(parameters: Value) -> Result<Value, (i64, String)> {
    let name = parameters
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let arguments = parameters.get("arguments").cloned().unwrap_or_else(|| json!({}));
    tracing::info!(tool = name, "mcp tool called");

    let outcome = match name.as_str() {
        "list_feeds" => list_feeds().await,
        "add_feed" => with_arguments(arguments, add_feed).await,
        "preview_script" => with_arguments(arguments, preview_script).await,
        "update_feed" => with_arguments(arguments, update_feed).await,
        "remove_feed" => with_arguments(arguments, remove_feed).await,
        "refresh_feeds" => with_arguments(arguments, refresh_feeds).await,
        "list_entries" => with_arguments(arguments, list_entries).await,
        "export_feeds" => feeds::export().await.map(|watchlist| Ok(json!(watchlist))),
        "import_feeds" => with_arguments(arguments, import_feeds).await,
        _ => return Err((INVALID_PARAMS, format!("Unknown tool: {name}"))),
    };

    let (text, is_error) = match outcome {
        Ok(Ok(value)) => (value.to_string(), false),
        Ok(Err(message)) => {
            tracing::info!(tool = name, "mcp tool refused the request");
            (message, true)
        }
        Err(error) => {
            tracing::error!(tool = name, %error, "mcp tool failed");
            ("Watcher failed to do that. Its logs say why.".to_owned(), true)
        }
    };

    Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
}

async fn with_arguments<Arguments, Tool>(arguments: Value, tool: Tool) -> laravel::Result<ToolOutcome>
where
    Arguments: DeserializeOwned,
    Tool: AsyncFnOnce(Arguments) -> laravel::Result<ToolOutcome>,
{
    match serde_json::from_value(arguments) {
        Ok(arguments) => tool(arguments).await,
        Err(error) => Ok(Err(format!("Invalid arguments: {error}"))),
    }
}

async fn list_feeds() -> laravel::Result<ToolOutcome> {
    let unread_by_feed = Feed::query()
        .with_count_where(Feed::entries, Entry::read_at.is_null())
        .get()
        .await?;
    let feeds = Feed::query()
        .with_count(Feed::entries)
        .scope(Feed::by_title)
        .get()
        .await?;

    let feeds: Vec<Value> = feeds
        .into_iter()
        .map(|feed| {
            let unread = unread_by_feed
                .iter()
                .find(|counted| counted.id == feed.id)
                .map_or(0, |counted| counted.entries.count());

            json!({
                "id": feed.id,
                "title": feed.title,
                "folder": feed.folder,
                "url": feed.url,
                "site_url": feed.site_url,
                "script": feed.script,
                "authenticated": feed.credentials.is_some(),
                "paused": feed.paused_at.is_some(),
                "entries": feed.entries.count(),
                "unread": unread,
                "last_fetched_at": feed.last_fetched_at,
                "last_error": feed.last_error,
            })
        })
        .collect();

    Ok(Ok(json!({ "feeds": feeds })))
}

#[derive(Deserialize)]
struct AddFeed {
    url: String,
    title: Option<String>,
    folder: Option<String>,
    script: Option<String>,
    #[serde(default)]
    collects: Collects,
    auth: Option<Parts>,
}

async fn add_feed(arguments: AddFeed) -> laravel::Result<ToolOutcome> {
    if let Some(refusal) = script_refusal(arguments.script.as_deref()) {
        return Ok(Err(refusal));
    }

    let credentials = match arguments.auth.unwrap_or_default().credentials() {
        Ok(credentials) => credentials,
        Err(error) => return Ok(Err(error.to_string())),
    };
    let new = NewFeed {
        input: &arguments.url,
        collects: arguments.collects,
        title: arguments.title.as_deref(),
        folder: arguments.folder.as_deref(),
        script: arguments.script,
        credentials,
    };
    let Watching {
        feed,
        tags_instead,
        refresh,
    } = match feeds::watch(new).await? {
        Ok(watching) => watching,
        Err(error) => return Ok(Err(error.to_string())),
    };

    let mut summary = feed_summary(&feed, Some(&refresh));
    summary["tags_instead"] = json!(tags_instead);
    Ok(Ok(summary))
}

#[derive(Deserialize)]
struct PreviewScript {
    feed_id: Option<i64>,
    url: Option<String>,
    script: String,
}

async fn preview_script(arguments: PreviewScript) -> laravel::Result<ToolOutcome> {
    if let Some(refusal) = script_refusal(Some(&arguments.script)) {
        return Ok(Err(refusal));
    }

    let (feed, credentials) = match (arguments.feed_id, arguments.url) {
        (Some(feed_id), _) => match Feed::find(feed_id).await? {
            Some(feed) => match Credentials::open_stored(feed.credentials.as_deref()) {
                Ok(credentials) => (ScriptFeed::from(&feed), credentials),
                Err(error) => return Ok(Err(error.to_string())),
            },
            None => return Ok(Err(no_feed(feed_id))),
        },
        (None, Some(input)) => {
            match feeds::feed_url(&input, Collects::default()).filter(|url| url.chars().count() <= MAX_URL_CHARACTERS) {
                Some(url) => (
                    ScriptFeed {
                        title: url.clone(),
                        url,
                    },
                    None,
                ),
                None => return Ok(Err(feeds::WatchError::NotAnAddress.to_string())),
            }
        }
        (None, None) => return Ok(Err("Give either feed_id or url.".to_owned())),
    };

    Ok(feeds::preview(&feed, credentials.as_ref(), &arguments.script)
        .await
        .map(|outcome| {
            json!({
                "kept": outcome.kept.iter().map(item_summary).collect::<Vec<_>>(),
                "discarded": outcome.discarded.iter().map(item_summary).collect::<Vec<_>>(),
            })
        }))
}

#[derive(Deserialize)]
struct UpdateFeed {
    feed_id: i64,
    title: Option<String>,
    folder: Option<String>,
    script: Option<String>,
    collects: Option<Collects>,
    paused: Option<bool>,
    auth: Option<Parts>,
}

async fn update_feed(arguments: UpdateFeed) -> laravel::Result<ToolOutcome> {
    if let Some(refusal) = script_refusal(arguments.script.as_deref()) {
        return Ok(Err(refusal));
    }

    let Some(mut feed) = Feed::find(arguments.feed_id).await? else {
        return Ok(Err(no_feed(arguments.feed_id)));
    };

    // A tool call spells credentials out in full: there is no form to leave empty
    let credentials = match arguments.auth.map(Parts::credentials).transpose() {
        Ok(None) => Change::Keep,
        Ok(Some(None)) => Change::Remove,
        Ok(Some(Some(credentials))) => Change::Replace(credentials),
        Err(error) => return Ok(Err(error.to_string())),
    };
    let changes = FeedChanges {
        title: arguments.title.as_deref(),
        folder: arguments.folder.as_deref(),
        script: arguments.script.or_else(|| feed.script.clone()),
        collects: arguments.collects,
        credentials,
    };
    let refresh = match feeds::edit(&mut feed, changes).await? {
        Ok(refresh) => refresh,
        Err(error) => return Ok(Err(error.to_string())),
    };

    let refresh = match arguments.paused {
        Some(true) if feed.paused_at.is_none() => {
            feeds::pause(&mut feed).await?;
            refresh
        }
        // Resuming catches the feed up, unless saving the change above already fetched it
        Some(false) if feed.paused_at.is_some() && refresh.is_some() => {
            feeds::unpause(&mut feed).await?;
            refresh
        }
        Some(false) if feed.paused_at.is_some() => Some(feeds::resume(&mut feed).await?),
        _ => refresh,
    };

    Ok(Ok(feed_summary(&feed, refresh.as_ref())))
}

#[derive(Deserialize)]
struct FeedReference {
    feed_id: i64,
}

async fn remove_feed(arguments: FeedReference) -> laravel::Result<ToolOutcome> {
    let Some(feed) = Feed::find(arguments.feed_id).await? else {
        return Ok(Err(no_feed(arguments.feed_id)));
    };

    let title = feed.title.clone();
    feeds::unsubscribe(feed).await?;

    Ok(Ok(json!({ "removed": title })))
}

#[derive(Deserialize)]
struct RefreshFeeds {
    feed_id: Option<i64>,
}

async fn refresh_feeds(arguments: RefreshFeeds) -> laravel::Result<ToolOutcome> {
    let Some(feed_id) = arguments.feed_id else {
        feeds::refresh_all().await?;

        return list_feeds().await;
    };

    let Some(mut feed) = Feed::find(feed_id).await? else {
        return Ok(Err(no_feed(feed_id)));
    };
    let refresh = feeds::refresh(&mut feed).await?;

    Ok(Ok(feed_summary(&feed, Some(&refresh))))
}

#[derive(Deserialize)]
struct ListEntries {
    feed_id: Option<i64>,
    unread_only: Option<bool>,
    limit: Option<u64>,
}

async fn list_entries(arguments: ListEntries) -> laravel::Result<ToolOutcome> {
    let mut entries = Entry::query();
    if let Some(feed_id) = arguments.feed_id {
        entries = entries.filter(Entry::feed_id.eq(feed_id));
    }
    if arguments.unread_only == Some(true) {
        entries = entries.filter(Entry::read_at.is_null());
    }

    let entries: Vec<Value> = entries
        .order_by(col("published_at").desc())
        .limit(arguments.limit.unwrap_or(DEFAULT_ENTRIES).clamp(1, MAX_ENTRIES))
        .get()
        .await?
        .into_iter()
        .map(|entry| {
            json!({
                "id": entry.id,
                "feed_id": entry.feed_id,
                "title": entry.title,
                "url": entry.url,
                "author": entry.author,
                "published_at": entry.published_at,
                "read": entry.read_at.is_some(),
            })
        })
        .collect();

    Ok(Ok(json!({ "entries": entries })))
}

async fn import_feeds(watchlist: Watchlist) -> laravel::Result<ToolOutcome> {
    if watchlist.feeds.len() > MAX_WATCHLIST_FEEDS {
        return Ok(Err(format!(
            "At most {MAX_WATCHLIST_FEEDS} feeds can be imported at once."
        )));
    }

    Ok(Ok(json!(feeds::import(watchlist).await?)))
}

fn script_refusal(script: Option<&str>) -> Option<String> {
    script
        .filter(|script| script.chars().count() > MAX_SCRIPT_CHARACTERS)
        .map(|_| format!("The script is longer than {MAX_SCRIPT_CHARACTERS} characters."))
}

fn no_feed(feed_id: i64) -> String {
    format!("There is no feed with id {feed_id}.")
}

fn feed_summary(feed: &Feed, refresh: Option<&Refresh>) -> Value {
    let refresh = refresh.map(|refresh| match refresh {
        Refresh::Completed { kept, discarded } => json!({ "kept": kept, "discarded": discarded }),
        Refresh::Unchanged => json!({ "unchanged": true }),
        Refresh::Failed(message) => json!({ "error": message }),
    });

    json!({
        "id": feed.id,
        "title": feed.title,
        "folder": feed.folder,
        "url": feed.url,
        "collects": github_releases::watched(&feed.url).map(|(_, collects)| collects),
        "script": feed.script,
        "authenticated": feed.credentials.is_some(),
        "paused": feed.paused_at.is_some(),
        "last_error": feed.last_error,
        "refresh": refresh,
    })
}

fn item_summary(item: &FeedItem) -> Value {
    json!({
        "title": item.title,
        "url": item.url,
        "categories": item.categories,
        "prerelease": item.prerelease,
        "published_at": item.published_at,
    })
}
