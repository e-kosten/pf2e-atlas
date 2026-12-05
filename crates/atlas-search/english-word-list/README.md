# Atlas Search English word list

This list is derived from [English Speller Database release 2026.02.25](https://github.com/en-wl/wordlist/releases/tag/rel-2026.02.25),
commit `7e99edab8e32f9f9ea2b15f249ca8d4d67237410`.

From that checkout, run `make scowl.db`, followed by these upstream exports:

```sh
./scowl --db scowl.db word-list 60 A 1 > american.txt
./scowl --db scowl.db word-list 60 B,Z 5 > british.txt
```

Combine both files. Keep alphabetic entries, lowercase them, normalize them
to NFC, deduplicate, sort by Unicode code point, and write UTF-8 with one word
per LF-terminated line. Atlas embeds the result in the web-capable search build.

The list has 93,392 entries. Its SHA-256 is `5a6fe18b390179c72b97c5152c3babec1b5b26f2d6418c4d29b5011f1d07b460`.
See [LICENSE.txt](LICENSE.txt) for the upstream notice.
