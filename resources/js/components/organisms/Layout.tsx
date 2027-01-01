import { Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { useLiveData } from '../../hooks/useLiveData';
import { useUpdate } from '../../hooks/useUpdate';
import type { AppProps, Notice } from '../../types';
import Button from '../atoms/Button';
import Toast from '../molecules/Toast';
import AppMenu from './AppMenu';

interface Props {
    title: string;
    section: 'entries' | 'feeds';
    children: ReactNode;
}

function isNotice(value: unknown): value is Notice {
    return typeof value === 'object' && value !== null && 'kind' in value && 'message' in value;
}

export default function Layout({ title, section, children }: Props) {
    const page = usePage<AppProps>();
    const notice = page.flash.notice;

    const update = useUpdate();

    useLiveData();

    return (
        <>
            <Head title={`${title} · ${page.props.name}`} />
            <header className="topbar">
                <Link className="brand" href="/">
                    {page.props.name}
                </Link>
                <nav className="topnav" aria-label="Sections">
                    {page.props.update !== null && (
                        <Button
                            variant="mark"
                            icon="download"
                            label={`Update to ${page.props.update}`}
                            busy={update.busy}
                            onClick={update.start}
                        >
                            {update.busy ? 'Updating…' : 'Update'}
                        </Button>
                    )}
                    {section === 'entries' ? (
                        <Button variant="ghost" href="/feeds">
                            Manage feeds
                        </Button>
                    ) : (
                        <Button variant="ghost" icon="back" href="/">
                            Back to the entries
                        </Button>
                    )}
                    <AppMenu isUpdating={update.busy} onUpdate={update.start} />
                </nav>
            </header>

            {isNotice(notice) && <Toast notice={notice} />}
            {update.notice !== null && <Toast notice={update.notice} />}

            {children}
        </>
    );
}
