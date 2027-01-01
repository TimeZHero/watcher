import type { Source } from '../../types';
import Badge from '../atoms/Badge';

interface Props {
    source: Source;
    hasScript: boolean;
    hasCredentials: boolean;
    isPaused: boolean;
}

/** What sets a feed apart, shown next to its title. */
export default function FeedBadges({ source, hasScript, hasCredentials, isPaused }: Props) {
    return (
        <>
            {source.collects !== null && <Badge>{source.collects}</Badge>}
            {source.is_issue && <Badge>Issue</Badge>}
            {hasScript && <Badge tone="primary">Scripted</Badge>}
            {hasCredentials && <Badge>Signed in</Badge>}
            {isPaused && <Badge tone="danger">Paused</Badge>}
        </>
    );
}
