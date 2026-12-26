import { router, useForm, usePage } from '@inertiajs/react';
import type { FormEvent } from 'react';
import Alert from '../../components/atoms/Alert';
import Button from '../../components/atoms/Button';
import Card from '../../components/atoms/Card';
import Segmented from '../../components/atoms/Segmented';
import AuthFields from '../../components/molecules/AuthFields';
import ConfirmButton from '../../components/molecules/ConfirmButton';
import FeedBadges from '../../components/molecules/FeedBadges';
import FeedMeta from '../../components/molecules/FeedMeta';
import PauseButton from '../../components/molecules/PauseButton';
import FormField, { describedBy } from '../../components/molecules/FormField';
import PageHeader from '../../components/molecules/PageHeader';
import Layout from '../../components/organisms/Layout';
import ScriptPreviewCard from '../../components/organisms/ScriptPreviewCard';
import ScriptReference from '../../components/organisms/ScriptReference';
import { authData } from '../../auth';
import { COLLECTS_HINT, COLLECTS_OPTIONS } from '../../github';
import type { EditedFeed, ScriptPreview } from '../../types';

function isPreview(value: unknown): value is ScriptPreview {
    return typeof value === 'object' && value !== null && 'kept' in value && 'discarded' in value;
}

export default function Edit({ feed }: { feed: EditedFeed }) {
    const flashed = usePage().flash.preview;
    const preview = isPreview(flashed) ? flashed : null;
    const form = useForm({
        title: feed.title,
        script: feed.script ?? '',
        collects: feed.source.collects,
        ...authData(feed.auth_kind ?? 'none'),
    });
    const collects = form.data.collects;

    function save(event: FormEvent) {
        event.preventDefault();
        form.put(`/feeds/${feed.id}`);
    }

    return (
        <Layout title={feed.title} section="feeds">
            <main className="page">
                <Button variant="ghost" size="small" icon="back" href="/feeds">
                    Feeds
                </Button>
                <p className="badges">
                    <FeedBadges
                        source={feed.source}
                        hasScript={feed.script !== null}
                        hasCredentials={feed.auth_kind !== null}
                        isPaused={feed.is_paused}
                    />
                </p>
                <PageHeader
                    title={feed.title}
                    actions={
                        <>
                            <PauseButton feed={feed} prop="feed" />
                            <Button icon="chevron" href={`/?feed=${feed.id}&show=all`}>
                                Entries
                            </Button>
                            {feed.site_url !== null && (
                                <Button icon="external" href={feed.site_url} target="site">
                                    Site
                                </Button>
                            )}
                        </>
                    }
                >
                    <FeedMeta source={feed.source} lastFetchedAt={feed.last_fetched_at} />
                </PageHeader>
                {feed.last_error !== null && <Alert kind="failure">{feed.last_error}</Alert>}

                <Card>
                    <form className="stack" onSubmit={save}>
                        <FormField label="Title" control="title" error={form.errors.title}>
                            <input
                                id="title"
                                value={form.data.title}
                                onChange={(event) => form.setData('title', event.target.value)}
                                required
                                aria-invalid={form.errors.title !== undefined}
                                aria-describedby={describedBy('title')}
                            />
                        </FormField>

                        {collects !== null && (
                            <FormField
                                label="Collect"
                                hint={`${COLLECTS_HINT} Switching keeps the read state of the entries both lists share.`}
                                error={form.errors.collects}
                            >
                                <Segmented
                                    label="Collect"
                                    options={COLLECTS_OPTIONS}
                                    value={collects}
                                    onChange={(chosen) => form.setData('collects', chosen)}
                                />
                            </FormField>
                        )}

                        <AuthFields
                            data={form.data}
                            errors={form.errors}
                            stored={feed.auth_kind}
                            onKind={(kind) => form.setData('auth_kind', kind)}
                            onField={(field, value) => form.setData(field, value)}
                        />

                        <FormField
                            label="Script"
                            control="script"
                            hint="Optional. Runs on every entry to discard or rewrite it."
                            error={form.errors.script}
                        >
                            <textarea
                                id="script"
                                rows={10}
                                value={form.data.script}
                                onChange={(event) => form.setData('script', event.target.value)}
                                spellCheck={false}
                                autoComplete="off"
                                placeholder="!entry.prerelease"
                                aria-invalid={form.errors.script !== undefined}
                                aria-describedby={describedBy('script')}
                            />
                        </FormField>

                        <div className="actions">
                            <Button variant="primary" type="submit" busy={form.processing}>
                                Save
                            </Button>
                            <Button
                                disabled={form.processing}
                                onClick={() => form.post(`/feeds/${feed.id}/script-preview`, { preserveScroll: true })}
                            >
                                Preview the script
                            </Button>
                        </div>
                    </form>
                </Card>

                {preview !== null && <ScriptPreviewCard preview={preview} />}

                <ScriptReference />

                <Card title="Stop watching">
                    <p className="meta">Removes the feed and the entries stored for it.</p>
                    <ConfirmButton
                        icon="trash"
                        label={`Stop watching ${feed.title}`}
                        confirmation="Remove it?"
                        onConfirm={() => router.delete(`/feeds/${feed.id}`)}
                    >
                        Remove this feed
                    </ConfirmButton>
                </Card>
            </main>
        </Layout>
    );
}
