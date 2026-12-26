import type { ReactNode } from 'react';

interface Props {
    title?: string;
    children: ReactNode;
}

export default function Card({ title, children }: Props) {
    return (
        <section className="card">
            {title !== undefined && <h2>{title}</h2>}
            {children}
        </section>
    );
}
