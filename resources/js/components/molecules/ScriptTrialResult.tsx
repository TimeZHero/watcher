import type { ScriptTrial } from '../../types';
import Badge from '../atoms/Badge';
import ScriptValue from './ScriptValue';

interface Props {
    expression: string | null;
    value: ScriptTrial['expression'];
    outcome: ScriptTrial['outcome'] | null;
}

function Outcome({ outcome }: { outcome: ScriptTrial['outcome'] }) {
    if (outcome === 'discarded') {
        return <Badge tone="danger">Discarded</Badge>;
    }
    if ('error' in outcome) {
        return <span className="trial-error">{outcome.error}</span>;
    }

    return (
        <>
            <Badge tone="primary">Kept</Badge>
            {Object.entries(outcome.kept).map(([name, value]) => (
                <span key={name}>
                    <code>{name}</code> becomes {value === '' ? 'empty' : value}
                </span>
            ))}
        </>
    );
}

/** What is under the cursor, and what the whole script does, for the feed's newest entry. */
export default function ScriptTrialResult({ expression, value, outcome }: Props) {
    return (
        <dl className="trial">
            <div>
                <dt>{expression === null ? 'At the cursor' : <code>{expression}</code>}</dt>
                <dd>
                    {expression === null
                        ? 'Write entry. or feed. to see its value'
                        : value !== null && <ScriptValue value={value} />}
                </dd>
            </div>
            <div>
                <dt>Newest entry</dt>
                <dd>{outcome !== null && <Outcome outcome={outcome} />}</dd>
            </div>
        </dl>
    );
}
