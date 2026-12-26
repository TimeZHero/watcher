import { describe, expect, test } from 'vite-plus/test';
import { fullDate, period, timeAgo } from './time';

const NOW = new Date(2026, 11, 26, 12, 0, 0).getTime();

function before(milliseconds: number): string {
    return new Date(NOW - milliseconds).toISOString();
}

function localDay(day: number, hour: number): string {
    return new Date(2026, 11, day, hour, 0, 0).toISOString();
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

describe('timeAgo', () => {
    test.each([
        [30_000, 'just now'],
        [5 * MINUTE, '5 minutes ago'],
        [HOUR, '1 hour ago'],
        [3 * HOUR, '3 hours ago'],
        [DAY, 'yesterday'],
        [31 * DAY, 'last month'],
        [800 * DAY, '2 years ago'],
    ])('%i ms ago reads "%s"', (elapsed, expected) => {
        expect(timeAgo(before(elapsed), NOW)).toBe(expected);
    });

    test('a moment still to come reads as the future', () => {
        expect(timeAgo(before(-2 * HOUR), NOW)).toBe('in 2 hours');
    });
});

describe('period', () => {
    test.each([
        [26, 0, 'Today'],
        [26, 23, 'Today'],
        [25, 23, 'Yesterday'],
        [25, 0, 'Yesterday'],
        [24, 23, 'This week'],
        [20, 12, 'This week'],
        [19, 12, 'This month'],
        [1, 12, 'This month'],
    ])('day %i at %i:00 is listed under "%s"', (day, hour, expected) => {
        expect(period(localDay(day, hour), NOW)).toBe(expected);
    });

    test('older than a month is "Earlier"', () => {
        expect(period(before(40 * DAY), NOW)).toBe('Earlier');
    });

    test('an entry from late yesterday is not "Today" even when less than 24 hours passed', () => {
        const justAfterMidnight = new Date(2026, 11, 26, 0, 5, 0).getTime();

        expect(period(localDay(25, 23), justAfterMidnight)).toBe('Yesterday');
    });
});

test('fullDate names the day and the time', () => {
    const formatted = fullDate(localDay(26, 9));

    expect(formatted).toContain('Dec 26, 2026');
    expect(formatted).toContain('9:00');
});
