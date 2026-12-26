import { router } from '@inertiajs/react';
import { useEffect } from 'react';

const CHECK_EVERY_MILLISECONDS = 60_000;

async function currentStamp(): Promise<string | null> {
    try {
        const response = await fetch('/pulse', { headers: { Accept: 'application/json' } });
        const pulse: unknown = response.ok ? await response.json() : null;

        return typeof pulse === 'object' && pulse !== null && 'stamp' in pulse && typeof pulse.stamp === 'string'
            ? pulse.stamp
            : null;
    } catch {
        return null;
    }
}

/**
 * Keeps the page's data current without reloading it on a timer: once a minute, and only while the tab
 * is looked at, it asks the server for a small stamp and reloads the page's data when the stamp changed.
 */
export function useLiveData() {
    useEffect(() => {
        let knownStamp: string | null = null;
        let isChecking = false;

        async function check() {
            if (document.visibilityState !== 'visible' || isChecking) {
                return;
            }

            isChecking = true;
            const stamp = await currentStamp();
            isChecking = false;

            if (stamp !== null && knownStamp !== null && stamp !== knownStamp) {
                router.reload();
            }
            knownStamp = stamp ?? knownStamp;
        }

        function checkNow() {
            void check();
        }

        checkNow();
        const timer = window.setInterval(checkNow, CHECK_EVERY_MILLISECONDS);
        document.addEventListener('visibilitychange', checkNow);

        return () => {
            window.clearInterval(timer);
            document.removeEventListener('visibilitychange', checkNow);
        };
    }, []);
}
