# Azure DevOps

`quiver-devops` works with Azure DevOps over its REST API (version 7.1): it reads
work items, comments, iterations, repositories, branches, pull requests,
pipelines and runs, and it changes work items, comments, links, pull requests,
votes, pull request completion and pipeline runs — per organisation, and only
after the user allowed writing for that organisation.

## Access

Azure DevOps has **several** accesses, one per organisation. The user adds them
in the quiver window under **Tools → DevOps → Organisationen**, and quiver passes
the whole list as JSON in `QUIVER_ACCESS` (old name `QUIVER_ZUGAENGE`). The keys
of that JSON are the field names below; the tool reads the English key first
(`project`, `write`, `allow_insecure`, `ca_certificate`) and falls back to the
German one.

| Field of one organisation | Kind | Meaning |
| --- | --- | --- |
| `url` | URL, required | e.g. `https://dev.azure.com/example` or an Azure DevOps Server like `https://tfs.example.test/tfs/DefaultCollection` |
| `projekt` | text | Default project |
| `pat` | password, required | Personal access token; the entry links to the token page of that organisation |
| `unverschluesselt_erlauben` | switch, default off | Allow plain `http` |
| `ca_zertifikat` | text | PEM file of the company CA |
| `schreiben` | switch, default off | Allows the nine writing tools |

Every tool takes `connection`; with exactly one organisation the name may be left
out. `projekt` may also be given per call; if neither the access nor the call names
a project, the tool answers with a hint and sends **no** request.

## Tools

Nineteen tools are read-only (`readOnlyHint`), nine change something
(`destructiveHint`).

| Tool | Kind | What it does | Parameters |
| --- | --- | --- | --- |
| `devops_status` | read | The organisations: address, default project, writing on/off, `verifyCertificate: true` (no certificate switch in this entry). No request, no PAT | `connection` |
| `devops_testen` | read | Log on and report who is signed in | `connection` |
| `devops_projekte` | read | Projects with state and visibility | `connection` |
| `devops_workitems_suchen` | read | WIQL search (`wiql`) or the convenient `text`, `status`, `type`, `assigned_to_me`; `top` default 50, max 200 | `connection`, `project`, `wiql`, `text`, `status`, `type`, `assigned_to_me`, `top` |
| `devops_workitem` | read | One work item with description, acceptance criteria and links | `connection`, `project`, `id`, `max_chars` (default 4000) |
| `devops_workitem_kommentare` | read | All comments with author and date | `connection`, `project`, `id`, `max_chars` |
| `devops_workitem_typen` | read | The project's work item types with their states | `connection`, `project` |
| `devops_iterationen` | read | A team's sprints; with `current` only the running one | `connection`, `project`, `team` (required), `current` |
| `devops_iteration_workitems` | read | The work items of one iteration | `connection`, `project`, `team`, `iteration` |
| `devops_repos` | read | Git repositories with default branch and size | `connection`, `project` |
| `devops_branches` | read | Branches of a repository with short SHA and creator | `connection`, `project`, `repo` |
| `devops_pull_requests` | read | Pull requests, default `status: active`, optionally per repo or creator | `connection`, `project`, `repo`, `status`, `creator`, `top` |
| `devops_pull_request` | read | One pull request with reviewers and votes, linked work items and at most 20 commits | `connection`, `project`, `repo`, `id`, `max_chars` |
| `devops_pull_request_threads` | read | Comment threads, without the system threads DevOps creates for votes and pushes | `connection`, `project`, `repo`, `id`, `max_chars` |
| `devops_pipelines` | read | YAML pipelines with folder | `connection`, `project` |
| `devops_laeufe` | read | The latest runs, `top` default 10, filtered by pipeline and branch | `connection`, `project`, `pipeline`, `branch`, `top` |
| `devops_lauf` | read | One run with state, times and the failed steps from the timeline | `connection`, `project`, `run` |
| `devops_lauf_log` | read | The **end** of a step's log, default the last 200 lines | `connection`, `project`, `run`, `log`, `lines` |
| `devops_profile` | read | The organisations of the entry, without PATs | – |
| `devops_workitem_anlegen` | write | Create a work item: type, title, description, assignee, area, iteration, parent | `connection`, `project`, `type`, `title`, `description`, `assigned_to`, `area`, `iteration`, `parent` |
| `devops_workitem_aendern` | write | Change fields as a list `{field, value}`, or via `status`, `title`, `assigned_to` | `connection`, `project`, `id`, `fields`, `status`, `title`, `assigned_to` |
| `devops_workitem_kommentieren` | write | Add a comment to a work item | `connection`, `project`, `id`, `text` |
| `devops_workitem_verknuepfen` | write | Link two work items (`kind` `parent`, `child`, `related`) or remove the link again | `connection`, `project`, `id`, `target`, `kind`, `remove` |
| `devops_pull_request_anlegen` | write | Create a pull request, optionally linking work items as `ArtifactLink` | `connection`, `project`, `repo`, `source`, `target`, `title`, `description`, `draft`, `work_items` |
| `devops_pull_request_kommentieren` | write | A new comment thread, or a reply in an existing one | `connection`, `project`, `repo`, `id`, `text`, `thread` |
| `devops_pull_request_abstimmen` | write | Vote as the signed-in user: `approve`, `approve-with-suggestions`, `wait`, `reject`, `reset` | `connection`, `project`, `repo`, `id`, `vote` |
| `devops_pull_request_abschliessen` | write | Complete a pull request like “Complete” in the portal: merge strategy (default `noFastForward`), delete the source branch (default), merge commit message (default `Merged PR <id>: <title>`), move work items (default off). With `auto_complete` it only arms auto-complete. Refuses drafts, conflicts, unfinished policies and a stale source commit; it bypasses no policy | `connection`, `project`, `repo`, `id`, `merge_strategy`, `delete_source_branch`, `commit_message`, `transition_work_items`, `auto_complete` |
| `devops_pipeline_starten` | write | Queue a pipeline run with branch, variables and template parameters | `connection`, `project`, `pipeline`, `branch`, `variables`, `parameters` |

