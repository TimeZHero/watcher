import { type KeyboardEvent, useLayoutEffect, useRef, useState } from 'react';
import { matching, type Writing } from '../../script';
import type { Completion, ScriptTrial } from '../../types';
import { describedBy } from './FormField';
import ScriptValue from './ScriptValue';

interface Props {
    script: string;
    cursor: number;
    writing: Writing | null;
    completions: Completion[];
    value: ScriptTrial['expression'];
    hasError: boolean;
    onChange: (script: string) => void;
    onCursor: (cursor: number) => void;
}

const optionId = (position: number) => `script-option-${position}`;

/**
 * The script's text with, at the cursor while typing, the value of what is written and what can follow it.
 * Moving the cursor or Escape closes the popup; Enter or Tab writes the chosen completion.
 */
export default function ScriptInput(props: Props) {
    const { script, cursor, writing, completions, value, hasError, onChange, onCursor } = props;
    const [isTyping, setIsTyping] = useState(false);
    const [active, setActive] = useState(0);
    const textarea = useRef<HTMLTextAreaElement>(null);
    const mirror = useRef<HTMLDivElement>(null);
    const marker = useRef<HTMLSpanElement>(null);
    const popup = useRef<HTMLDivElement>(null);
    const knownCursor = useRef(cursor);

    const options = isTyping && writing !== null ? matching(writing, completions) : [];
    const isOpen = isTyping && (options.length > 0 || value !== null);

    // A textarea does not say where its cursor is, so the same text is laid out behind it and measured.
    // Set through the element, not React's `style`: the Content-Security-Policy refuses style attributes.
    function placePopup() {
        if (textarea.current === null || mirror.current === null || marker.current === null || popup.current === null) {
            return;
        }

        mirror.current.style.width = `${textarea.current.clientWidth}px`;
        const room = textarea.current.offsetWidth - popup.current.offsetWidth;
        const below = marker.current.offsetTop + marker.current.offsetHeight - textarea.current.scrollTop;
        const top = Math.max(0, Math.min(below, textarea.current.offsetHeight));
        popup.current.style.left = `${Math.max(0, Math.min(marker.current.offsetLeft, room))}px`;
        popup.current.style.top = `${top}px`;
    }

    useLayoutEffect(placePopup);

    function moved(to: number) {
        if (to !== knownCursor.current) {
            knownCursor.current = to;
            onCursor(to);
            setIsTyping(false);
        }
    }

    function write(completion: Completion | undefined) {
        const input = textarea.current;
        if (input === null || writing === null || completion === undefined) {
            return;
        }

        input.focus();
        input.setSelectionRange(writing.start, cursor);
        // The one way to insert text that the browser's undo can take back
        document.execCommand('insertText', false, completion.before + completion.after);
        const end = writing.start + completion.before.length;
        input.setSelectionRange(end, end);
    }

    function handleKey(event: KeyboardEvent) {
        if (!isOpen) {
            return;
        }

        if (event.key === 'Escape') {
            setIsTyping(false);
        } else if (options.length > 0 && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
            event.preventDefault();
            setActive((active + (event.key === 'ArrowDown' ? 1 : -1) + options.length) % options.length);
        } else if (options.length > 0 && !event.shiftKey && (event.key === 'Enter' || event.key === 'Tab')) {
            event.preventDefault();
            write(options[active]);
        }
    }

    return (
        <div className="script-input">
            <textarea
                ref={textarea}
                id="script"
                rows={10}
                value={script}
                onChange={(event) => {
                    knownCursor.current = event.target.selectionStart;
                    onCursor(event.target.selectionStart);
                    onChange(event.target.value);
                    setActive(0);
                    setIsTyping(true);
                }}
                onSelect={(event) => moved(event.currentTarget.selectionStart)}
                onKeyDown={handleKey}
                onScroll={placePopup}
                onBlur={() => setIsTyping(false)}
                spellCheck={false}
                autoComplete="off"
                placeholder="!entry.prerelease"
                aria-autocomplete="list"
                aria-controls={options.length > 0 ? 'script-options' : undefined}
                aria-activedescendant={options.length > 0 ? optionId(active) : undefined}
                aria-invalid={hasError}
                aria-describedby={describedBy('script')}
            />
            <div className="script-mirror" ref={mirror} aria-hidden="true">
                {script.slice(0, writing?.start ?? cursor)}
                <span ref={marker}>{'\u200b'}</span>
            </div>
            {isOpen && (
                <div className="script-popup" ref={popup}>
                    {value !== null && (
                        <p className="script-popup-value">
                            <ScriptValue value={value} />
                        </p>
                    )}
                    {options.length > 0 && (
                        <ul id="script-options" role="listbox" aria-label="What can be written here">
                            {options.map((option, position) => (
                                <li
                                    key={option.name}
                                    id={optionId(position)}
                                    role="option"
                                    aria-selected={position === active}
                                    title={option.meaning}
                                    ref={(row) => {
                                        if (position === active) {
                                            row?.scrollIntoView({ block: 'nearest' });
                                        }
                                    }}
                                    onMouseDown={(event) => event.preventDefault()}
                                    onClick={() => write(option)}
                                >
                                    <code>{option.before + option.after}</code>
                                    <span>{option.value === '' ? 'empty' : (option.value ?? option.meaning)}</span>
                                </li>
                            ))}
                        </ul>
                    )}
                </div>
            )}
        </div>
    );
}
