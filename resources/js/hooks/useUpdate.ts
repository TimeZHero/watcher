import { useHttp } from '@inertiajs/react';
import { useState } from 'react';
import { isRunning } from '../pulse';
import type { Notice } from '../types';

const RESTART_CHECKS = 60;
const CHECK_EVERY_MILLISECONDS = 1000;

type Outcome = { version: string } | { error: string };

/** Installs the newer version, waits for the app to come back as that version and loads its pages. */
export function useUpdate() {
    const [busy, setBusy] = useState(false);
    const [notice, setNotice] = useState<Notice | null>(null);
    const { post } = useHttp<Record<string, never>, Outcome>({});

    /** What went wrong, or `null` when the page is about to load again. */
    async function install(): Promise<string | null> {
        const outcome = await post('/updates');
        if ('error' in outcome) {
            return outcome.error;
        }
        if (await isRunning(outcome.version, RESTART_CHECKS, CHECK_EVERY_MILLISECONDS)) {
            window.location.reload();
            return null;
        }

        return 'The update is installed but the app has not come back yet. Reload the page in a moment.';
    }

    async function update() {
        setBusy(true);
        setNotice(null);
        const message = await install().catch(() => 'The update could not be installed. Try again.');
        if (message !== null) {
            setNotice({ kind: 'failure', message });
            setBusy(false);
        }
    }

    return { busy, notice, start: () => void update() };
}
