import { Link } from '@inertiajs/react';
import type { ReactNode } from 'react';
import Icon, { type IconName } from './Icon';

interface Look {
    /** `destructive` is a danger being confirmed; `mark` is a ghost in the primary colour; `folder` heads a group. */
    variant?: 'primary' | 'secondary' | 'danger' | 'destructive' | 'ghost' | 'mark' | 'folder';
    size?: 'medium' | 'small';
    icon?: IconName;
    /** What the button does, for when it shows only an icon or its text needs the context of its row. */
    label?: string;
    children?: ReactNode;
}

interface Action extends Look {
    href?: undefined;
    type?: 'button' | 'submit';
    busy?: boolean;
    disabled?: boolean;
    /** For a button that opens something, whether it is open. */
    expanded?: boolean;
    onClick?: () => void;
    onBlur?: () => void;
}

interface Navigation extends Look {
    href: string;
    /** `page` stays inside the app, `file` downloads, `site` opens another site in a new tab. */
    target?: 'page' | 'file' | 'site';
}

export function buttonClass({ variant = 'secondary', size = 'medium', children }: Look, busy = false): string {
    return ['button', variant, size, children === undefined && 'icon-only', busy && 'busy'].filter(Boolean).join(' ');
}

export default function Button(props: Action | Navigation) {
    const isBusy = props.href === undefined && props.busy === true;
    const icon = isBusy ? 'spinner' : props.icon;
    const content = (
        <>
            {icon !== undefined && <Icon name={icon} />}
            {props.children}
        </>
    );

    if (props.href === undefined) {
        return (
            <button
                className={buttonClass(props, props.busy)}
                type={props.type ?? 'button'}
                aria-label={props.label}
                title={props.label}
                aria-busy={props.busy === true}
                aria-expanded={props.expanded}
                disabled={props.disabled === true || props.busy === true}
                onClick={props.onClick}
                onBlur={props.onBlur}
            >
                {content}
            </button>
        );
    }

    if (props.target === 'file') {
        return (
            <a className={buttonClass(props)} href={props.href} aria-label={props.label} title={props.label} download>
                {content}
            </a>
        );
    }

    if (props.target === 'site') {
        return (
            <a
                className={buttonClass(props)}
                href={props.href}
                aria-label={props.label}
                title={props.label}
                target="_blank"
                rel="noopener noreferrer"
            >
                {content}
            </a>
        );
    }

    return (
        <Link className={buttonClass(props)} href={props.href} aria-label={props.label} title={props.label}>
            {content}
        </Link>
    );
}
