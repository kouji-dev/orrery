# Tables

A CSV or TSV file as rows and columns in the desktop app's Files pane, in the place of its text. Read only: the file,
its strip and its edits stay the Files pane's, and Text, in the file strip, is one press away.

| File | What it holds |
| --- | --- |
| `views/table.tsx` | The view: reads the file it is given (`props().file`), watches it, draws the kit's `TableView` with `scroll`. |
| `views/csv.ts` | The parser, pure: where each record starts, a record's cells, the separator, the columns. |
| `test/csv.test.ts` | Its rules, one test each. |

## What it does

- The first record is the titles; an empty title reads `Column 3`. Each row starts with its line in the file, the one
  Text and Search show.
- `.tsv` is cut at tabs. Any other file at the one of `,` `;` tab `|` that cuts most of its first 10 records alike.
- Quotes as RFC 4180: `""` is a quote, a separator or a line end inside quotes is text. A quote opens only at a cell's
  start, so `1,5" pipe` joins nothing.
- Every cell is text: `007` stays `007`, a formula is shown and never run. A column of numbers is right aligned.
- The arrows, Page Up and Down, Home and End (with ctrl: first and last row) move the picked cell; ctrl+c copies all of
  it, each line end or tab as a space, so a paste in a terminal runs nothing. A pressed cell pressed again picks its
  row, copied with tabs between the cells.
- A change on disk is read again and the row in view stays by its number. A file shown again after another opens on the
  row it was left at.

## Limits

- 4 MiB, what the node reads for a view; Files has the same limit.
- No sort, no filter, no edit.
- 200 columns at most, and as many as the widest of the first 1,000 records: a longer record keeps its rest in its last
  cell, separators in.
- A cell is drawn on one line: a line end as `⏎`, 1,000 letters at most. Copying gives all of it, on one
  line too; Text gives the exact words.
- The place is kept for the last 200 files, until the pane shows no more table (Text pressed, or its last one closed).
  The picked cell and the sideways scroll are not kept.
- A quote that opens a cell and never closes: from its record on, each line is a row, and a line under the table says so.
- A file whose line ends are a lone CR (old Mac) reads as one record.
- A file that is not UTF-8 shows, with a line saying some letters could not be read.
- Without the machine it is on, the table stays as last read, and is read again once the machine connects.
