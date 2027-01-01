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
import FolderPicker from '../../components/molecules/FolderPicker';
import FormField, { describedBy } from '../../components/molecules/FormField';
import PageHeader from '../../components/molecules/PageHeader';
import Layout from '../../components/organisms/Layout';
import ScriptEditor from '../../components/organisms/ScriptEditor';
import ScriptPreviewCard from '../../components/organisms/ScriptPreviewCard';
import ScriptReference from '../../components/organisms/ScriptReference';
import { authData } from '../../auth';
import { COLLECTS_HINT, COLLECTS_OPTIONS } from '../../github';
import type { EditedFeed, ScriptPreview } from '../../types';

function isPreview(value: unknown): value is ScriptPreview {
    return typeof value === 'object' && value !== null && 'kept' in value && 'discarded' in value;
}

export default function Edit({ feed, folders }: { feed: EditedFeed; folders: string[] }) {
    const flashed = usePage().flash.preview;
    const preview = isPreview(flashed) ? flashed : null;
    const form = useForm({
        title: feed.title,
        folder: feed.folder ?? '',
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
            <main className="page wide">
                <div className="actions">
                    <Button variant="ghost" size="small" icon="back" href="/feeds">
                        Feeds
                    </Button>
                    <FeedBadges
                        source={feed.source}
                        hasScript={feed.script !== null}
                        hasCredentials={feed.auth_kind !== null}
                        isPaused={feed.is_paused}
                    />
                </div>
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
                        <div className="pair">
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
                            <FormField label="Folder" control="folder" error={form.errors.folder}>
                                <FolderPicker
                                    value={form.data.folder}
                                    folders={folders}
                                    hasError={form.errors.folder !== undefined}
                                    onChange={(folder) => form.setData('folder', folder)}
                                />
                            </FormField>

                            {collects !== null && (
                                <FormField
                                    label="Collect"
                                    hint={`${COLLECTS_HINT} Switching keeps the read state of shared entries.`}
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
                        </div>

                        <ScriptEditor
                            feed={feed}
                            script={form.data.script}
                            error={form.errors.script}
                            onChange={(script) => form.setData('script', script)}
                        />
                        <ScriptReference />

                        <div className="actions spread">
                            <div className="actions">
                                <Button variant="primary" type="submit" busy={form.processing}>
                                    Save
                                </Button>
                                <Button
                                    disabled={form.processing}
                                    onClick={() =>
                                        form.post(`/feeds/${feed.id}/script-preview`, { preserveScroll: true })
                                    }
                                >
                                    Preview the script
                                </Button>
                            </div>
                            <ConfirmButton
                                icon="trash"
                                label={`Stop watching ${feed.title} and remove its entries`}
                                confirmation="Remove it and its entries?"
                                onConfirm={() => router.delete(`/feeds/${feed.id}`)}
                            >
                                Remove this feed
                            </ConfirmButton>
                        </div>
                    </form>
                </Card>

                {preview !== null && <ScriptPreviewCard preview={preview} />}
            </main>
        </Layout>
    );
}
