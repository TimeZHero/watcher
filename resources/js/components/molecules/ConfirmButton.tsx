import { useState } from 'react';
import Button from '../atoms/Button';
import type { IconName } from '../atoms/Icon';

interface Props {
    /** What the action does and to what, e.g. "Stop watching Laravel News". */
    label: string;
    children: string;
    confirmation: string;
    icon?: IconName;
    size?: 'medium' | 'small';
    onConfirm: () => void;
}

/** Asks for a second click instead of opening a dialog; moving away disarms it. */
export default function ConfirmButton({ label, children, confirmation, icon, size, onConfirm }: Props) {
    const [armed, setArmed] = useState(false);

    return (
        <Button
            variant={armed ? 'destructive' : 'danger'}
            size={size}
            icon={icon}
            label={armed ? `${label}: confirm` : label}
            onClick={armed ? onConfirm : () => setArmed(true)}
            onBlur={() => setArmed(false)}
        >
            {armed ? confirmation : children}
        </Button>
    );
}
