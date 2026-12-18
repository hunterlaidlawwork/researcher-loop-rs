# Tests

- Unit tests live inside `src/**` (`#[cfg(test)]`).
- `tests/cli.rs` drives the compiled binary with `--offline-fixtures tests/fixtures` and temporary
  `--data-dir` / `--hermes-home` directories.
- No test performs network I/O or touches the real `~/.hermes`, `~/.local/share` or `~/.config`.

```sh
cargo test --locked
```

Fixture files and what they simulate:

| Fixture | Content |
|---|---|
| `arxiv.xml` | Two Atom entries, one with a DOI |
| `openalex.json` | Two works; first duplicates the arXiv DOI, second has an inverted abstract |
| `semanticscholar.json` | Two papers, one DOI |
| `crossref.json` | Two works; one duplicate DOI, one JATS abstract |
| `pubmed_search.json`, `pubmed_summary.json`, `pubmed_fetch.xml` | Two PMIDs, DOIs, abstract XML |
| `huggingface.json`, `huggingface_readme.md` | Two models + README snippet |
| `github.json`, `github_readme.md` | Two repos + README snippet |
| `wikipedia.json` | Two search results |
| `bluepages_arxiv-search.json` | Success payload whose URL duplicates an arXiv entry |
| `bluepages_wikipedia-summary.json` | Listing/payment refusal (skipped paid) |
| `bluepages_open-library-search.json` | Generic results payload |
| `planner_ovh.json` | OpenAI-compatible chat completion containing a JSON plan |

Expected offline pipeline totals: 18 fetched, 14 unique across 9 sources, 1 BluePages paid refusal
skipped, 14 notes and 14 dataset rows; the second run adds 0 rows.
