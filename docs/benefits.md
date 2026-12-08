---
title: Estimated gains over grep
nav_order: 7
---

# Estimated gains over an agent with grep and skills
{: .no_toc }

What does a tool like DeepScannerr save, compared with an AI agent that only has `grep`, file reading and a skill telling it how to audit? No study measures exactly this. The estimate below combines published studies on close cases, industry data on audits, and DeepScannerr's own measurements. Each source is rated for how far it can be trusted.

1. TOC
{:toc}

## Short answer

| Kind of work | Estimated gain | Confidence |
|---|---|---|
| Audit inventory: dependencies, licences, external calls | Tokens: 100 to 1,000 times fewer. Above all: complete and repeatable, where grep can only sample | Medium: our measurements and industry data, no direct study |
| Structural questions (callers, impact, flows) on repositories of a few hundred files or more | 70–90% fewer tokens, about half the tool calls, milliseconds instead of tens of seconds; quality equal or up to 10% lower if grep is taken away | Medium: one preprint, practitioner tests |
| Small repositories (tens of files) | None; grep can be cheaper | Medium |
| General coding tasks (fixing a bug) | +2 to +3 points of tasks solved on SWE-bench (about +10–15% relative for strong agents), at 5–30% higher cost per task | High: peer-reviewed |

## What the studies say

