import type { ScriptTrial } from '../../types';

/** What an expression gives for the sample entry, or why it fails. */
export default function ScriptValue({ value }: { value: NonNullable<ScriptTrial['expression']> }) {
    return 'error' in value ? (
        <span className="trial-error">{value.error}</span>
    ) : (
        <strong>{value.value === '' ? 'empty' : value.value}</strong>
    );
}
