use std::collections::BTreeMap;

use rhai::module_resolvers::DummyModuleResolver;
use rhai::{AST, Array, Dynamic, Engine, Map, Scope};
use serde::Serialize;

use crate::models::Feed;
use crate::support::feed_document::{FeedItem, MAX_TITLE_CHARACTERS, MAX_URL_CHARACTERS, truncate};

const MAX_OPERATIONS_PER_ENTRY: u64 = 200_000;
pub const MAX_SCRIPT_CHARACTERS: usize = 20_000;
const MAX_SHOWN_CHARACTERS: usize = 300;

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
        let mut scope = scope(feed, &item);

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

/// What the editor sends after a pause in typing.
#[derive(Default)]
pub struct Typing<'input> {
    pub script: &'input str,
    pub expression: Option<&'input str>,
    /// What stands before the dot being completed.
    pub receiver: Option<&'input str>,
}

/// What a script does to one entry, for showing it while the script is being written.
#[derive(Debug, PartialEq, Serialize)]
pub struct Trial {
    pub expression: Option<Shown>,
    pub completions: Vec<Completion>,
    pub outcome: TriedOutcome,
}

/// Something that can follow a dot.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Completion {
    pub name: String,
    /// What is written before and after where the cursor goes.
    pub before: String,
    pub after: String,
    pub meaning: String,
    /// What it gives for the sample entry, when it needs no arguments.
    pub value: Option<String>,
}

struct Method {
    before: &'static str,
    after: &'static str,
    meaning: &'static str,
    /// Changes the text it is called on and returns nothing, so it is only of use on a field of the entry.
    in_place: bool,
}

const fn method(before: &'static str, after: &'static str, meaning: &'static str) -> Method {
    Method {
        before,
        after,
        meaning,
        in_place: false,
    }
}

const fn in_place(before: &'static str, after: &'static str, meaning: &'static str) -> Method {
    Method {
        in_place: true,
        ..method(before, after, meaning)
    }
}

const TEXT_METHODS: [Method; 12] = [
    method("contains(\"", "\")", "true when the text is in it"),
    method("starts_with(\"", "\")", "true when it begins with the text"),
    method("ends_with(\"", "\")", "true when it ends with the text"),
    method("to_lower()", "", "in lowercase"),
    method("to_upper()", "", "in uppercase"),
    method("len()", "", "number of characters"),
    method("is_empty()", "", "true when there is no text"),
    method("index_of(\"", "\")", "where the text starts, or -1"),
    method("sub_string(", ")", "from a position, and how many: 0, 10"),
    method("split(\"", "\")", "list of the parts between the text"),
    in_place("replace(\"", "\", \"\")", "changes the field: one text for another"),
    in_place("trim()", "", "changes the field: no spaces around it"),
];

const LIST_METHODS: [Method; 5] = [
    method("contains(\"", "\")", "true when it is in the list"),
    method("some(|item| item.contains(\"", "\"))", "true when any item passes"),
    method("all(|item| item.contains(\"", "\"))", "true when every item passes"),
    method("len()", "", "number of items"),
    method("is_empty()", "", "true when there are no items"),
];

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shown {
    Value(String),
    Error(String),
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TriedOutcome {
    /// The fields the script changed, by name, with their new value.
    Kept(BTreeMap<String, String>),
    Discarded,
    Error(String),
}

pub fn attempt(typing: &Typing<'_>, feed: &ScriptFeed, item: FeedItem) -> Trial {
    let engine = engine();
    let expression = typing
        .expression
        .map(|expression| evaluate(&engine, expression, feed, &item));
    let completions = typing
        .receiver
        .map(|receiver| completions(&engine, receiver, feed, &item))
        .unwrap_or_default();
    let before = readable(feed, &item);

    let outcome = match run(typing.script, feed, vec![item]) {
        Ok(outcome) => match outcome.kept.first() {
            Some(kept) => TriedOutcome::Kept(
                readable(feed, kept)
                    .into_iter()
                    .filter(|(name, value)| before.get(name) != Some(value))
                    .collect(),
            ),
            None => TriedOutcome::Discarded,
        },
        Err(ScriptError::Compile(message) | ScriptError::Runtime { message, .. }) => TriedOutcome::Error(message),
    };

    Trial {
        expression,
        completions,
        outcome,
    }
}

/// Everything a script can read, by the name it reads it with.
pub fn readable(feed: &ScriptFeed, item: &FeedItem) -> BTreeMap<String, String> {
    let named = |owner: &'static str, map: Map| {
        map.into_iter()
            .map(move |(field, value)| (format!("{owner}.{field}"), shown(&value)))
    };

    named("entry", entry_map(item))
        .chain(named("feed", feed_map(feed)))
        .collect()
}

