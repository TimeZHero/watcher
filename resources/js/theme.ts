export type Theme = 'light' | 'dark';

const STORAGE_KEY = 'theme';

function isTheme(value: string | null): value is Theme {
    return value === 'light' || value === 'dark';
}

/** The theme chosen on this browser, if any. Storage can be unavailable (private mode), which means no choice. */
function chosenTheme(): Theme | null {
    try {
        const stored = window.localStorage.getItem(STORAGE_KEY);

        return isTheme(stored) ? stored : null;
    } catch {
        return null;
    }
}

export function currentTheme(): Theme {
    return chosenTheme() ?? (window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
}

/** Without a choice the page follows the system. */
export function applyChosenTheme(): void {
    const theme = chosenTheme();
    if (theme !== null) {
        document.documentElement.dataset.theme = theme;
    }
}

export function chooseTheme(theme: Theme): void {
    document.documentElement.dataset.theme = theme;
    try {
        window.localStorage.setItem(STORAGE_KEY, theme);
    } catch {
        // The choice then lasts until the page is reloaded
    }
}
