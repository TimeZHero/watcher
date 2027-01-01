import { useState } from 'react';
import { useRequest } from '../../hooks/useRequest';
import { useScriptTrial } from '../../hooks/useScriptTrial';
import { expressionToShow, writingAt } from '../../script';
import type { EditedFeed } from '../../types';
import Button from '../atoms/Button';
import FormField from '../molecules/FormField';
import ScriptInput from '../molecules/ScriptInput';
import ScriptInputs from '../molecules/ScriptInputs';
import ScriptTrialResult from '../molecules/ScriptTrialResult';

interface Props {
    feed: EditedFeed;
    script: string;
    error?: string;
    onChange: (script: string) => void;
}

/** The script with, next to it, what it can use and what it does to the feed's newest entry as it is typed. */
export default function ScriptEditor({ feed, script, error, onChange }: Props) {
    const [cursor, setCursor] = useState(script.length);
    const writing = writingAt(script, cursor);
    const expression = expressionToShow(script, cursor, Object.keys(feed.sample ?? {}));
    const receiver = writing?.receiver ?? null;
    const { outcome, value, completions } = useScriptTrial(
        feed.id,
        { script, expression, receiver },
        feed.sample !== null,
    );
    const refresh = useRequest('post', '/refreshes', { only: ['feed'] });

    return (
        <div className="script-editor">
            <div className="field">
                <FormField
                    label="Script"
                    control="script"
                    hint="Optional. Runs on every entry to discard or rewrite it."
                    error={error}
                >
                    <ScriptInput
                        script={script}
                        cursor={cursor}
                        writing={writing}
                        completions={completions}
                        value={value}
                        hasError={error !== undefined}
                        onChange={onChange}
                        onCursor={setCursor}
                    />
                </FormField>
                {feed.sample === null ? (
                    <div className="actions">
                        <span className="field-hint">This feed has no entries yet. Refresh it to see live values.</span>
                        <Button
                            size="small"
                            icon="refresh"
                            busy={refresh.busy}
                            onClick={() => refresh.send({ feed: feed.id })}
                        >
                            Refresh
                        </Button>
                    </div>
                ) : (
                    <ScriptTrialResult expression={expression} value={value} outcome={outcome} />
                )}
            </div>
            <ScriptInputs sample={feed.sample} />
        </div>
    );
}
