import { useForm } from '@inertiajs/react';
import { type FormEvent, useState } from 'react';
import { authData } from '../../auth';
import { COLLECTS_HINT, COLLECTS_OPTIONS, isRepository } from '../../github';
import type { Collects } from '../../types';
import Button from '../atoms/Button';
import Card from '../atoms/Card';
import Segmented from '../atoms/Segmented';
import AuthFields from '../molecules/AuthFields';
import FolderPicker from '../molecules/FolderPicker';
import FormField, { describedBy } from '../molecules/FormField';

const DEFAULT_COLLECTS: Collects = 'releases';

export default function WatchForm({ folders }: { folders: string[] }) {
    const form = useForm({ url: '', folder: '', collects: DEFAULT_COLLECTS, ...authData() });
    const [signsIn, setSignsIn] = useState(false);
    const watchesRepository = isRepository(form.data.url);

    function watch(event: FormEvent) {
        event.preventDefault();
        form.post('/feeds', {
            preserveScroll: true,
            onSuccess: () => {
                form.reset();
                setSignsIn(false);
            },
        });
    }

    function toggleSignIn() {
        form.setData((data) => ({ ...data, ...authData(signsIn ? 'none' : 'basic') }));
        setSignsIn(!signsIn);
    }

    return (
        <Card>
            <form className="stack" onSubmit={watch}>
                <FormField
                    label="Watch a feed"
                    control="url"
                    hint="Paste any RSS, Atom or JSON feed address, a GitHub repository as owner/repo, or a GitHub issue to follow its status."
                    error={form.errors.url ?? form.errors.folder}
                >
                    <div className="inline">
                        <input
                            id="url"
                            value={form.data.url}
                            onChange={(event) => form.setData('url', event.target.value)}
                            placeholder="Feed address, owner/repo or issue link"
                            autoComplete="off"
                            spellCheck={false}
                            required
                            aria-invalid={form.errors.url !== undefined}
                            aria-describedby={describedBy('url')}
                        />
                        <div className="folder-input">
                            <FolderPicker
                                value={form.data.folder}
                                folders={folders}
                                hasError={form.errors.folder !== undefined}
                                onChange={(folder) => form.setData('folder', folder)}
                            />
                        </div>
                        <Button variant="primary" type="submit" icon="plus" busy={form.processing}>
                            Watch
                        </Button>
                    </div>
                </FormField>
                {watchesRepository && (
                    <FormField label="Collect" hint={COLLECTS_HINT} error={form.errors.collects}>
                        <Segmented
                            label="Collect"
                            options={COLLECTS_OPTIONS}
                            value={form.data.collects}
                            onChange={(collects) => form.setData('collects', collects)}
                        />
                    </FormField>
                )}
                {signsIn && (
                    <AuthFields
                        data={form.data}
                        errors={form.errors}
                        onKind={(kind) => form.setData('auth_kind', kind)}
                        onField={(field, value) => form.setData(field, value)}
                    />
                )}
                <div className="actions">
                    <Button variant="ghost" size="small" icon="lock" expanded={signsIn} onClick={toggleSignIn}>
                        {signsIn ? 'No sign-in needed' : 'This feed needs a sign-in'}
                    </Button>
                </div>
            </form>
        </Card>
    );
}
