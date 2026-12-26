import { Link } from '@inertiajs/react';
import type { PageLink } from '../../types';

function pageLabel(label: string): string {
    return label.replace('&laquo;', '«').replace('&raquo;', '»');
}

export default function Pagination({ links }: { links: PageLink[] }) {
    return (
        <nav className="pagination" aria-label="Pages">
            {links.map((link) =>
                link.url === null ? (
                    <span key={link.label}>{pageLabel(link.label)}</span>
                ) : (
                    <Link key={link.label} href={link.url} aria-current={link.active ? 'page' : undefined}>
                        {pageLabel(link.label)}
                    </Link>
                ),
            )}
        </nav>
    );
}
