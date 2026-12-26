import { type ReactNode, useEffect, useRef, useState } from 'react';
import Button from '../atoms/Button';

interface Props {
    /** What the menu is for, e.g. "Actions for Laravel News". */
    label: string;
    /** The menu's buttons. `close` is for the ones that finish their work without leaving the page. */
    children: (close: () => void) => ReactNode;
}

export default function Menu({ label, children }: Props) {
    const [isOpen, setIsOpen] = useState(false);
    const menu = useRef<HTMLDivElement>(null);

    useEffect(() => {
        if (!isOpen) {
            return;
        }

        function closeWhenOutside(event: MouseEvent) {
            if (event.target instanceof Node && menu.current?.contains(event.target) !== true) {
                setIsOpen(false);
            }
        }

        function closeOnEscape(event: KeyboardEvent) {
            if (event.key === 'Escape') {
                setIsOpen(false);
            }
        }

        document.addEventListener('mousedown', closeWhenOutside);
        document.addEventListener('keydown', closeOnEscape);

        return () => {
            document.removeEventListener('mousedown', closeWhenOutside);
            document.removeEventListener('keydown', closeOnEscape);
        };
    }, [isOpen]);

    return (
        <div className="menu" ref={menu}>
            <Button variant="ghost" icon="more" label={label} expanded={isOpen} onClick={() => setIsOpen(!isOpen)} />
            {isOpen && <div className="menu-items">{children(() => setIsOpen(false))}</div>}
        </div>
    );
}
