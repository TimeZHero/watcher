import { useNow } from '../../hooks/useNow';
import { period } from '../../time';
import type { Entry } from '../../types';
import EntryItem from './EntryItem';

interface Props {
    entries: Entry[];
    isRead: (entry: Entry) => boolean;
    showsFeed: boolean;
    onRead: (entry: Entry, isRead: boolean) => void;
}

interface Group {
    period: string;
    entries: Entry[];
}

/** Entries arrive newest first, so each period is one run of neighbours. */
function byPeriod(entries: Entry[], now: number): Group[] {
    const groups: Group[] = [];

    for (const entry of entries) {
        const entryPeriod = period(entry.published_at, now);
        const latest = groups.at(-1);

        if (latest?.period === entryPeriod) {
            latest.entries.push(entry);
        } else {
            groups.push({ period: entryPeriod, entries: [entry] });
        }
    }

    return groups;
}

export default function EntryList({ entries, isRead, showsFeed, onRead }: Props) {
    const now = useNow();

    return (
        <>
            {byPeriod(entries, now).map((group) => (
                <section key={group.period} className="entry-group">
                    <h2 className="group-title">{group.period}</h2>
                    <ul className="list">
                        {group.entries.map((entry) => (
                            <EntryItem
                                key={entry.id}
                                entry={entry}
                                isRead={isRead(entry)}
                                showsFeed={showsFeed}
                                onRead={onRead}
                            />
                        ))}
                    </ul>
                </section>
            ))}
        </>
    );
}
