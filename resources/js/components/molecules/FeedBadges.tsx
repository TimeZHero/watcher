import type { Source } from '../../types';
import Badge from '../atoms/Badge';

interface Props {
    source: Source;
    hasScript: boolean;
    isPaused: boolean;
}

/** What sets a feed apart, shown next to its title. */
export default function FeedBadges({ source, hasScript, isPaused }: Props) {
    return (
        <>
            {source.collects !== null && <Badge>{source.collects}</Badge>}
            {hasScript && <Badge tone="primary">Scripted</Badge>}
            {isPaused && <Badge tone="danger">Paused</Badge>}
        </>
    );
}
