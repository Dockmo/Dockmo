// Short sayings for the quotes widget. Written for Dockmo (plain proverbs and
// reminders, nothing attributed to anyone), so there is nothing to credit.

export const QUOTES: string[] = [
  "Small steps still cross the whole road.",
  "Begin before you feel ready.",
  "Good work is quiet work.",
  "Rest is part of the plan, not a break from it.",
  "One clear task beats ten half-started ones.",
  "Today only needs your next honest effort.",
  "A tidy desk is a calm start.",
  "Slow is smooth, and smooth gets far.",
  "What you repeat, you become good at.",
  "Done is a kind of progress too.",
  "Look up from the screen once in a while.",
  "Drink some water. Stretch your shoulders.",
  "The best time to plant was years ago. The next best is now.",
  "Patience is a skill you can practise.",
  "Make it work, make it clear, then make it fast.",
  "Doubt is a signal to check, not to stop.",
  "Ask the simple question. Someone else was wondering too.",
  "Leave things a little better than you found them.",
  "A short walk can untie a long problem.",
  "Focus is choosing what to ignore.",
  "Courage is starting while still unsure.",
  "Your first draft only has to exist.",
  "Kind words cost nothing and travel far.",
  "Enough is a good amount.",
  "Trust the process, then check the results.",
  "Every expert once read the beginner pages.",
  "Mistakes are the receipts of trying.",
  "Breathe in. Breathe out. Carry on.",
  "Plans change; direction can stay.",
  "Curiosity keeps the work young.",
  "You do not have to finish everything today.",
  "Write it down so your head can rest.",
  "Quiet hours make loud ideas.",
  "Sharp tools and clear goals save time.",
  "Be gentle with your future self: leave notes.",
  "Gratitude turns what we have into enough.",
  "A fresh start is only one decision away.",
  "Listen first; the answer may already be spoken.",
  "Keep going. Keep it simple. Keep it kind.",
  "Dusk is a fine time to finish and begin again.",
];

/** Index for a moment in time, changing every `everyS` seconds. */
export function quoteIndex(nowMs: number, everyS: number, salt = 0): number {
  return (Math.floor(nowMs / 1000 / Math.max(5, everyS)) + salt) % QUOTES.length;
}