fn evaluate(engine: &Engine, expression: &str, feed: &ScriptFeed, item: &FeedItem) -> Shown {
    let mut scope = scope(feed, item);

    match value_of(engine, expression, &mut scope) {
        Ok(value) if value.is_unit() => Shown::Value(changed_field(&scope, item).unwrap_or_else(|| shown(&value))),
        Ok(value) => Shown::Value(shown(&value)),
        Err(message) => Shown::Error(message),
    }
}

fn value_of(engine: &Engine, expression: &str, scope: &mut Scope<'_>) -> Result<Dynamic, String> {
    let ast = engine
        .compile_expression(expression)
        .map_err(|error| error.err_type().to_string())?;

    engine.eval_ast_with_scope(scope, &ast).map_err(|mut error| {
        // A position within the expression says nothing about where it is in the script
        error.clear_position();
        error.to_string()
    })
}

/// A method that works in place returns nothing: what it did is in the field it was called on.
fn changed_field(scope: &Scope<'_>, item: &FeedItem) -> Option<String> {
    let before = entry_map(item);

    scope
        .get_value::<Map>("entry")?
        .into_iter()
        .map(|(field, value)| (shown(&value), before.get(&field).map(shown)))
        .find(|(after, before)| Some(after) != before.as_ref())
        .map(|(after, _)| after)
}

fn completions(engine: &Engine, receiver: &str, feed: &ScriptFeed, item: &FeedItem) -> Vec<Completion> {
    let Ok(value) = value_of(engine, receiver, &mut scope(feed, item)) else {
        return Vec::new();
    };
    if let Some(fields) = value.read_lock::<Map>() {
        return fields.iter().map(|(name, value)| field(name, value)).collect();
    }

    let methods: &[Method] = if value.is_string() {
        &TEXT_METHODS
    } else if value.is_array() {
        &LIST_METHODS
    } else {
        &[]
    };
    let is_entry_field = receiver
        .strip_prefix("entry.")
        .is_some_and(|name| entry_map(item).contains_key(name));

    methods
        .iter()
        .filter(|method| !method.in_place || is_entry_field)
        .map(|method| {
            let value = method.after.is_empty().then(|| {
                let expression = format!("{receiver}.{}", method.before);
                let mut scope = scope(feed, item);
                let value = value_of(engine, &expression, &mut scope).ok()?;

                if method.in_place {
                    value_of(engine, receiver, &mut scope).ok().map(|value| shown(&value))
                } else {
                    Some(shown(&value))
                }
            });

            Completion {
                name: method.before.split('(').next().unwrap_or_default().to_owned(),
                before: method.before.to_owned(),
                after: method.after.to_owned(),
                meaning: method.meaning.to_owned(),
                value: value.flatten(),
            }
        })
        .collect()
}

fn field(name: &str, value: &Dynamic) -> Completion {
    Completion {
        name: name.to_owned(),
        before: name.to_owned(),
        after: String::new(),
        meaning: String::new(),
        value: Some(shown(value)),
    }
}

fn shown(value: &Dynamic) -> String {
    let text = if value.is_unit() {
        "nothing".to_owned()
    } else {
        value.to_string()
    };

    truncate(&text, MAX_SHOWN_CHARACTERS)
}

