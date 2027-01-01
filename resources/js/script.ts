import type { Completion } from './types';

const ROOT = /(?<![\w.])(?:entry|feed)\b/g;
const PROPERTY = /\s*\.\s*[A-Za-z_]\w*/y;
const CLOSING: Record<string, string> = { '(': ')', '[': ']', '{': '}' };

/** Where the string that opens at `start` ends, or `null` when it is not closed yet. */
function endOfString(source: string, start: number): number | null {
    for (let index = start + 1; index < source.length; index += 1) {
        if (source[index] === '\\') {
            index += 1;
        } else if (source[index] === source[start]) {
            return index + 1;
        }
    }

    return null;
}

/** Where the bracket that opens at `start` ends, strings inside it included, or `null` when it is not closed yet. */
function endOfBracket(source: string, start: number): number | null {
    const expected: string[] = [];
    let index = start;

    while (index < source.length) {
        const character = source.charAt(index);
        if ('"\'`'.includes(character)) {
            const end = endOfString(source, index);
            if (end === null) {
                return null;
            }
            index = end;
            continue;
        }

        const closing = CLOSING[character];
        if (closing !== undefined) {
            expected.push(closing);
        } else if (character === expected.at(-1)) {
            expected.pop();
            if (expected.length === 0) {
                return index + 1;
            }
        }
        index += 1;
    }

    return null;
}

/** The ends of `entry`, `entry.title`, `entry.title.to_lower()` and so on, for the chain that starts at `start`. */
function segmentEnds(source: string, start: number, rootLength: number): number[] {
    const ends = [start + rootLength];

    for (;;) {
        const last = ends.at(-1) ?? start;
        PROPERTY.lastIndex = last;
        const property = PROPERTY.exec(source);
        const nameEnd = property === null ? last : last + property[0].length;
        const opens = source[nameEnd] === (property === null ? '[' : '(');
        const end = opens ? endOfBracket(source, nameEnd) : nameEnd;

        if (end === null || end === last) {
            return ends;
        }
        ends.push(end);
    }
}

/**
 * The expression on `entry` or `feed` the cursor is on, up to the part it touches: with the cursor in `title` of
 * `entry.title.to_lower()` it is `entry.title`. While the next part is unfinished it stays what is complete before it.
 */
export function expressionAt(source: string, cursor: number): string | null {
    const lineStart = source.lastIndexOf('\n', cursor - 1) + 1;
    let found: string | null = null;

    for (const match of source.matchAll(ROOT)) {
        if (match.index > cursor) {
            break;
        }

        const ends = segmentEnds(source, match.index, match[0].length);
        const touched = ends.find((end) => cursor <= end);
        const isOnTheLine = match.index >= lineStart;
        if (touched !== undefined || isOnTheLine) {
            found = source.slice(match.index, touched ?? ends.at(-1));
        }
    }

    // The maps themselves would only print everything they hold
    return found === 'entry' || found === 'feed' ? null : found;
}

export interface Writing {
    /** What stands before the dot, or `null` while `entry` or `feed` itself is being written. */
    receiver: string | null;
    /** What is already written of the name, and where it starts. */
    prefix: string;
    start: number;
}

/** The name being written at the cursor: after a dot, or the first letters of `entry` or `feed`. */
export function writingAt(source: string, cursor: number): Writing | null {
    const before = source.slice(0, cursor);
    const line = before.slice(before.lastIndexOf('\n') + 1);
    const prefix = /[A-Za-z_]?\w*$/.exec(before)?.[0] ?? '';
    const start = cursor - prefix.length;
    if (/^\s*\/\//.test(line) || /^\w/.test(source.slice(cursor))) {
        return null;
    }

    if (before[start - 1] !== '.') {
        return prefix !== '' && /(?:^|[^\w"'])$/.test(before.slice(0, start))
            ? { receiver: null, prefix, start }
            : null;
    }

    const head = before.slice(0, start - 1);
    const receiver = [...head.matchAll(ROOT)]
        .filter((match) => segmentEnds(head, match.index, match[0].length).at(-1) === head.length)
        .map((match) => head.slice(match.index))
        .at(-1);

    return receiver === undefined ? null : { receiver, prefix, start };
}

const ROOTS: Completion[] = [
    { name: 'entry', before: 'entry', after: '', meaning: 'the entry the script runs on', value: null },
    { name: 'feed', before: 'feed', after: '', meaning: 'the feed it comes from', value: null },
];

/** The completions that go on from what is written. One that would add nothing is left out, so Enter stays a new line. */
export function matching(writing: Writing, offered: Completion[]): Completion[] {
    return (writing.receiver === null ? ROOTS : offered).filter(
        (completion) =>
            completion.name.startsWith(writing.prefix) && completion.before + completion.after !== writing.prefix,
    );
}

/** The expression to show the value of. A name still being written would only fail, so what it is called on is shown. */
export function expressionToShow(source: string, cursor: number, fields: string[]): string | null {
    const writing = writingAt(source, cursor);
    const isField = writing?.receiver === 'entry' || writing?.receiver === 'feed';
    if (writing === null || writing.receiver === null || isField) {
        const expression = expressionAt(source, cursor);
        const isUnfinished =
            isField &&
            expression !== null &&
            !fields.includes(expression) &&
            fields.some((field) => field.startsWith(expression));

        return isUnfinished ? null : expression;
    }

    return writing.receiver;
}
