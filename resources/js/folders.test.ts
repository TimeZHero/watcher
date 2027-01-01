import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';
import { folderOptions, groupByFolder, isFolderOpen, rememberFolder } from './folders';

let stored: string | null;

beforeEach(() => {
    stored = null;
    vi.stubGlobal('window', {
        localStorage: {
            getItem: () => stored,
            setItem: (_key: string, value: string) => {
                stored = value;
            },
        },
    });
});

afterEach(() => {
    vi.unstubAllGlobals();
});

test('feeds are grouped by folder, with the ones in none last', () => {
    const feed = (title: string, folder: string | null) => ({ title, folder });
    const alpha = feed('Alpha', null);
    const beta = feed('Beta', 'tools');
    const gamma = feed('Gamma', 'News');
    const delta = feed('Delta', 'tools');

    expect(groupByFolder([alpha, beta, gamma, delta])).toEqual([
        { folder: 'News', feeds: [gamma] },
        { folder: 'tools', feeds: [beta, delta] },
        { folder: null, feeds: [alpha] },
    ]);
    expect(groupByFolder([])).toEqual([]);
});

test('a folder is open until it is closed, and the choice is remembered', () => {
    expect(isFolderOpen('News')).toBe(true);

    rememberFolder('News', false);
    rememberFolder('Tools', false);
    rememberFolder('Tools', true);

    expect(isFolderOpen('News')).toBe(false);
    expect(isFolderOpen('Tools')).toBe(true);
});

test.each(['not json', '{"News":true}', '[1]'])('stored "%s" closes nothing', (value) => {
    stored = value;

    expect(isFolderOpen('News')).toBe(true);
});

test('the picker offers every folder, then the matches and creating what was typed', () => {
    const names = (typed: string) =>
        folderOptions(['News', 'Rust'], typed).map((option) => (option.isNew ? `Create ${option.name}` : option.name));

    expect(names(' ')).toEqual(['', 'News', 'Rust']);
    expect(names('ru')).toEqual(['Rust', 'Create ru']);
    expect(names(' Tools ')).toEqual(['Create Tools']);
    expect(names('rust')).toEqual(['Rust']);
});
