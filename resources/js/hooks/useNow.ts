import { useSyncExternalStore } from 'react';

const TICK_EVERY_MILLISECONDS = 60_000;

const listeners = new Set<() => void>();
let now = Date.now();
let timer: number | undefined;

function tick() {
    now = Date.now();
    listeners.forEach((listener) => listener());
}

/** One clock for the whole page, running only while something listens and the tab is looked at. */
function subscribe(listener: () => void) {
    listeners.add(listener);
    if (listeners.size === 1) {
        timer = window.setInterval(() => document.visibilityState === 'visible' && tick(), TICK_EVERY_MILLISECONDS);
        document.addEventListener('visibilitychange', tick);
    }

    return () => {
        listeners.delete(listener);
        if (listeners.size === 0) {
            window.clearInterval(timer);
            document.removeEventListener('visibilitychange', tick);
        }
    };
}

/** The current time, renewed every minute, so what depends on it (day headings, "5 minutes ago") never goes stale. */
export function useNow(): number {
    return useSyncExternalStore(subscribe, () => now);
}
