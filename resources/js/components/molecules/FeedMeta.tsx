import type { Source } from '../../types';
import Time from '../atoms/Time';

interface Props {
    source: Source;
    entries?: number;
    lastFetchedAt: string | null;
}

export default function FeedMeta({ source, entries, lastFetchedAt }: Props) {
    return (
        <span className="meta">
            <span className="source">{source.label}</span>
            {entries !== undefined && <span>{entries === 1 ? '1 entry' : `${entries} entries`}</span>}
            {lastFetchedAt === null ? (
                <span>Never refreshed</span>
            ) : (
                <span>
                    Refreshed <Time at={lastFetchedAt} />
                </span>
            )}
        </span>
    );
}
