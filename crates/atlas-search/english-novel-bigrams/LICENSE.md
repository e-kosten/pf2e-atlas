Source: Severi Luoto and Andreas van Cranenburgh, *Psycholinguistic LIWC and
n-gram counts in a corpus of 1145 English and Dutch novels*, Mendeley Data,
version 2, 2020. [DOI 10.17632/tmp32v54ss.2](https://doi.org/10.17632/tmp32v54ss.2).
The dataset is licensed under [Creative Commons Attribution 4.0 International](https://creativecommons.org/licenses/by/4.0/).

Atlas uses the aggregate bigram counts from the 694 English novels. The authors'
table is limited to the 100,000 most frequent pairs appearing in at least ten texts.
The source is `english/bigrams_overall.csv` in the published `english_ngrams.zip`
(SHA-256 of the CSV: `a5fe4c9d9900a3d5bcd7c0dd865f11796b444ab70a59b92e69a31fe12b5e53f7`).
Atlas lowercases and NFC-normalizes each pair, retains pairs of two alphabetic
words separated by one space, sums counts for equivalent pairs, and exports
73,833 lexically sorted pairs and counts as UTF-8 TSV.
SHA-256 of the TSV: `3a844c95cd5099e98ab6d930e3051599cc619be894e4f13a87ccff113687f435`.
