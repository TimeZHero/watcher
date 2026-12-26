import type { AuthKind } from './auth';

export type Collects = 'releases' | 'tags';

export interface Source {
    label: string;
    collects: Collects | null;
}

export interface FeedLink {
    id: number;
    title: string;
    unread: number;
    has_error: boolean;
    is_paused: boolean;
}

export interface Entry {
    id: number;
    title: string;
    url: string;
    author: string | null;
    content: string | null;
    published_at: string;
    is_read: boolean;
    feed_id: number;
    feed_title: string;
    feed_site_url: string | null;
}

export interface PageLink {
    url: string | null;
    label: string;
    active: boolean;
}

export interface Paginated<Item> {
    data: Item[];
    links: PageLink[];
    last_page: number;
}

export interface Feed {
    id: number;
    title: string;
    source: Source;
    site_url: string | null;
    has_script: boolean;
    has_credentials: boolean;
    is_paused: boolean;
    entries: number;
    last_fetched_at: string | null;
    last_error: string | null;
}

export interface EditedFeed {
    id: number;
    title: string;
    source: Source;
    site_url: string | null;
    script: string | null;
    /** How the feed signs in; the credentials themselves never reach the page. */
    auth_kind: AuthKind | null;
    is_paused: boolean;
    last_fetched_at: string | null;
    last_error: string | null;
}

export interface ScriptPreview {
    kept: string[];
    discarded: string[];
    error: string | null;
}

export interface Notice {
    kind: 'success' | 'info' | 'failure';
    message: string;
}
