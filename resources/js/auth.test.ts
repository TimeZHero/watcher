import { expect, test } from 'vite-plus/test';
import { AUTH_OPTIONS, authData } from './auth';

test('a form starts without credentials', () => {
    expect(authData()).toEqual({
        auth_kind: 'none',
        auth_username: '',
        auth_password: '',
        auth_token: '',
        auth_name: '',
        auth_value: '',
    });
});

test('an edit form starts on the stored kind with every secret empty', () => {
    const data = authData('bearer');

    expect(data.auth_kind).toBe('bearer');
    expect(data.auth_token).toBe('');
});

test('no credentials is the first choice', () => {
    expect(AUTH_OPTIONS.map((option) => option.value)).toEqual(['none', 'basic', 'bearer', 'header']);
});
