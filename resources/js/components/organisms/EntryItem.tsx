import { useState } from 'react';
import type { Entry } from '../../types';
import Button from '../atoms/Button';
import Time from '../atoms/Time';

interface Props {
    entry: Entry;
    isRead: boolean;
    /** Left out when the list already shows a single feed. */
    showsFeed: boolean;
    onRead: (entry: Entry, isRead: boolean) => void;
}

export default function EntryItem({ entry, isRead, showsFeed, onRead }: Props) {
    const [isOpen, setIsOpen] = useState(false);

    function markRead() {
        if (!isRead) {
            onRead(entry, true);
        }
    }

    function toggle() {
        setIsOpen(!isOpen);
        markRead();
    }

    return (
        <li className={isRead ? 'entry read' : 'entry'}>
            <div className="entry-row">
                {entry.content !== null && (
                    // Stretched over the row, so a click anywhere but the title and the read mark shows the details
                    <button
                        className="entry-expand"
                        type="button"
                        aria-expanded={isOpen}
                        aria-label={`${isOpen ? 'Hide' : 'Show'} the details of ${entry.title}`}
                        onClick={toggle}
                    />
                )}
                <div className="entry-summary">
                    <a
                        className="entry-title"
                        href={entry.url}
                        target="_blank"
                        rel="noopener noreferrer"
                        onClick={markRead}
                    >
                        {entry.title}
                    </a>
                    <span className="meta">
                        {showsFeed && <span>{entry.feed_title}</span>}
                        {entry.author !== null && <span>{entry.author}</span>}
                        <Time at={entry.published_at} />
                    </span>
                </div>
                <Button
                    variant={isRead ? 'ghost' : 'mark'}
                    size="small"
                    icon={isRead ? 'read' : 'unread'}
                    label={`Mark ${entry.title} as ${isRead ? 'unread' : 'read'}`}
                    onClick={() => onRead(entry, !isRead)}
                />
            </div>
            {isOpen && entry.content !== null && (
                <div className="entry-body">
                    {/* Sanitized on the server when stored */}
                    <div className="prose" dangerouslySetInnerHTML={{ __html: entry.content }} />
                    {entry.feed_site_url !== null && (
                        <Button variant="ghost" size="small" icon="external" href={entry.feed_site_url} target="site">
                            {entry.feed_title}
                        </Button>
                    )}
                </div>
            )}
        </li>
    );
}
