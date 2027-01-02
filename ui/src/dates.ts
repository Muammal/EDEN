// Dates as Eden's calendar keeps them: "2026-12-31 14:00", as on the clock.

const two = (n: number) => String(n).padStart(2, "0");

export const dateOf = (d: Date) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
export const timeOf = (d: Date) => `${two(d.getHours())}:${two(d.getMinutes())}`;

/** The start of the day in "2026-12-31". */
export function day(date: string) {
  const [year, month, dayOfMonth] = date.split("-").map(Number);
  return new Date(year, month - 1, dayOfMonth);
}

/** When a page came out: "31 Dec 2026", or whatever its service says, such as "3 days ago". */
export const cameOut = (date: string) =>
  /^\d{4}-\d\d-\d\d$/.test(date) ? day(date).toLocaleDateString([], { day: "numeric", month: "short", year: "numeric" }) : date;

export const later = (date: Date, days: number) => new Date(date.getFullYear(), date.getMonth(), date.getDate() + days);

/** The first day of the week where the user lives: 0 is Sunday. */
export function weekStart() {
  try {
    const locale = new Intl.Locale(navigator.language) as any;
    return ((locale.getWeekInfo?.() ?? locale.weekInfo).firstDay as number) % 7;
  } catch {
    return 1;
  }
}

/** The six weeks that show the month of this day. */
export function weeksOf(month: Date) {
  const first = new Date(month.getFullYear(), month.getMonth(), 1);
  const start = later(first, -((first.getDay() - weekStart() + 7) % 7));
  return Array.from({ length: 6 }, (_, week) => Array.from({ length: 7 }, (_, d) => later(start, week * 7 + d)));
}
