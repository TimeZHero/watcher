interface Input {
    name: string;
    meaning: string;
}

interface Group {
    title: string;
    inputs: Input[];
}

const GROUPS: Group[] = [
    {
        title: 'The script can read and change',
        inputs: [
            { name: 'entry.title', meaning: 'text' },
            { name: 'entry.url', meaning: 'text' },
            { name: 'entry.author', meaning: 'text, may be empty' },
            { name: 'entry.content', meaning: 'HTML, may be empty' },
        ],
    },
    {
        title: 'The script can only read',
        inputs: [
            { name: 'entry.categories', meaning: 'list of text; labels for an issue' },
            { name: 'entry.prerelease', meaning: 'true for a GitHub pre-release' },
            { name: 'entry.published_at', meaning: 'text, ISO 8601' },
            { name: 'feed.title', meaning: 'text' },
            { name: 'feed.url', meaning: 'text' },
        ],
    },
];

/** What a script can use, with the values of the feed's newest entry once one is known. */
export default function ScriptInputs({ sample }: { sample: Record<string, string> | null }) {
    return (
        <div className="script-inputs">
            {GROUPS.map((group) => (
                <div className="field" key={group.title}>
                    <span className="field-label">{group.title}</span>
                    <dl>
                        {group.inputs.map((input) => {
                            const value = sample?.[input.name] ?? input.meaning;

                            return (
                                <div key={input.name}>
                                    <dt title={input.meaning}>
                                        <code>{input.name}</code>
                                    </dt>
                                    <dd title={value}>{value === '' ? 'empty' : value}</dd>
                                </div>
                            );
                        })}
                    </dl>
                </div>
            ))}
        </div>
    );
}
