import type { ReactNode } from 'react';

interface Props {
    tone?: 'primary' | 'neutral' | 'danger';
    children: ReactNode;
}

export default function Badge({ tone = 'neutral', children }: Props) {
    return <span className={`badge ${tone}`}>{children}</span>;
}
