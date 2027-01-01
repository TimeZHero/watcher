import { afterEach, describe, expect, it, vi } from 'vite-plus/test';
import { currentPulse, isRunning } from './pulse';

function answers(...versions: (string | null)[]) {
    const fetched = vi.fn(async () => {
        const version = versions.shift() ?? null;
        if (version === null) {
            throw new TypeError('Failed to fetch');
        }

        return Response.json({ stamp: '1-2', version });
    });
    vi.stubGlobal('fetch', fetched);

    return fetched;
}

afterEach(() => vi.unstubAllGlobals());

describe('currentPulse', () => {
    it('reads the stamp and the version', async () => {
        answers('1.2.0');

        expect(await currentPulse()).toEqual({ stamp: '1-2', version: '1.2.0' });
    });

    it('is null when the server is down, fails or answers something else', async () => {
        answers(null);
        expect(await currentPulse()).toBeNull();

        vi.stubGlobal('fetch', async () => new Response('', { status: 500 }));
        expect(await currentPulse()).toBeNull();

        vi.stubGlobal('fetch', async () => Response.json({ stamp: 1 }));
        expect(await currentPulse()).toBeNull();
    });
});

describe('isRunning', () => {
    it('waits through the old version and the restart', async () => {
        const fetched = answers('1.1.1', null, '1.2.0', '1.2.0');

        expect(await isRunning('1.2.0', 10, 0)).toBe(true);
        expect(fetched).toHaveBeenCalledTimes(3);
    });

    it('gives up after the attempts', async () => {
        const fetched = answers('1.1.1', null, '1.1.1', '1.2.0');

        expect(await isRunning('1.2.0', 3, 0)).toBe(false);
        expect(fetched).toHaveBeenCalledTimes(3);
    });
});
