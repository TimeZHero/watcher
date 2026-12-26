import { Link, router } from '@inertiajs/react';
import { useRequest } from '../../hooks/useRequest';
import type { Feed } from '../../types';
import Alert from '../atoms/Alert';
import Button from '../atoms/Button';
import ConfirmButton from '../molecules/ConfirmButton';
import FeedBadges from '../molecules/FeedBadges';
import FeedMeta from '../molecules/FeedMeta';
import Menu from '../molecules/Menu';
import PauseButton from '../molecules/PauseButton';

function FeedActions({ feed, close }: { feed: Feed; close: () => void }) {
    const refresh = useRequest('post', '/refreshes', { only: ['feeds'], onDone: close });

    return (
        <>
            <Button variant="ghost" icon="refresh" busy={refresh.busy} onClick={() => refresh.send({ feed: feed.id })}>
                Refresh
            </Button>
            <PauseButton variant="ghost" feed={feed} prop="feeds" onDone={close} />
            {feed.site_url !== null && (
                <Button variant="ghost" icon="external" href={feed.site_url} target="site">
                    Open the site
                </Button>
            )}
            <ConfirmButton
                icon="trash"
                label={`Stop watching ${feed.title}`}
                confirmation="Remove it?"
                onConfirm={() => router.delete(`/feeds/${feed.id}`, { preserveScroll: true })}
            >
                Remove
            </ConfirmButton>
        </>
    );
}

export default function FeedItem({ feed }: { feed: Feed }) {
    return (
        <li className={feed.is_paused ? 'feed paused' : 'feed'}>
            <Link
                className="feed-open"
                href={`/?feed=${feed.id}&show=all`}
                aria-label={`Open the entries of ${feed.title}`}
            >
                <span className="feed-title">
                    {feed.title}
                    <FeedBadges
                        source={feed.source}
                        hasScript={feed.has_script}
                        hasCredentials={feed.has_credentials}
                        isPaused={feed.is_paused}
                    />
                </span>
                <FeedMeta source={feed.source} entries={feed.entries} lastFetchedAt={feed.last_fetched_at} />
                {feed.last_error !== null && <Alert kind="failure">{feed.last_error}</Alert>}
            </Link>
            <div className="feed-actions">
                <Button size="small" icon="edit" label={`Edit ${feed.title}`} href={`/feeds/${feed.id}/edit`}>
                    Edit
                </Button>
                <Menu label={`More actions for ${feed.title}`}>
                    {(close) => <FeedActions feed={feed} close={close} />}
                </Menu>
            </div>
        </li>
    );
}
