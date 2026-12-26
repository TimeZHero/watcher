import { useNow } from '../../hooks/useNow';
import { fullDate, timeAgo } from '../../time';

export default function Time({ at }: { at: string }) {
    const now = useNow();

    return (
        <time dateTime={at} title={fullDate(at)}>
            {timeAgo(at, now)}
        </time>
    );
}
