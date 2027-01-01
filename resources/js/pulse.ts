export interface Pulse {
    /** Changes whenever there is something new to show. */
    stamp: string;
    /** The version of the server that answered. */
    version: string;
}

function isPulse(value: unknown): value is Pulse {
    return (
        typeof value === 'object' &&
        value !== null &&
        'stamp' in value &&
        typeof value.stamp === 'string' &&
        'version' in value &&
        typeof value.version === 'string'
    );
}

/** What the server says about itself now; `null` when it does not answer. */
export async function currentPulse(): Promise<Pulse | null> {
    try {
        const response = await fetch('/pulse', { headers: { Accept: 'application/json' } });
        const pulse: unknown = response.ok ? await response.json() : null;

        return isPulse(pulse) ? pulse : null;
    } catch {
        return null;
    }
}

/** Waits for the server to come back as `version`. Gives up, with `false`, after `attempts`. */
export async function isRunning(version: string, attempts: number, pauseMilliseconds: number): Promise<boolean> {
    for (let attempt = 0; attempt < attempts; attempt++) {
        await new Promise((resolve) => setTimeout(resolve, pauseMilliseconds));
        if ((await currentPulse())?.version === version) {
            return true;
        }
    }

    return false;
}
