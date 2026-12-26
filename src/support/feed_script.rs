use rhai::module_resolvers::DummyModuleResolver;
use rhai::{AST, Array, Dynamic, Engine, Map, Scope};

use crate::models::Feed;
use crate::support::feed_document::{FeedItem, MAX_TITLE_CHARACTERS, MAX_URL_CHARACTERS, truncate};

const MAX_OPERATIONS_PER_ENTRY: u64 = 200_000;
pub const MAX_SCRIPT_CHARACTERS: usize = 20_000;

/// What a feed's script sees about the feed it runs for.
#[derive(Clone, Debug)]
pub struct ScriptFeed {
    pub title: String,
    pub url: String,
}

impl From<&Feed> for ScriptFeed {
    fn from(feed: &Feed) -> Self {
        Self {
            title: feed.title.clone(),
            url: feed.url.clone(),
        }
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct ScriptOutcome {
    pub kept: Vec<FeedItem>,
    pub discarded: Vec<FeedItem>,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum ScriptError {
    #[error("The script does not compile: {0}")]
    Compile(String),
    #[error("The script failed on \"{title}\": {message}")]
    Runtime { title: String, message: String },
}

pub fn check(source: &str) -> Result<(), ScriptError> {
    compile(&engine(), source).map(|_| ())
}

/// Runs the script once per item. Returning `false` discards the item; changes to
/// `entry.title`, `entry.url`, `entry.author` and `entry.content` are kept.
pub fn run(source: &str, feed: &ScriptFeed, items: Vec<FeedItem>) -> Result<ScriptOutcome, ScriptError> {
    let engine = engine();
    let ast = compile(&engine, source)?;
    let mut outcome = ScriptOutcome::default();

    for item in items {
        let mut scope = Scope::new();
        scope.push_constant("feed", feed_map(feed));
        scope.push("entry", entry_map(&item));

        let verdict = engine
            .eval_ast_with_scope::<Dynamic>(&mut scope, &ast)
            .map_err(|error| ScriptError::Runtime {
                title: item.title.clone(),
                message: error.to_string(),
            })?;

        if verdict.as_bool() == Ok(false) {
            outcome.discarded.push(item);
            continue;
        }

        let changes = scope.get_value::<Map>("entry").unwrap_or_default();
        outcome.kept.push(apply_changes(item, &changes));
    }

    Ok(outcome)
}

/// A sandbox: no modules, no `eval`, and a bounded amount of work and memory per entry.
fn engine() -> Engine {
    let mut engine = Engine::new();

    engine.set_module_resolver(DummyModuleResolver::new());
    engine.disable_symbol("eval");
    engine.set_max_operations(MAX_OPERATIONS_PER_ENTRY);
    engine.set_max_call_levels(32);
    engine.set_max_expr_depths(64, 32);
    engine.set_max_string_size(1_000_000);
    engine.set_max_array_size(10_000);
    engine.set_max_map_size(1_000);
    engine.on_print(|text| tracing::debug!(output = text, "feed script print"));
    engine.on_debug(|text, _, position| tracing::debug!(output = text, %position, "feed script debug"));

    engine
}

fn compile(engine: &Engine, source: &str) -> Result<AST, ScriptError> {
    engine
        .compile(source)
        .map_err(|error| ScriptError::Compile(error.to_string()))
}

fn feed_map(feed: &ScriptFeed) -> Map {
    let mut map = Map::new();
    map.insert("title".into(), feed.title.clone().into());
    map.insert("url".into(), feed.url.clone().into());

    map
}

fn entry_map(item: &FeedItem) -> Map {
    let categories: Array = item.categories.iter().cloned().map(Dynamic::from).collect();

    let mut map = Map::new();
    map.insert("title".into(), item.title.clone().into());
    map.insert("url".into(), item.url.clone().into());
    map.insert("author".into(), item.author.clone().unwrap_or_default().into());
    map.insert("content".into(), item.content.clone().unwrap_or_default().into());
    map.insert("categories".into(), categories.into());
    map.insert("prerelease".into(), item.prerelease.into());
    map.insert("published_at".into(), item.published_at.to_string().into());

    map
}

fn apply_changes(item: FeedItem, changes: &Map) -> FeedItem {
    let text = |field: &str| changes.get(field).and_then(|value| value.clone().into_string().ok());
    let filled = |value: String| Some(value).filter(|value| !value.trim().is_empty());

    FeedItem {
        title: text("title")
            .and_then(filled)
            .map_or(item.title, |title| truncate(&title, MAX_TITLE_CHARACTERS)),
        url: text("url")
            .filter(|url| url.starts_with("http://") || url.starts_with("https://"))
            .map_or(item.url, |url| truncate(&url, MAX_URL_CHARACTERS)),
        author: text("author").map_or(item.author, filled),
        content: text("content").map_or(item.content, filled),
        ..item
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed() -> ScriptFeed {
        ScriptFeed {
            title: "Example".to_owned(),
            url: "https://example.com/feed.xml".to_owned(),
        }
    }

    fn item(title: &str) -> FeedItem {
        FeedItem {
            guid: title.to_owned(),
            title: title.to_owned(),
            url: "https://example.com/post".to_owned(),
            author: Some("Taylor".to_owned()),
            content: Some("<p>Body</p>".to_owned()),
            categories: vec!["news".to_owned()],
            prerelease: false,
            published_at: "2026-12-20T10:00:00Z".parse().expect("a valid timestamp"),
        }
    }

    #[test]
    fn returning_false_discards_the_entry() {
        let outcome = run(
            r#"if entry.title.contains("Sponsored") { return false; }"#,
            &feed(),
            vec![item("Sponsored: buy this"), item("A real post")],
        )
        .expect("the script runs");

        assert_eq!(outcome.discarded, vec![item("Sponsored: buy this")]);
        assert_eq!(outcome.kept, vec![item("A real post")]);
    }

    #[test]
    fn a_script_without_a_verdict_keeps_every_entry() {
        let outcome =
            run("let seen = entry.title.len();", &feed(), vec![item("A real post")]).expect("the script runs");

        assert_eq!(outcome.kept, vec![item("A real post")]);
        assert!(outcome.discarded.is_empty());
    }

    #[test]
    fn changed_fields_are_kept() {
        let outcome = run(
            r#"entry.title = `[${feed.title}] ${entry.title}`; entry.author = ""; entry.content = "<b>New</b>";"#,
            &feed(),
            vec![item("Release")],
        )
        .expect("the script runs");

        assert_eq!(outcome.kept[0].title, "[Example] Release");
        assert_eq!(outcome.kept[0].author, None);
        assert_eq!(outcome.kept[0].content.as_deref(), Some("<b>New</b>"));
    }

    #[test]
    fn an_empty_title_and_a_non_web_url_are_ignored() {
        let outcome = run(
            r#"entry.title = ""; entry.url = "javascript:alert(1)";"#,
            &feed(),
            vec![item("Release")],
        )
        .expect("the script runs");

        assert_eq!(outcome.kept, vec![item("Release")]);
    }

    #[test]
    fn categories_and_the_date_can_be_read() {
        let outcome = run(
            r#"entry.categories.contains("news") && entry.published_at.starts_with("2026")"#,
            &feed(),
            vec![item("Release")],
        )
        .expect("the script runs");

        assert_eq!(outcome.kept.len(), 1);
    }

    #[test]
    fn a_syntax_error_is_reported_before_running() {
        assert!(matches!(check("if entry.title {"), Err(ScriptError::Compile(_))));
        assert_eq!(check("entry.title.len() > 3"), Ok(()));
    }

    #[test]
    fn a_runtime_error_names_the_entry() {
        let error = run("entry.missing.call()", &feed(), vec![item("Release")]).expect_err("the script fails");

        assert!(matches!(error, ScriptError::Runtime { title, .. } if title == "Release"));
    }

    #[test]
    fn an_endless_loop_is_stopped() {
        let error = run("loop { }", &feed(), vec![item("Release")]).expect_err("the script is stopped");

        assert!(matches!(error, ScriptError::Runtime { .. }));
    }

    #[test]
    fn modules_and_eval_are_unavailable() {
        assert!(run(r#"import "secrets" as secrets;"#, &feed(), vec![item("Release")]).is_err());
        assert!(run(r#"eval("1 + 1")"#, &feed(), vec![item("Release")]).is_err());
    }
}
