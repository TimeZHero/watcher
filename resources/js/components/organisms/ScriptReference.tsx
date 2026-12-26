const EXAMPLE = `// Skip pre-releases and tag what is left
if entry.prerelease || entry.title.to_lower().contains("beta") {
    return false;
}
entry.title = \`[\${feed.title}] \${entry.title}\`;`;

export default function ScriptReference() {
    return (
        <details className="card reference">
            <summary>How to write a script</summary>
            <p>
                The script is{' '}
                <a href="https://rhai.rs/book/" rel="noopener noreferrer">
                    Rhai
                </a>{' '}
                and runs once for every entry the feed serves, each time the feed is refreshed.
            </p>
            <ul>
                <li>
                    End with <code>false</code> or <code>return false</code> to discard the entry. Anything else keeps
                    it.
                </li>
                <li>
                    Assign to <code>entry.title</code>, <code>entry.url</code>, <code>entry.author</code> or{' '}
                    <code>entry.content</code> to change what is stored.
                </li>
                <li>
                    Read <code>entry.categories</code> (a list), <code>entry.prerelease</code> (true only for a GitHub
                    pre-release), <code>entry.published_at</code> (ISO 8601 text), <code>feed.title</code> and{' '}
                    <code>feed.url</code>.
                </li>
                <li>
                    A discarded entry that was already stored is removed. A script that fails stops the refresh and
                    shows the error on the feed.
                </li>
            </ul>
            <pre>
                <code>{EXAMPLE}</code>
            </pre>
        </details>
    );
}