fn scope(feed: &ScriptFeed, item: &FeedItem) -> Scope<'static> {
    let mut scope = Scope::new();
    scope.push_constant("feed", feed_map(feed));
    scope.push("entry", entry_map(item));

    scope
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
    engine.set_max_array_size(1_000);
    engine.set_max_map_size(500);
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
    fn a_trial_shows_the_expression_and_what_the_script_does() {
        let tried = |script: &str, expression: &str| {
            let typing = Typing {
                script,
                expression: Some(expression),
                receiver: None,
            };
            attempt(&typing, &feed(), item("Release Candidate"))
        };

        let trial = tried("entry.title = entry.title.to_upper();", "entry.title.to_lower()");
        assert_eq!(trial.expression, Some(Shown::Value("release candidate".to_owned())));
        assert_eq!(
            trial.outcome,
            TriedOutcome::Kept([("entry.title".to_owned(), "RELEASE CANDIDATE".to_owned())].into())
        );

        let trial = tried(r#"!entry.title.contains("Candidate")"#, "entry.nowhere");
        assert_eq!(trial.expression, Some(Shown::Value("nothing".to_owned())));
        assert_eq!(trial.outcome, TriedOutcome::Discarded);

        let trial = tried("if entry.title {", "entry.title.to_lowr()");
        assert!(matches!(trial.outcome, TriedOutcome::Error(_)));
        let Some(Shown::Error(message)) = trial.expression else {
            panic!("the expression fails");
        };
        assert!(message.contains("to_lowr"));
        assert!(!message.contains("position"));
    }

    #[test]
    fn an_expression_has_the_limits_of_a_script() {
        for expression in [r#"eval("1 + 1")"#, "{ loop {} }"] {
            let typing = Typing {
                expression: Some(expression),
                ..Typing::default()
            };
            let trial = attempt(&typing, &feed(), item("Release"));

            assert!(matches!(trial.expression, Some(Shown::Error(_))), "{expression}");
        }
    }

    fn completed(receiver: &str) -> Vec<Completion> {
        completions(&engine(), receiver, &feed(), &item(" Release "))
    }

    fn value_named(completions: &[Completion], name: &str) -> Option<String> {
        completions
            .iter()
            .find(|completion| completion.name == name)
            .unwrap_or_else(|| panic!("{name} is offered"))
            .value
            .clone()
    }

    #[test]
    fn fields_and_methods_are_offered_with_their_value() {
        assert_eq!(value_named(&completed("feed"), "title").as_deref(), Some("Example"));
        assert_eq!(completed("entry").len(), 7);

        let methods = completed("entry.title");
        assert_eq!(value_named(&methods, "to_lower").as_deref(), Some(" release "));
        assert_eq!(value_named(&methods, "trim").as_deref(), Some("Release"));
        assert_eq!(value_named(&methods, "contains"), None);

        assert_eq!(value_named(&completed("entry.categories"), "len").as_deref(), Some("1"));
        assert!(completed("entry.prerelease").is_empty());
        assert!(completed("entry.title.to_lowr()").is_empty());
    }

    #[test]
    fn a_method_that_works_in_place_is_offered_only_on_a_field_of_the_entry() {
        for receiver in ["feed.title", "entry.title.to_lower()"] {
            assert!(
                completed(receiver).iter().all(|completion| completion.name != "trim"),
                "{receiver}"
            );
        }

        assert_eq!(
            evaluate(&engine(), "entry.title.trim()", &feed(), &item(" Release ")),
            Shown::Value("Release".to_owned())
        );
    }

    #[test]
    fn every_method_offered_exists() {
        for receiver in ["entry.title", "entry.categories"] {
            for completion in completed(receiver) {
                let argument = match completion.name.as_str() {
                    _ if completion.after.is_empty() => "",
                    "sub_string" => "0, 3",
                    _ => "a",
                };
                let expression = format!("{receiver}.{}{argument}{}", completion.before, completion.after);
                let shown = evaluate(&engine(), &expression, &feed(), &item("Release"));

                assert!(matches!(shown, Shown::Value(_)), "{expression}: {shown:?}");
            }
        }
    }

    #[test]
    fn everything_a_script_reads_is_listed_by_name() {
        let values = readable(&feed(), &item("Release"));

        assert_eq!(values["feed.title"], "Example");
        assert_eq!(values["entry.categories"], r#"["news"]"#);
        assert_eq!(values["entry.prerelease"], "false");
        assert_eq!(values.len(), 9);
    }

    #[test]
    fn modules_and_eval_are_unavailable() {
        assert!(run(r#"import "secrets" as secrets;"#, &feed(), vec![item("Release")]).is_err());
        assert!(run(r#"eval("1 + 1")"#, &feed(), vec![item("Release")]).is_err());
    }
}