Work item fields, descriptions and comments are HTML; the tools turn them into
text and shorten them via `max_chars` (default 4000) with a note on what was
dropped.

## Write switch

**Schreiben erlauben** (`schreiben` → `DEVOPS_SCHREIBEN`, English `write` →
`DEVOPS_WRITE`), **per organisation**, default off. While it is off, each of the
nine writing tools answers “Schreiben ist für <connection> aus – im quiver-Fenster
einschalten.” and **no request goes to DevOps**. A customer organisation stays
read-only until someone switches it on in the quiver window.

## Token, errors and rate limits

- **Auth** is HTTP Basic with an empty user and the PAT as password:
  `Authorization: Basic base64(":" + PAT)`. That header is the only place the PAT
  ever appears — no answer, error text, log or test output contains it.
- **`api-version`** rides on every request (`7.1`; the comment endpoints use
  `7.1-preview.4` and `_apis/connectionData` uses `7.1-preview.1`, where DevOps
  still requires the preview — plain `7.1` answers HTTP 400, “The resource is
  under preview”).
- **401, or 203 with an HTML login page** (DevOps redirects a rejected token),
  becomes “PAT für <connection> ungültig oder abgelaufen – im quiver-Fenster unter
  Tools → DevOps erneuern.” and is **not** retried.
- **429** is retried at most twice, honouring `Retry-After`, and **only for
  reading calls**. A create or update is never repeated: only the server knows
  whether it landed.
- A reachable address, a valid PAT and a known project are all needed before a
  call leaves the machine; a missing project is a hint, not a request with an
  empty project.

## Connection test

The library entry carries `connectionTest: ["testen"]`, so quiver shows a
**“Verbindung testen”** button for every access in this program. Every organisation is asked for `connectionData`; the first line names the organisation and the account behind the PAT.

```
$ quiver-devops testen
OK · beispiel · Alex Beispiel · 210 ms
```

The first line is the summary the window shows. A failure ends with exit 1 and puts
cause and remedy in the first line on stderr (certificate → the `ca_certificate`
field, `401` → user, password or token, DNS or timeout → address and VPN). No
password, token or header appears in any line. Background:
[connection test](../verbindung.md).

## Completing a pull request

`devops_pull_request_abschliessen` does what “Complete” does in the portal, and
nothing beyond it:

1. It **reads** the pull request (`GET …/pullRequests/{id}`) and refuses three
   cases with a plain sentence instead of a request: the status is not `active`
   (already completed, or abandoned), the pull request is a **draft**, or the
   `mergeStatus` is not `succeeded` — then the cause is named: conflicts,
   `rejectedByPolicy`, `failure`, or DevOps still computing after a merge.
2. It sends `PATCH …/repositories/{repo}/pullRequests/{id}` with
   `status: completed`, `lastMergeSourceCommit` set to the commit it just read
   (so a stand that went stale in between is **not** completed) and
   `completionOptions`: `mergeStrategy`, `deleteSourceBranch`,
   `mergeCommitMessage`, `transitionWorkItems`.
3. It polls the pull request for at most about 20 seconds until DevOps reports
   `completed` **and** a merge commit. The answer is short: merge commit, target
   branch, and whether the source branch was deleted.

There is **no `bypass_policy` parameter** and no other way to jump over a policy.
When DevOps refuses — a required reviewer, a build validation, an unfinished
policy — its own message is quoted in plain text and a line says that nothing was
bypassed. Nothing is retried: a failed `PATCH` stays failed.

With `auto_complete: true` the tool arms auto-complete instead of merging:
`autoCompleteSetBy` is set to the signed-in user (from `_apis/connectionData`) and
DevOps completes the pull request once reviewers and builds are green.

Decision record: [ADR 0007](../adr/0007-devops-mit-pat.md).
