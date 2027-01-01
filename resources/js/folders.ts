const STORAGE_KEY = 'closed-folders';

export interface FolderGroup<Item> {
    /** `null` holds the feeds that are in no folder. */
    folder: string | null;
    feeds: Item[];
}

/** Folders alphabetically, then the feeds in none. Feeds keep the order they came in. */
export function groupByFolder<Item extends { folder: string | null }>(feeds: Item[]): FolderGroup<Item>[] {
    const loose = feeds.filter((feed) => feed.folder === null);
    const groups = folderNames(feeds).map((folder) => ({
        folder,
        feeds: feeds.filter((feed) => feed.folder === folder),
    }));

    return loose.length > 0 ? [...groups, { folder: null, feeds: loose }] : groups;
}

export function folderNames(feeds: { folder: string | null }[]): string[] {
    const names = new Set(feeds.map((feed) => feed.folder).filter((folder) => folder !== null));

    return [...names].sort((first, second) => first.localeCompare(second));
}

export interface FolderOption {
    /** Empty for "no folder". */
    name: string;
    isNew: boolean;
}

/** What the folder picker offers: everything until something is typed, then what matches it and, last, creating it. */
export function folderOptions(folders: string[], typed: string): FolderOption[] {
    const name = typed.trim();
    const wanted = name.toLowerCase();
    if (wanted === '') {
        return ['', ...folders].map((folder) => ({ name: folder, isNew: false }));
    }

    const matches = folders
        .filter((folder) => folder.toLowerCase().includes(wanted))
        .map((folder) => ({ name: folder, isNew: false }));
    const exists = folders.some((folder) => folder.toLowerCase() === wanted);

    return exists ? matches : [...matches, { name, isNew: true }];
}

/** The folders closed on this browser. Storage can be unavailable or hold anything, which means none. */
function closedFolders(): string[] {
    try {
        const stored: unknown = JSON.parse(window.localStorage.getItem(STORAGE_KEY) ?? '[]');

        return Array.isArray(stored) ? stored.filter((folder) => typeof folder === 'string') : [];
    } catch {
        return [];
    }
}

export function isFolderOpen(folder: string): boolean {
    return !closedFolders().includes(folder);
}

export function rememberFolder(folder: string, isOpen: boolean): void {
    const others = closedFolders().filter((closed) => closed !== folder);
    try {
        window.localStorage.setItem(STORAGE_KEY, JSON.stringify(isOpen ? others : [...others, folder]));
    } catch {
        // The choice then lasts until the page is left
    }
}
