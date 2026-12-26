import { Head, Link, usePage } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { useLiveData } from '../../hooks/useLiveData';
import type { Notice } from '../../types';
import Button from '../atoms/Button';
import ThemeToggle from '../molecules/ThemeToggle';
import Toast from '../molecules/Toast';

interface Props {
    title: string;
    section: 'entries' | 'feeds';
    children: ReactNode;
}

function isNotice(value: unknown): value is Notice {
    return typeof value === 'object' && value !== null && 'kind' in value && 'message' in value;
}

export default function Layout({ title, section, children }: Props) {
    const page = usePage<{ name: string }>();
    const notice = page.flash.notice;

    useLiveData();

    return (
        <>
            <Head title={`${title} · ${page.props.name}`} />
            <header className="topbar">
                <Link className="brand" href="/">
                    {page.props.name}
                </Link>
                <nav className="topnav" aria-label="Sections">
                    {section === 'entries' ? (
                        <Button variant="ghost" href="/feeds">
                            Manage feeds
                        </Button>
                    ) : (
                        <Button variant="ghost" icon="back" href="/">
                            Back to the entries
                        </Button>
                    )}
                    <ThemeToggle />
                </nav>
            </header>

            {isNotice(notice) && <Toast notice={notice} />}

            {children}
        </>
    );
}
