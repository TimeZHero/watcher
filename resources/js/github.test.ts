import { expect, test } from 'vite-plus/test';
import { COLLECTS_OPTIONS, isRepository } from './github';

test.each([
    'laravel/framework',
    '  laravel/framework  ',
    'owner/repo.name',
    'https://github.com/laravel/framework',
    'https://github.com/laravel/framework/',
])('"%s" is a repository', (input) => {
    expect(isRepository(input)).toBe(true);
});

test.each([
    '',
    'laravel',
    'https://feed.laravel-news.com/',
    'https://github.com/laravel/framework/releases.atom',
    'https://gitlab.com/owner/repo',
    'http://github.com/laravel/framework',
    'owner/repo/extra',
])('"%s" is not a repository', (input) => {
    expect(isRepository(input)).toBe(false);
});

test('releases are offered first, as the default', () => {
    expect(COLLECTS_OPTIONS.map((option) => option.value)).toEqual(['releases', 'tags']);
});
