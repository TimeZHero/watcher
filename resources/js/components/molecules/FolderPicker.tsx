import { type KeyboardEvent, useState } from 'react';
import { folderOptions } from '../../folders';
import Icon from '../atoms/Icon';
import { describedBy } from './FormField';

interface Props {
    value: string;
    folders: string[];
    hasError: boolean;
    onChange: (folder: string) => void;
}

const optionId = (position: number) => `folder-option-${position}`;

/** A select that can also create: nothing typed counts until an option is picked, so a typo never makes a folder. */
export default function FolderPicker({ value, folders, hasError, onChange }: Props) {
    const [isOpen, setIsOpen] = useState(false);
    const [typed, setTyped] = useState<string | null>(null);
    const [active, setActive] = useState(0);

    const known = value === '' || folders.includes(value) ? folders : [...folders, value];
    const options = folderOptions(known, typed ?? '');

    function open() {
        if (!isOpen) {
            setActive(Math.max(0, ['', ...known].indexOf(value)));
            setIsOpen(true);
        }
    }

    function close() {
        setIsOpen(false);
        setTyped(null);
    }

    function pick(position: number) {
        const option = options[position];
        if (option !== undefined) {
            onChange(option.name);
        }
        close();
    }

    function handleKey(event: KeyboardEvent) {
        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault();
            if (isOpen) {
                const step = event.key === 'ArrowDown' ? 1 : -1;
                setActive((active + step + options.length) % options.length);
            } else {
                open();
            }
        } else if (event.key === 'Enter' && isOpen) {
            event.preventDefault();
            pick(active);
        } else if (event.key === 'Tab' && typed !== null) {
            pick(active);
        } else if (event.key === 'Escape') {
            close();
        }
    }

    return (
        <div className={isOpen ? 'picker open' : 'picker'}>
            <input
                id="folder"
                role="combobox"
                value={typed ?? value}
                onChange={(event) => {
                    setTyped(event.target.value);
                    setActive(0);
                    setIsOpen(true);
                }}
                onClick={open}
                onBlur={close}
                onKeyDown={handleKey}
                maxLength={100}
                placeholder="No folder"
                autoComplete="off"
                spellCheck={false}
                aria-label="Folder"
                aria-expanded={isOpen}
                aria-controls="folder-options"
                aria-autocomplete="list"
                aria-activedescendant={isOpen ? optionId(active) : undefined}
                aria-invalid={hasError}
                aria-describedby={describedBy('folder')}
            />
            <Icon name="chevron" />
            {isOpen && (
                <ul className="picker-options" id="folder-options" role="listbox" aria-label="Folders">
                    {options.map((option, position) => (
                        <li
                            key={`${option.isNew}-${option.name}`}
                            id={optionId(position)}
                            role="option"
                            aria-selected={!option.isNew && option.name === value}
                            className={position === active ? 'active' : undefined}
                            onMouseDown={(event) => event.preventDefault()}
                            onMouseEnter={() => setActive(position)}
                            onClick={() => pick(position)}
                        >
                            {option.isNew && <Icon name="plus" />}
                            {option.isNew ? `Create "${option.name}"` : option.name === '' ? 'No folder' : option.name}
                        </li>
                    ))}
                </ul>
            )}
        </div>
    );
}
