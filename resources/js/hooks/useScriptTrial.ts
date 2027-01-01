import { useHttp } from '@inertiajs/react';
import { useEffect, useState } from 'react';
import type { ScriptTrial } from '../types';

const WAIT_MILLISECONDS = 120;

interface Typing {
    script: string;
    expression: string | null;
    /** What stands before the dot being completed. */
    receiver: string | null;
}

interface Answer {
    typing: Typing;
    trial: ScriptTrial;
}

/**
 * Tries the script on the feed's sample entry shortly after the last change. The last outcome stays until the next
 * one; a value and completions are only given for the very expression they belong to.
 */
export function useScriptTrial(feed: number, { script, expression, receiver }: Typing, isEnabled: boolean) {
    const [answer, setAnswer] = useState<Answer | null>(null);
    const { transform, post, cancel } = useHttp<Typing, ScriptTrial | null>({ script, expression, receiver });

    useEffect(() => {
        if (!isEnabled) {
            return;
        }

        const timer = window.setTimeout(() => {
            const typing = { script, expression, receiver };
            transform(() => typing);
            // A trial that is cancelled or fails only means the values shown are not renewed
            post(`/feeds/${feed}/script-trial`, {
                onSuccess: (trial) => setAnswer(trial === null ? null : { typing, trial }),
            }).catch(() => undefined);
        }, WAIT_MILLISECONDS);

        return () => {
            window.clearTimeout(timer);
            cancel();
        };
        // The request functions are new on every render and must not start another trial
    }, [feed, script, expression, receiver, isEnabled]);

    return {
        outcome: answer?.trial.outcome ?? null,
        value: answer?.typing.expression === expression ? answer.trial.expression : null,
        completions: answer?.typing.receiver === receiver ? answer.trial.completions : [],
    };
}
