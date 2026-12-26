const MILLISECONDS_IN_DAY = 86_400_000;

const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
    ['year', 31_536_000],
    ['month', 2_592_000],
    ['day', 86_400],
    ['hour', 3_600],
    ['minute', 60],
];

const PERIODS: [string, number][] = [
    ['Today', 1],
    ['Yesterday', 2],
    ['This week', 7],
    ['This month', 30],
];

const relative = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
const absolute = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short' });

export function timeAgo(timestamp: string, now: number): string {
    const secondsAgo = Math.round((now - new Date(timestamp).getTime()) / 1000);

    for (const [unit, secondsInUnit] of UNITS) {
        if (Math.abs(secondsAgo) >= secondsInUnit) {
            return relative.format(-Math.round(secondsAgo / secondsInUnit), unit);
        }
    }

    return 'just now';
}

export function fullDate(timestamp: string): string {
    return absolute.format(new Date(timestamp));
}

/** Midnight, in the reader's own timezone, of the day the moment falls on. */
function startOfDay(moment: number | string): number {
    const day = new Date(moment);
    day.setHours(0, 0, 0, 0);

    return day.getTime();
}

/** The heading an entry is listed under, counted in calendar days: "Today" ends at midnight, not 24 hours later. */
export function period(timestamp: string, now: number): string {
    const daysAgo = Math.round((startOfDay(now) - startOfDay(timestamp)) / MILLISECONDS_IN_DAY);

    return PERIODS.find(([, withinDays]) => daysAgo < withinDays)?.[0] ?? 'Earlier';
}
