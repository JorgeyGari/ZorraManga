# mangatui

TUI to copy manga metadata from [listadomanga.es](https://www.listadomanga.es) into CBZ/EPUB files.
Optional cover download and Kobo optimization (like Kindle Comic Converter).

## Install

```
python -m venv .venv && .venv/bin/pip install -e .
.venv/bin/mangatui ~/Manga
```

## Flow

1. Pick files (folder scanned for `.cbz` / `.epub`). `a` all, `n` none.
2. Options: download cover, Kobo optimize (device, grayscale, split spreads, crop margins, RTL, CBZ or KEPUB).
3. Per file:
   - Match: choose the collection. Reused for later files of the same series.
   - Volume: auto-detected from filename or existing metadata. You confirm with Enter.
   - Fields: tick what to copy. Only ticked fields are written.
4. Run.

Keys: `ctrl+n` next, `ctrl+s` skip file, `esc` back/skip, `ctrl+q` quit.

## Output

- No Kobo: file edited in place (atomic swap). CBZ gets `ComicInfo.xml`. EPUB gets OPF fields + `calibre:series`. Cover = first CBZ page, or the EPUB cover image.
- Kobo: new file `name.kobo.cbz` or `name.kepub.epub` (fixed layout). Source stays untouched.

## Notes

- Kobo screen sizes come from KCC's device table. Fixed-layout KEPUB is not validated on a device or with epubcheck yet.
- First run downloads the title index (~28 requests), cached 7 days in `$XDG_CACHE_HOME/mangatui/`.
- Tests: `pip install -e .[dev] && pytest`.
