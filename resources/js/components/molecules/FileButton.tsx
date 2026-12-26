import type { ChangeEvent } from 'react';
import { buttonClass } from '../atoms/Button';
import Icon, { type IconName } from '../atoms/Icon';

interface Props {
    children: string;
    icon?: IconName;
    accept: string;
    hint?: string;
    onPick: (file: File) => void;
}

export default function FileButton({ children, icon, accept, hint, onPick }: Props) {
    function pick(event: ChangeEvent<HTMLInputElement>) {
        const file = event.target.files?.[0];
        if (file !== undefined) {
            onPick(file);
        }
        event.target.value = '';
    }

    return (
        <label className={buttonClass({ children })} title={hint}>
            {icon !== undefined && <Icon name={icon} />}
            {children}
            <input className="visually-hidden" type="file" accept={accept} onChange={pick} />
        </label>
    );
}
