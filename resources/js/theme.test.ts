import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';
import { applyChosenTheme, chooseTheme, currentTheme } from './theme';

let stored: Map<string, string>;
let dataset: Record<string, string>;
let systemIsDark: boolean;
let storageFails: boolean;

beforeEach(() => {
    stored = new Map();
    dataset = {};
    systemIsDark = false;
    storageFails = false;

    vi.stubGlobal('document', { documentElement: { dataset } });
    vi.stubGlobal('window', {
        localStorage: {
            getItem: (key: string) => {
                if (storageFails) {
                    throw new Error('storage unavailable');
                }

                return stored.get(key) ?? null;
            },
            setItem: (key: string, value: string) => {
                if (storageFails) {
                    throw new Error('storage unavailable');
                }
                stored.set(key, value);
            },
        },
        matchMedia: () => ({ matches: systemIsDark }),
    });
});

afterEach(() => {
    vi.unstubAllGlobals();
});

test('with no choice the theme follows the system', () => {
    expect(currentTheme()).toBe('light');

    systemIsDark = true;

    expect(currentTheme()).toBe('dark');
});

test('a choice is remembered and wins over the system', () => {
    systemIsDark = true;

    chooseTheme('light');

    expect(dataset.theme).toBe('light');
    expect(stored.get('theme')).toBe('light');
    expect(currentTheme()).toBe('light');
});

test('a remembered choice is applied to the page', () => {
    stored.set('theme', 'dark');

    applyChosenTheme();

    expect(dataset.theme).toBe('dark');
});

test('with no choice the page is left to the system', () => {
    applyChosenTheme();

    expect(dataset.theme).toBeUndefined();
});

test('an unknown stored value counts as no choice', () => {
    stored.set('theme', 'sepia');

    applyChosenTheme();

    expect(dataset.theme).toBeUndefined();
    expect(currentTheme()).toBe('light');
});

test('unavailable storage means no choice, and choosing still themes the page', () => {
    storageFails = true;

    expect(currentTheme()).toBe('light');

    chooseTheme('dark');

    expect(dataset.theme).toBe('dark');
});
