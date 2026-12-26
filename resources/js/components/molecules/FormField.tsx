import type { ReactNode } from 'react';

interface Props {
    label: string;
    /** The id of the control inside, when there is a single one to label. */
    control?: string;
    hint?: ReactNode;
    error?: string;
    children: ReactNode;
}

export function describedBy(control: string): string {
    return `${control}-description`;
}

export default function FormField({ label, control, hint, error, children }: Props) {
    const description = error ?? hint;

    return (
        <div className="field">
            {control === undefined ? (
                <span className="field-label">{label}</span>
            ) : (
                <label className="field-label" htmlFor={control}>
                    {label}
                </label>
            )}
            {children}
            {description !== undefined && (
                <p
                    className={error === undefined ? 'field-hint' : 'field-error'}
                    id={control === undefined ? undefined : describedBy(control)}
                >
                    {description}
                </p>
            )}
        </div>
    );
}