| Source | Reliability | Finding |
|---|---|---|
| [RepoGraph](https://arxiv.org/abs/2410.14684), ICLR 2025 | High, peer-reviewed | Adding a repository-level code graph to four agent frameworks on SWE-bench Lite (300 tasks) raised the share of tasks solved by 2.0 to 2.7 points (8 → 16, 82 → 89, 57 → 64, 55 → 61 tasks), an average relative gain of 32.8%. The cost per task rose by 5% to 30%. |
| [LocAgent](https://arxiv.org/abs/2503.09089), ACL 2025 | High, peer-reviewed | Locating the file to change by walking a code graph: 94.2% of the correct files within the first five answers, against 90.2% for the best agent without a graph (SWE-bench Lite, 274 tasks). The 86% cost reduction comes from a fine-tuned open model, not from the graph alone. |
| [Codebase-Memory](https://arxiv.org/abs/2603.27277), preprint 2026 | Medium: the authors built both the tool and the benchmark; one grader | A tree-sitter graph served over MCP against an agent that greps and reads files, 31 languages, Claude Opus 4.6: about 1,000 tokens per question instead of about 10,000, 2.3 tool calls instead of 4.8, answers in under a millisecond instead of 10–30 s. Quality 0.83 against 0.92. The graph wins at "who calls what" and at finding hubs; grep wins when the full source or every call site is needed, and on macro-heavy C. |
| Practitioner tests ([1](https://dev.to/pranav_raj_dae81effb8b57d/mcp-retrieval-cost-4x-more-tokens-than-grep-until-repo-size-flipped-it-5cfj), [2](https://menges.dev/writing/code-graph-mcp-servers-tested/), [3](https://kotharitechnotrick.com/grep-vs-codegraph-vs-graphify-vs-codebase-memory-mcp-a-real-token-cost-benchmark-for-ai-coding-agents/)) | Low: single authors, few questions | Mixed. On a 33-file repository the graph cost 4.1 times the tokens of grep; on a 249-file one it saved 86%. On large repositories, structural questions cost 29% of grep. Size decides. |
| [Is Grep All You Need?](https://arxiv.org/abs/2605.15184), preprint 2026 | Medium, and not about code | Grep beats embedding search for an agent's retrieval in most setups, on conversational memory. It argues against similarity search, not against an exact index: DeepScannerr uses no embeddings and complements grep. The same lesson is behind Claude Code's choice of grep over a vector database, reported [second hand](https://dev.to/harrisonsec/agent-retrieval-is-a-cost-curve-problem-why-claude-code-doesnt-use-rag-5c6m). |
| [Black Duck OSSRA 2025](https://www.blackduck.com/ossra) | Medium: a vendor, but the sample is real audits | 56% of 965 audited commercial codebases have licence conflicts, and nearly 30% of the conflicts come from transitive dependencies. The 2026 edition reports two thirds. |
| [Xia et al.](https://xin-xia.github.io/publication/TSE17.pdf), IEEE TSE 2018 | High, peer-reviewed, 78 professionals | Developers spend about 58% of their time understanding code. |

## Why audits gain the most

With grep and a skill, an agent has to read the manifests, the lockfiles, the package caches and the sources itself. A repository like [ollama](https://github.com/ollama/ollama) holds 446,127 lines of source: at roughly 10 tokens a line (an estimate), about 4.5 million tokens to read once — more than any model's context. The agent can only sample, and a sample is not an audit.

DeepScannerr scans it in 0.69 s and finds 955 packages, 852 declared licences and 659 external calls; an MCP client then reads them in pages of at most about 2,000 tokens. On the repositories of the [comparison](comparison.md):

| Repository | Source lines | Packages | Licences declared | External calls | Scan |
|---|---:|---:|---:|---:|---:|
| ollama/ollama | 446,127 | 955 | 852 | 659 | 0.69 s |
| spring-projects/spring-boot | 797,381 | 284 | 259 | 1,533 | 1.9 s |
| bitwarden/server | 2,435,825 | 1,037 | 519 | 2,389 | 2.7 s |
| grafana/grafana | 3,700,684 | 1,829 | 0 | 2,633 | 5.2 s |

Licences are found only for the packages present in the local package caches of the measuring machine (none for grafana, whose Go and npm packages were not installed there); the rest are reported as unknown, with the reason, and `deepscannerr doctor` says which command fills the cache.

The difference is not only cost:

- **Transitive dependencies.** Grep on manifests sees direct dependencies only; nearly 30% of licence conflicts come from transitive ones (OSSRA). DeepScannerr reads them from the lockfiles and names the direct dependency that pulls each one in.
- **Repeatability.** An agent driven by a language model does not give the same answer twice. DeepScannerr's output is identical byte for byte between runs ([V1 measurements](benchmark.md)), so an audit can be repeated and two releases compared with `diff`.
- **Coverage you can state.** On code with external calls planted on purpose, DeepScannerr found 90.5% of them at the right line and raised no false alarm ([V1 measurements](benchmark.md)). What it cannot determine is reported as unknown, not left out.

## Why structural questions gain on large code only

A graph answers "who calls this function" with one query and a short answer; grep returns every line that mentions the name, which the agent must then read and sort. The bigger the repository, the more grep returns and the more the graph saves — and on a few dozen files grep is already cheap. The quality loss measured by Codebase-Memory comes from questions that need the full source or every call site: keeping grep available alongside the graph removes most of it.

Our own [MCP benchmark](mcp-benchmark.md) measured less than the studies above: on 36 questions with small answers about three large repositories, DeepScannerr's server lowered the agent's cost by 18% to 31%, not 70–90%, and scored 98% on the 24 call-graph questions against grep's 99%: where its call graph lacked a call, the agent trusting it missed the callers behind it. Over all questions grep alone was right 99% of the time. The large savings need questions whose answer grep cannot find in two or three searches. How DeepScannerr's call graph compares with the compiler, and with Graphify and CodeGraph, is on the [comparison](comparison.md) page.

## Limits of this estimate

- No study compares exactly DeepScannerr with an agent using grep and a skill; the figures come from close cases.
- The token figures of Codebase-Memory are approximate (about 1,000 and about 10,000), and its grading was done by one author.
- SWE-bench measures fixing bugs, not auditing; it says little about the inventory case.
- The tokens-per-line ratio is an assumption; it varies with the language and the tokenizer.
- The audit figures above come from this project's own measurements on one machine.
