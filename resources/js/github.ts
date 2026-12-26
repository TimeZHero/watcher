import type { Collects } from './types';

const REPOSITORY = /^(?:https:\/\/github\.com\/)?[\w.-]+\/[\w.-]+\/?$/;

export const COLLECTS_OPTIONS: { value: Collects; label: string }[] = [
    { value: 'releases', label: 'Releases' },
    { value: 'tags', label: 'Tags' },
];

export const COLLECTS_HINT = 'Releases are the versions a repository published with notes. Tags lists every tag.';

/** Mirrors what the server accepts as a GitHub repository, to offer the releases or tags choice while typing. */
export function isRepository(input: string): boolean {
    const typed = input.trim();

    return REPOSITORY.test(typed) && (typed.startsWith('https://') || !typed.includes('://'));
}
