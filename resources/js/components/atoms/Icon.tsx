const PATHS = {
    alert: 'M12 8v5m0 3.5v.5M10.3 3.9 2.6 17.2A2 2 0 0 0 4.3 20h15.4a2 2 0 0 0 1.7-2.8L13.7 3.9a2 2 0 0 0-3.4 0Z',
    back: 'M19 12H5m6-6-6 6 6 6',
    check: 'm5 12.5 4.5 4.5L19 7.5',
    chevron: 'm9 6 6 6-6 6',
    close: 'M6 6l12 12M18 6 6 18',
    download: 'M12 4v11m-4.5-4.5L12 15l4.5-4.5M5 19h14',
    edit: 'm14.5 5.5 4 4M4 20l1-4.5L16.5 4a2.1 2.1 0 0 1 3 0l.5.5a2.1 2.1 0 0 1 0 3L8.5 19 4 20Z',
    lock: 'M7 11V8a5 5 0 0 1 10 0v3M6 11h12a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1Z',
    external: 'M14 5h5v5m0-5-8 8M11 6H7a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2v-4',
    moon: 'M20 14.5A8 8 0 0 1 9.5 4 8 8 0 1 0 20 14.5Z',
    more: 'M5 10.4a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2Zm7 0a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2Zm7 0a1.6 1.6 0 1 0 0 3.2 1.6 1.6 0 0 0 0-3.2Z',
    pause: 'M9 5v14M15 5v14',
    play: 'M7 5v14l11-7-11-7Z',
    plus: 'M12 5v14M5 12h14',
    read: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z',
    spinner: 'M12 3a9 9 0 1 0 9 9',
    refresh: 'M20 5v5h-5M4 19v-5h5M19.4 10A8 8 0 0 0 5.3 8M4.6 14a8 8 0 0 0 14.1 2',
    sun: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM12 2v2m0 16v2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M2 12h2m16 0h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4',
    trash: 'M4 7h16M10 11v6m4-6v6M9 7V4.5h6V7M6 7l1 12.5h10L18 7',
    unread: 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z',
    upload: 'M12 15V4m-4.5 4.5L12 4l4.5 4.5M5 19h14',
} as const;

export type IconName = keyof typeof PATHS;

const FILLED: ReadonlySet<IconName> = new Set(['unread', 'more']);

export default function Icon({ name }: { name: IconName }) {
    return (
        <svg
            className={`icon icon-${name}`}
            viewBox="0 0 24 24"
            fill={FILLED.has(name) ? 'currentColor' : 'none'}
            aria-hidden="true"
        >
            <path
                d={PATHS[name]}
                stroke="currentColor"
                strokeWidth="1.75"
                strokeLinecap="round"
                strokeLinejoin="round"
            />
        </svg>
    );
}
