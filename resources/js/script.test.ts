import { expect, test } from 'vite-plus/test';
import { expressionAt, expressionToShow, matching, writingAt } from './script';

/** `|` marks the cursor. */
function at(marked: string): string | null {
    return expressionAt(marked.replace('|', ''), marked.indexOf('|'));
}

test.each([
    ['feed.title|', 'feed.title'],
    ['entry.title.to_lower()|', 'entry.title.to_lower()'],
    ['entry.ti|tle.to_lower()', 'entry.title'],
    ['entry.title.|', 'entry.title'],
    ['entry.title.contains("be|', 'entry.title'],
    ['!entry.title.to_lower().contains("a) b")|', 'entry.title.to_lower().contains("a) b")'],
    ['entry.title.contains(feed.ti|tle)', 'feed.title'],
    ['entry.categories[0]|', 'entry.categories[0]'],
    ['entry.title = `[${feed.title|}]`;', 'feed.title'],
    ['if entry.prerelease { |', 'entry.prerelease'],
    ['entry.title\nentry.url|', 'entry.url'],
])('at "%s" the expression is %s', (marked, expression) => {
    expect(at(marked)).toBe(expression);
});

test.each(['|', 'entry|', 'let total = 1;|', 'my_entry.title|', 'entry.title;\nlet x = 1;|'])(
    'at "%s" there is no expression',
    (marked) => {
        expect(at(marked)).toBeNull();
    },
);

function writing(marked: string) {
    return writingAt(marked.replace('|', ''), marked.indexOf('|'));
}

test.each([
    ['en|', null, 'en'],
    ['!fe|', null, 'fe'],
    ['entry.|', 'entry', ''],
    ['entry.ti|', 'entry', 'ti'],
    ['entry.title.to_lo|', 'entry.title', 'to_lo'],
    ['entry.title.to_lower().|', 'entry.title.to_lower()', ''],
    ['entry.title.contains(feed.|)', 'feed', ''],
    ['entry.title = `[${feed.ti|}]`;', 'feed', 'ti'],
])('at "%s" a name on %s starting with "%s" is being written', (marked, receiver, prefix) => {
    expect(writing(marked)).toMatchObject({ receiver, prefix });
});

test.each(['|', 'entry.ti|tle', '// entry.|', 'entry.title.to_lower()|', 'other.|', '"en|"'])(
    'at "%s" no name is being written',
    (marked) => {
        expect(writing(marked)).toBeNull();
    },
);

test('only completions that go on from what is written are offered', () => {
    const offered = [
        { name: 'title', before: 'title', after: '', meaning: '', value: 'One' },
        { name: 'trim', before: 'trim()', after: '', meaning: '', value: null },
    ];
    const names = (prefix: string, receiver: string | null = 'entry') =>
        matching({ receiver, prefix, start: 0 }, offered).map((completion) => completion.name);

    expect(names('')).toEqual(['title', 'trim']);
    expect(names('ti')).toEqual(['title']);
    expect(names('title')).toEqual([]);
    expect(names('trim')).toEqual(['trim']);
    expect(names('f', null)).toEqual(['feed']);
});

test.each([
    ['entry.ti|', null],
    ['entry.title|', 'entry.title'],
    ['entry.titel|', 'entry.titel'],
    ['entry.title.to_lo|', 'entry.title'],
    ['entry.title.to_lower()|', 'entry.title.to_lower()'],
])('while writing "%s" the value shown is of %s', (marked, expression) => {
    expect(expressionToShow(marked.replace('|', ''), marked.indexOf('|'), ['entry.title', 'entry.url'])).toBe(
        expression,
    );
});
