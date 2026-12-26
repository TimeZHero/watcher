import { router } from '@inertiajs/react';
import { useState } from 'react';

type Method = 'post' | 'put' | 'delete';
type Options = Parameters<typeof router.visit>[1];
type Data = NonNullable<Options>['data'];

interface Settings {
    /** The page props the change can affect; the others are left as they are. */
    only?: string[];
    onDone?: () => void;
}

/** A request that changes something and comes back to the same page, with whether it is still running. */
export function useRequest(method: Method, url: string, { only, onDone }: Settings = {}) {
    const [busy, setBusy] = useState(false);

    function send(data?: Data) {
        router.visit(url, {
            method,
            data,
            only,
            preserveScroll: true,
            preserveState: true,
            onStart: () => setBusy(true),
            onFinish: () => {
                setBusy(false);
                onDone?.();
            },
        });
    }

    return { busy, send };
}
