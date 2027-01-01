import { type ReactNode, useState } from 'react';
import { isFolderOpen, rememberFolder } from '../../folders';
import Button from '../atoms/Button';
import Icon from '../atoms/Icon';

interface Props {
    /** `null` heads the feeds that are in no folder. */
    name: string | null;
    count: number;
    /** Whether a feed inside failed, which a closed folder would hide. */
    hasError: boolean;
    /** One card holding the heading and the feeds, for a page rather than a sidebar. */
    isCard?: boolean;
    children: ReactNode;
}

/** Feeds under a heading that opens and closes. Which ones are closed is remembered on this browser. */
export default function Folder({ name, count, hasError, isCard = false, children }: Props) {
    const title = name ?? 'No folder';
    const key = name ?? '';
    const [isOpen, setIsOpen] = useState(() => isFolderOpen(key));

    function toggle() {
        rememberFolder(key, !isOpen);
        setIsOpen(!isOpen);
    }

    return (
        <section className={isCard ? 'folder-card' : 'folder-group'} aria-label={title}>
            <Button variant="folder" icon="chevron" expanded={isOpen} onClick={toggle}>
                <span className="folder-title">{title}</span>
                {hasError && !isOpen && (
                    <span className="feed-link-error" title="A feed inside could not be refreshed">
                        <Icon name="alert" />
                    </span>
                )}
                {count > 0 && <span className="count">{count}</span>}
            </Button>
            {isOpen && children}
        </section>
    );
}
