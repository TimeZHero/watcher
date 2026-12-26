import { useEffect, useState } from 'react';
import type { Notice } from '../../types';
import Alert from '../atoms/Alert';
import Button from '../atoms/Button';

const VISIBLE_FOR_MILLISECONDS = 4000;

/** Floats over the page so it never moves the content. A failure stays until it is closed. */
export default function Toast({ notice }: { notice: Notice }) {
    const [closed, setClosed] = useState<Notice | null>(null);

    useEffect(() => {
        if (notice.kind === 'failure') {
            return;
        }

        const timer = window.setTimeout(() => setClosed(notice), VISIBLE_FOR_MILLISECONDS);

        return () => window.clearTimeout(timer);
    }, [notice]);

    if (closed === notice) {
        return null;
    }

    return (
        <div className="toast">
            <Alert kind={notice.kind}>{notice.message}</Alert>
            <Button variant="ghost" size="small" icon="close" label="Close" onClick={() => setClosed(notice)} />
        </div>
    );
}
