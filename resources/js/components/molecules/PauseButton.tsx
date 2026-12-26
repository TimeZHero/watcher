import { useRequest } from '../../hooks/useRequest';
import Button from '../atoms/Button';

interface Props {
    feed: { id: number; title: string; is_paused: boolean };
    variant?: 'secondary' | 'ghost';
    /** The page prop that holds the feed. */
    prop: string;
    onDone?: () => void;
}

export default function PauseButton({ feed, variant, prop, onDone }: Props) {
    const request = useRequest(feed.is_paused ? 'delete' : 'post', `/feeds/${feed.id}/pause`, { only: [prop], onDone });

    return (
        <Button
            variant={variant}
            icon={feed.is_paused ? 'play' : 'pause'}
            label={`${feed.is_paused ? 'Resume' : 'Pause'} ${feed.title}`}
            busy={request.busy}
            onClick={() => request.send()}
        >
            {feed.is_paused ? 'Resume' : 'Pause'}
        </Button>
    );
}
