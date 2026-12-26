import { Head } from '@inertiajs/react';
import Button from '../components/atoms/Button';
import EmptyState from '../components/atoms/EmptyState';

interface Props {
    error: {
        status: number;
        message: string;
    };
}

export default function Error({ error }: Props) {
    return (
        <main className="page narrow">
            <Head title={String(error.status)} />
            <EmptyState title={`${error.status} · ${error.message}`}>
                <Button icon="back" href="/">
                    Back to the entries
                </Button>
            </EmptyState>
        </main>
    );
}
