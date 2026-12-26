import type { ReactNode } from 'react';

interface Props {
    title: string;
    /** Shown under the title. */
    children?: ReactNode;
    actions?: ReactNode;
}

export default function PageHeader({ title, children, actions }: Props) {
    return (
        <header className="page-header">
            <div className="page-heading">
                <h1>{title}</h1>
                {children !== undefined && <div className="meta">{children}</div>}
            </div>
            {actions !== undefined && <div className="actions">{actions}</div>}
        </header>
    );
}
