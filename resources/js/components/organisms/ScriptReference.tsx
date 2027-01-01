const EXAMPLE = `// Skip pre-releases and tag what is left
if entry.prerelease || entry.title.to_lower().contains("beta") {
    return false;
}
entry.title = \`[\${feed.title}] \${entry.title}\`;`;

export default function ScriptReference() {
    return (
        <details className="reference">
            <summary>How to write a script</summary>
            <ul>
                <li>
                    It is{' '}
                    <a href="https://rhai.rs/book/" target="_blank" rel="noopener noreferrer">
                        Rhai
                    </a>
                    , run once per entry on every refresh.
                </li>
                <li>
                    End with <code>false</code> or <code>return false</code> to discard the entry, even one already
                    stored. Anything else keeps it.
                </li>
                <li>
                    Assign to a field it can change, as in <code>entry.title = "New"</code>, to change what is stored.
                </li>
                <li>A script that fails stops the refresh and shows the error on the feed.</li>
            </ul>
            <pre>
                <code>{EXAMPLE}</code>
            </pre>
        </details>
    );
}
