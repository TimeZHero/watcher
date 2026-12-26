import { router } from '@inertiajs/react';
import { useState } from 'react';
import Button from '../../components/atoms/Button';
import EmptyState from '../../components/atoms/EmptyState';
import Segmented from '../../components/atoms/Segmented';
import PageHeader from '../../components/molecules/PageHeader';
import Pagination from '../../components/molecules/Pagination';
import EntryList from '../../components/organisms/EntryList';
import FeedNav from '../../components/organisms/FeedNav';
import Layout from '../../components/organisms/Layout';
import { useRequest } from '../../hooks/useRequest';
import type { Entry, FeedLink, Paginated } from '../../types';

interface Props {
    feeds: FeedLink[];
    entries: Paginated<Entry>;
    total_unread: number;
    selected_feed: number | null;
    shows_read: boolean;
}

type Shown = 'unread' | 'all';

const SHOWN_OPTIONS: { value: Shown; label: string }[] = [
    { value: 'unread', label: 'Unread' },
    { value: 'all', label: 'All' },
];

interface Marked {
    entry: Entry;
    isRead: boolean;
}

/** The served entries plus the marked ones the server no longer lists, newest first as the server orders them. */
function withMarked(served: Entry[], marked: Map<number, Marked>): Entry[] {
    const servedIds = new Set(served.map((entry) => entry.id));
    const kept = [...marked.values()].map(({ entry }) => entry).filter((entry) => !servedIds.has(entry.id));

    if (kept.length === 0) {
        return served;
    }

    return [...served, ...kept].sort(
        (first, second) => second.published_at.localeCompare(first.published_at) || second.id - first.id,
    );
}

function address(feed: number | null, showsRead: boolean): string {
    const query = new URLSearchParams();
    if (feed !== null) {
        query.set('feed', String(feed));
    }
    if (showsRead) {
        query.set('show', 'all');
    }

    return query.size > 0 ? `/?${query.toString()}` : '/';
}

export default function Index({ feeds, entries, total_unread, selected_feed, shows_read }: Props) {
    const scope = selected_feed === null ? {} : { feed: selected_feed };
    const selected = feeds.find((feed) => feed.id === selected_feed);
    const unread = selected === undefined ? total_unread : selected.unread;

    const refresh = useRequest('post', '/refreshes');
    const markAllRead = useRequest('post', '/reads', { onDone: () => setMarked(new Map()) });

    // An entry marked here stays in the list, even when fresh data arrives without it,
    // so reading never pulls entries away from under the cursor. Leaving the list forgets them.
    const [marked, setMarked] = useState(new Map<number, Marked>());
    const listed = withMarked(entries.data, marked);

    function markRead(entry: Entry, isRead: boolean) {
        setMarked(new Map(marked).set(entry.id, { entry, isRead }));
        router.visit(`/entries/${entry.id}/read`, {
            method: isRead ? 'post' : 'delete',
            only: ['feeds', 'total_unread'],
            preserveScroll: true,
            preserveState: true,
        });
    }

    return (
        <Layout title="Entries" section="entries">
            <div className="reader">
                <FeedNav
                    feeds={feeds}
                    totalUnread={total_unread}
                    selectedFeed={selected_feed}
                    hrefFor={(feed) => address(feed, shows_read)}
                />

                <main className="reader-main">
                    <PageHeader
                        title={selected?.title ?? 'All feeds'}
                        actions={
                            <>
                                {selected !== undefined && (
                                    <Button
                                        variant="ghost"
                                        icon="edit"
                                        label={`Edit ${selected.title}`}
                                        href={`/feeds/${selected.id}/edit`}
                                    />
                                )}
                                <Button icon="refresh" busy={refresh.busy} onClick={() => refresh.send(scope)}>
                                    Refresh
                                </Button>
                                <Button
                                    busy={markAllRead.busy}
                                    disabled={unread === 0}
                                    onClick={() => markAllRead.send(scope)}
                                >
                                    Mark all read
                                </Button>
                            </>
                        }
                    >
                        {unread === 0 ? 'Nothing unread' : `${unread} unread`}
                    </PageHeader>

                    <Segmented
                        label="Entries shown"
                        options={SHOWN_OPTIONS}
                        value={shows_read ? 'all' : 'unread'}
                        onChange={(shown) => router.get(address(selected_feed, shown === 'all'))}
                    />

                    {listed.length > 0 ? (
                        <EntryList
                            entries={listed}
                            isRead={(entry) => marked.get(entry.id)?.isRead ?? entry.is_read}
                            showsFeed={selected_feed === null}
                            onRead={markRead}
                        />
                    ) : feeds.length === 0 ? (
                        <EmptyState title="No feeds yet">
                            <Button variant="primary" icon="plus" href="/feeds">
                                Add a feed
                            </Button>
                        </EmptyState>
                    ) : shows_read ? (
                        <EmptyState title="Nothing here yet" />
                    ) : (
                        <EmptyState title="You're all caught up">
                            <Button href={address(selected_feed, true)}>Show read entries</Button>
                        </EmptyState>
                    )}

                    {entries.last_page > 1 && <Pagination links={entries.links} />}
                </main>
            </div>
        </Layout>
    );
}
