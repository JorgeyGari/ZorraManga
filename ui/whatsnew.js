// What's new, shown once after an update. One entry per release, short English lines without apostrophes;
// the Spanish text of every line goes into the ES table of i18n.js (tests/whatsnew.rs checks both).
export const NOTES = {
  '1.2.0': [
    'Chapter list for Eurocomics volumes: the app finds where each chapter starts by comparing the pages with other sources, and your reader shows them as a table of contents.',
    'It asks before the first such download. You can change the answer in Settings.',
    'Better search for Spanish editions of series with a different title, such as Oyasumi Punpun, and for file names with dots instead of spaces.',
    'The default Telegram channel is now Eurocomicss.',
    'Fixed a blank window on some Linux systems with NVIDIA graphics.',
    'A short list of what is new now appears after each update.',
  ],
  '1.1.0': [
    'Home shelves by genre: pick your favourite genres and get a shelf for each one.',
    'The whole interface is now available in Spanish.',
  ],
};
