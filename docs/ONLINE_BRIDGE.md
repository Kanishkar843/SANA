# Desktop online bridge

The Windows desktop uses a local, bundled JavaScript child process for optional ChatGPT plan inference and the news briefing. OAuth takes place in the system browser with SANA's own registration. Tokens stay in the Windows user profile, protected by current-user DPAPI. The bridge reads the same local SANA registration validated in Phase Zero and distinguishes a saved plan grant from a successful inference response.

## Build and invoke

Use Node.js 22, npm, and Windows PowerShell. From the repository root:

```powershell
npm --prefix phase-zero ci --ignore-scripts --no-audit --no-fund
npm --prefix phase-zero test
npm --prefix phase-zero run bundle:desktop
```

The result at `phase-zero/dist/sana-online.mjs` has no adjacent file dependencies. The package publisher should supply a pinned, checksum-verified Node runtime or document the prerequisites. Pass the absolute bridge path to Node and communicate over standard input and output. No file or browser-extension permissions are used.

| Operation | Input | JSONL output |
| --- | --- | --- |
| `status` | None | `status` with boolean `connected` and `planEnabled`. This reads local state without requesting a model. |
| `connect` | None | `browser` after opening the consent page, then `status`. Begin this operation only after the user selects Connect. |
| `respond` | One UTF-8 line with JSON `message` and `history`. History entries have `role` and `content`. The bridge accepts at most twelve prior turns. | `model` with `slug`, zero or more `delta` with `text`, then terminal `completed` once OpenAI completes streaming. |
| `news` | None | `news` with a freshness `status`, `retrievedAt`, `cacheAgeSeconds`, and cited `items`. |

Each operation writes a safe `error` with `code` and `message` on failure and exits with status 1. For cancellation during `respond`, write `{"cancel":true}` followed by a newline before closing standard input. A completed or cancelled turn should stop its UI speech queue according to the local session state. The parent should serialize foreground connect attempts and keep reasoning disabled until the user opts in. History is caller-owned and the bridge keeps it in memory only. The direct Responses request has storage disabled and exposes no file, shell, or external actions.

The authorization record sits under `%LOCALAPPDATA%\SANA\phase-zero`. A forced shutdown during a credential update can leave a `session.lock`. If SANA keeps reporting a busy connection after all SANA processes have closed, remove only that lock file before retrying. The account owner can remotely disconnect SANA from ChatGPT settings.

## News freshness

The news operation fetches public feeds directly from [OpenAI](https://openai.com/news/rss.xml), [Google DeepMind](https://deepmind.google/blog/rss.xml), and the [NVIDIA Developer Blog](https://developer.nvidia.com/blog/feed/). It accepts recent, publication-dated entries and only links back to those publishers. Publication dates and event dates are separate fields. Event dates remain empty because these feeds do not provide a reliable event-date field. Summaries are short feed excerpts if available.

`fresh` means all feeds were reachable and the briefing contains current results. `partial` means a feed failed and can include cached entries for that publisher. `cached` means current news could not be refreshed and SANA has previous dated results. `unavailable` means SANA has no recent items to show. Cache age represents the oldest fetched item displayed in the result. Individual entries also include their retrieval date and freshness expiry. Cache data lives under `%LOCALAPPDATA%\SANA\desktop\news.json`. The news request carries no ChatGPT credentials or conversation content.
