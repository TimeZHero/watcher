import { router, usePage } from '@inertiajs/react';
import Alert from '../../components/atoms/Alert';
import Button from '../../components/atoms/Button';
import EmptyState from '../../components/atoms/EmptyState';
import FileButton from '../../components/molecules/FileButton';
import PageHeader from '../../components/molecules/PageHeader';
import FeedItem from '../../components/organisms/FeedItem';
import Layout from '../../components/organisms/Layout';
import WatchForm from '../../components/organisms/WatchForm';
import { useRequest } from '../../hooks/useRequest';
import type { Feed } from '../../types';

export default function Index({ feeds }: { feeds: Feed[] }) {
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

                <WatchForm />

                {feeds.length > 0 ? (
                    <ul className="list">
                        {feeds.map((feed) => (
                            <FeedItem key={feed.id} feed={feed} />
                        ))}
                    </ul>
                ) : (
                    <EmptyState title="No feeds yet" />
                )}
            </main>
        </Layout>
    );
}
