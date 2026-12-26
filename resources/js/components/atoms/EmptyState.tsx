import type { ReactNode } from 'react';

interface Props {
    title: string;
    children?: ReactNode;
}

export default function EmptyState({ title, children }: Props) {
    return (
        <div className="empty">
            <p className="empty-title">{title}</p>
            {children}
        </div>
    );
}
