import type { ScriptPreview } from '../../types';
import Alert from '../atoms/Alert';
import Card from '../atoms/Card';

interface OutcomeProps {
    title: string;
    titles: string[];
    isDiscarded?: boolean;
}

function Outcome({ title, titles, isDiscarded = false }: OutcomeProps) {
    return (
        <div>
            <h3>
                {title} <span className="count">{titles.length}</span>
            </h3>
            {titles.length === 0 ? (
                <p className="meta">Nothing.</p>
            ) : (
                <ul className={isDiscarded ? 'outcome discarded' : 'outcome'}>
                    {titles.map((entryTitle, position) => (
                        <li key={`${position}-${entryTitle}`}>{entryTitle}</li>
                    ))}
                </ul>
            )}
        </div>
    );
}

export default function ScriptPreviewCard({ preview }: { preview: ScriptPreview }) {
    return (
        <Card title="Preview">
            {preview.error === null ? (
                <>
                    <p className="meta">Against what the feed serves right now. Nothing was saved.</p>
                    <div className="columns">
                        <Outcome title="Kept" titles={preview.kept} />
                        <Outcome title="Discarded" titles={preview.discarded} isDiscarded />
                    </div>
                </>
            ) : (
                <Alert kind="failure">{preview.error}</Alert>
            )}
        </Card>
    );
}
