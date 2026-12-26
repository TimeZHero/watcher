import type { ReactNode } from 'react';
import type { Notice } from '../../types';
import Icon from './Icon';

interface Props {
    kind: Notice['kind'];
    children: ReactNode;
}

export default function Alert({ kind, children }: Props) {
    return (
        <p className={`alert ${kind}`} role={kind === 'failure' ? 'alert' : 'status'}>
            {kind === 'failure' && <Icon name="alert" />}
            <span>{children}</span>
        </p>
    );
}
