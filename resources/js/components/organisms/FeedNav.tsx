import { Link } from '@inertiajs/react';
import { groupByFolder } from '../../folders';
import type { FeedLink } from '../../types';
import Button from '../atoms/Button';
import Icon from '../atoms/Icon';
import Folder from '../molecules/Folder';

interface Props {
    feeds: FeedLink[];
    totalUnread: number;
    selectedFeed: number | null;
    hrefFor: (feed: number | null) => string;
}

interface ItemProps {
    title: string;
    href: string;
    unread: number;
    isSelected: boolean;
    hasError?: boolean;
    isPaused?: boolean;
}

function FeedNavItem({ title, href, unread, isSelected, hasError = false, isPaused = false }: ItemProps) {
    return (
        <Link className="feed-link" href={href} aria-current={isSelected ? 'page' : undefined}>
            <span className="feed-link-title">{title}</span>
            {hasError && (
                <span className="feed-link-error" title="The last refresh failed">
                    <Icon name="alert" />
                </span>
            )}
            {isPaused && (
                <span className="feed-link-paused" title="Paused">
                    <Icon name="pause" />
                </span>
            )}
            {unread > 0 && <span className="count">{unread}</span>}
        </Link>
    );
}

export default function FeedNav({ feeds, totalUnread, selectedFeed, hrefFor }: Props) {
    function items(listed: FeedLink[]) {
        return listed.map((feed) => (
            <FeedNavItem
                key={feed.id}
                title={feed.title}
                href={hrefFor(feed.id)}
                unread={feed.unread}
                isSelected={selectedFeed === feed.id}
                hasError={feed.has_error}
                isPaused={feed.is_paused}
            />
        ));
    }

    return (
        <aside className="sidebar">
            <nav className="feed-nav" aria-label="Feeds">
                <FeedNavItem
                    title="All feeds"
                    href={hrefFor(null)}
                    unread={totalUnread}
                    isSelected={selectedFeed === null}
                />
                {groupByFolder(feeds).map((group) =>
                    group.folder === null ? (
                        items(group.feeds)
                    ) : (
                        <Folder
                            key={group.folder}
                            name={group.folder}
                            count={group.feeds.reduce((total, feed) => total + feed.unread, 0)}
                            hasError={group.feeds.some((feed) => feed.has_error)}
                        >
                            {items(group.feeds)}
                        </Folder>
                    ),
                )}
            </nav>
            <Button variant="ghost" size="small" icon="plus" href="/feeds">
                Add a feed
            </Button>
        </aside>
    );
}
