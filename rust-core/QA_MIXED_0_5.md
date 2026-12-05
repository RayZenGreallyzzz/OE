# OE Universal Core 0.5 — Mixed workload baseline (Stage 6–7)

Дата: 2026-12-01. Проверенный head: 1f2c1ca39ed5b495643848b328b3b4c328bedefb.
[CI #96](https://github.com/RayZenGreallyzzz/OE/actions/runs/46693676325), [Linux stable job](https://github.com/RayZenGreallyzzz/OE/actions/runs/46693676325/job/142807667267), [raw CSV artifact](https://github.com/RayZenGreallyzzz/OE/actions/runs/46693676325/artifacts/15512941552).

Linux/Windows Rust 1.75/stable, ARM64 cross-check, JNI bridge, native adapters: success. macOS 1.75/stable на момент проверки queued. Linux stable: 47 тестов, 0 ошибок (21+6+6+5+7+1+1). Smoke и full mixed benchmark: All mixed benchmark correctness checks passed.

## Full release benchmark

Linux x86_64, 11 повторов для каждой пары policy/workers. CSV скачан и обработан: 616 строк, 22 background, 44 normal, 88 interactive в каждой паре policy/workers. Median и nearest-rank p95 в миллисекундах, от общего release gate (не чистое время вычисления). Одинаковый порядок отправки: background, normal, interactive. Прогрев и чередование политик. CPU модель в этом отчёте не зафиксирована.

| Workers | Policy | Class | Median start ms | Median finish ms | P95 start ms | P95 finish ms |
|---:|---|---|---:|---:|---:|---:|
| 1 | FIFO | background | 2.920177 | 8.888680 | 5.962911 | 11.840459 |
| 1 | FIFO | interactive | 11.738390 | 11.752015 | 11.981472 | 11.994296 |
| 1 | FIFO | normal | 11.658489 | 11.658895 | 11.920889 | 11.921360 |
| 1 | weighted | background | 3.048256 | 9.121531 | 6.422058 | 12.402408 |
| 1 | weighted | interactive | 3.012079 | 3.027433 | 6.408071 | 6.420725 |
| 1 | weighted | normal | 3.047325 | 3.047801 | 6.421517 | 6.421917 |
| 2 | FIFO | background | 0.016721 | 5.930143 | 0.018035 | 6.298552 |
| 2 | FIFO | interactive | 5.967762 | 5.989100 | 6.368122 | 6.383450 |
| 2 | FIFO | normal | 5.925916 | 5.926328 | 6.307088 | 6.307499 |
| 2 | weighted | background | 0.091085 | 5.994492 | 0.147023 | 12.998244 |
| 2 | weighted | interactive | 0.051892 | 0.072634 | 0.119581 | 0.132455 |
| 2 | weighted | normal | 0.089892 | 0.090683 | 0.146361 | 0.146742 |

Median interactive completion latency improved approximately 3.88x (1 worker) and 82.46x (2 workers) in this deliberately background-first burst. Background P95 worsened; no general speedup claim. No real game FPS, LLM tokens/s, sustained-load, physical Android or GPU measurement. Results justify exploring optional admission policy, not its numeric thresholds. Stage 8 remains independently unverified.
