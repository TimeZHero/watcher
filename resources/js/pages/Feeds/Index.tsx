import { router, usePage } from '@inertiajs/react';
import Alert from '../../components/atoms/Alert';
import Button from '../../components/atoms/Button';
import EmptyState from '../../components/atoms/EmptyState';
import Folder from '../../components/molecules/Folder';
import FileButton from '../../components/molecules/FileButton';
import PageHeader from '../../components/molecules/PageHeader';
import FeedItem from '../../components/organisms/FeedItem';
import Layout from '../../components/organisms/Layout';
import WatchForm from '../../components/organisms/WatchForm';
import { folderNames, groupByFolder } from '../../folders';
import { useRequest } from '../../hooks/useRequest';
import type { Feed } from '../../types';

function FeedList({ feeds }: { feeds: Feed[] }) {
    return (
        <ul className="list">
            {feeds.map((feed) => (
                <FeedItem key={feed.id} feed={feed} />
            ))}
        </ul>
    );
}

export default function Index({ feeds }: { feeds: Feed[] }) {
    const groups = groupByFolder(feeds);
    const errors = usePage().props.errors;
    const refresh = useRequest('post', '/refreshes');

    return (
        <Layout title="Feeds" section="feeds">
            <main className="page">
                <PageHeader
                    title="Feeds"
                    actions={
                        <>
                            <Button
                                icon="refresh"
                                busy={refresh.busy}
                                disabled={feeds.length === 0}
                                onClick={() => refresh.send()}
                            >
                                Refresh all
                            </Button>
                            <Button icon="download" href="/watchlist" target="file">
                                Export
                            </Button>
                            <FileButton
                                icon="upload"
                                accept=".json,application/json"
                                hint="Adds new feeds and updates the ones you watch. Never removes any."
                                onPick={(watchlist) =>
                                    router.post('/watchlist', { watchlist }, { forceFormData: true })
                                }
                            >
                                Import
                            </FileButton>
                        </>
                    }
                >
                    {feeds.length === 1 ? '1 feed watched' : `${feeds.length} feeds watched`}
                </PageHeader>
                {errors.watchlist !== undefined && <Alert kind="failure">{errors.watchlist}</Alert>}

                <WatchForm folders={folderNames(feeds)} />

                {feeds.length > 0 ? (
                    groups.map((group) =>
                        groups.length === 1 && group.folder === null ? (
                            <FeedList key="" feeds={group.feeds} />
                        ) : (
                            <Folder
                                key={group.folder ?? ''}
                                name={group.folder}
                                count={group.feeds.length}
                                hasError={group.feeds.some((feed) => feed.last_error !== null)}
                                isCard
                            >
                                <FeedList feeds={group.feeds} />
                            </Folder>
                        ),
                    )
                ) : (
                    <EmptyState title="No feeds yet" />
                )}
            </main>
        </Layout>
    );
}
