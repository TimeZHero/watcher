# Context

## Language

**Feed**:
An address that serves a list of entries in RSS, Atom or JSON Feed. A GitHub repository is watched through its published releases.

**Entry**:
One item a feed publishes: a post, a release. Identified within its feed by the feed's own identifier (`guid`).

**Watch**:
To add a feed so that its entries are collected.

**Refresh**:
Fetching a feed, running its script and storing the result.

**Unchanged**:
A refresh the server answered with "nothing new since last time", so the feed was not read again.

**Validators**:
What a server says identifies the version of a feed it served (`ETag`, `Last-Modified`), sent back on the next refresh to ask whether anything changed.

**Credentials**:
What a feed that is not public needs with every request: a username and password (Basic), a token (Bearer), or a header the publisher names.

**Script**:
Rhai code attached to one feed, run once per entry on every refresh.

**Sample**:
The newest entry of a feed as last served, before its script. Each refresh replaces it. A feed that has none yet uses its newest stored entry.

**Trial**:
Running an unsaved script on the sample while it is being written. Unlike a preview, it makes no request and covers one entry.

**Discard**:
A script's decision to drop an entry. A discarded entry is not stored, and is deleted if it already was.

**Read / Unread**:
Whether the owner has dealt with an entry. A refresh never changes it.

**Release / Tag**:
A release is a version a GitHub repository has published; a tag is only a marker in its history. Watching a repository collects releases. A pre-release is a release its maintainers flagged as not final.

**Collects**:
What a watched GitHub repository's feed lists: its releases (the default) or its tags.

**Issue**:
A GitHub issue or pull request watched for its status. Each status it takes (opened, closed with its reason, merged, reopened) is one entry; comments are not.

**Folder**:
A name the owner groups feeds under. A feed is in one folder or in none, and a folder exists for as long as a feed names it.
_Italian_: Cartella

**Pause / Resume**:
A paused feed keeps its entries but is no longer refreshed on its own. Resuming undoes it and refreshes the feed.

**Watchlist**:
Every feed with its title, folder, script and pause state, as one exported or imported JSON file. It holds no entries.

**Prune**:
Deleting every entry of a feed beyond its 10 newest.

**Internal address**:
An address that is not on the public internet: loopback, private, link-local and other special-purpose ranges. Feeds are never requested from one.

**Due**:
A feed is due when it was never refreshed or its last refresh is at least 6 hours old. Only due feeds refresh on their own. An unreachable feed (its address could not be reached at the last refresh) is due sooner: at every check during its first hour, every 5 minutes after it.

**Standalone**:
A release binary: it carries its own pages and keeps its database, key and logs in the data folder.

**Data folder**:
Where a standalone binary keeps everything it writes: `~/Library/Application Support/watcher` on macOS.

**Update**:
A published release newer than the running version. Found by a daily check or on request, installed only when the owner asks.
_Italian_: Aggiornamento

## Invariants

- An entry belongs to exactly one feed; removing the feed removes its entries.
- A refresh that fails (unreachable feed, failing script) changes no entries.
- Entries a feed no longer serves stay stored until they are pruned.
- Importing a watchlist adds and updates feeds; it never removes one.
- Stored entry content is already sanitized HTML.
