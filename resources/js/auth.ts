export type AuthKind = 'none' | 'basic' | 'bearer' | 'header';

/** The credential inputs of a feed form, named as the server reads them. */
export interface AuthData {
    auth_kind: AuthKind;
    auth_username: string;
    auth_password: string;
    auth_token: string;
    auth_name: string;
    auth_value: string;
}

export type AuthField = Exclude<keyof AuthData, 'auth_kind'>;

export const AUTH_OPTIONS: { value: AuthKind; label: string }[] = [
    { value: 'none', label: 'None' },
    { value: 'basic', label: 'Basic' },
    { value: 'bearer', label: 'Bearer' },
    { value: 'header', label: 'Header' },
];

export const AUTH_HINT = 'For a feed that is not public. Sent only over https, stored encrypted and never shown again.';

export function authData(kind: AuthKind = 'none'): AuthData {
    return { auth_kind: kind, auth_username: '', auth_password: '', auth_token: '', auth_name: '', auth_value: '' };
}
