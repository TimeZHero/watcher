import { AUTH_HINT, AUTH_OPTIONS, type AuthData, type AuthField, type AuthKind } from '../../auth';
import Segmented from '../atoms/Segmented';
import FormField, { describedBy } from './FormField';

interface Input {
    field: AuthField;
    label: string;
    secret: boolean;
    placeholder?: string;
}

const INPUTS: Record<AuthKind, Input[]> = {
    none: [],
    basic: [
        { field: 'auth_username', label: 'Username', secret: false },
        { field: 'auth_password', label: 'Password', secret: true },
    ],
    bearer: [{ field: 'auth_token', label: 'Token', secret: true }],
    header: [
        { field: 'auth_name', label: 'Header name', secret: false, placeholder: 'X-API-Key' },
        { field: 'auth_value', label: 'Header value', secret: true },
    ],
};

interface Props {
    data: AuthData;
    errors: Partial<Record<keyof AuthData, string>>;
    onKind: (kind: AuthKind) => void;
    onField: (field: AuthField, value: string) => void;
    /** What the feed already has stored, when editing one. */
    stored?: AuthKind | null;
}

/** How a feed that is not public is signed in to. Stored credentials are never sent back, so their inputs start empty. */
export default function AuthFields({ data, errors, onKind, onField, stored = null }: Props) {
    const inputs = INPUTS[data.auth_kind];
    const keepsStored = stored !== null && stored === data.auth_kind;

    return (
        <>
            <FormField label="Authentication" hint={AUTH_HINT} error={errors.auth_kind}>
                <Segmented label="Authentication" options={AUTH_OPTIONS} value={data.auth_kind} onChange={onKind} />
            </FormField>
            {inputs.length > 0 && (
                <div className="pair">
                    {inputs.map((input) => (
                        <FormField
                            key={input.field}
                            label={input.label}
                            control={input.field}
                            hint={keepsStored ? 'Leave empty to keep what is stored.' : undefined}
                            error={errors[input.field]}
                        >
                            <input
                                id={input.field}
                                type={input.secret ? 'password' : 'text'}
                                value={data[input.field]}
                                onChange={(event) => onField(input.field, event.target.value)}
                                placeholder={input.placeholder}
                                autoComplete={input.secret ? 'new-password' : 'off'}
                                spellCheck={false}
                                aria-invalid={errors[input.field] !== undefined}
                                aria-describedby={describedBy(input.field)}
                            />
                        </FormField>
                    ))}
                </div>
            )}
        </>
    );
}
