# OE Universal Core 0.5 — подтверждённый baseline

Дата: 2026-12-01. Проверенный head: `42d25dc683be7a187230e0b1dbee3456d7a2e2f4`.

Источники: [Rust CI #80](https://github.com/RayZenGreallyzzz/OE/actions/runs/46691679661), [Linux stable job](https://github.com/RayZenGreallyzzz/OE/actions/runs/46691679661/job/142800510722), [старый движок smoke](https://github.com/RayZenGreallyzzz/OE/actions/runs/46691679609), [PR #59](https://github.com/RayZenGreallyzzz/OE/pull/59).

## Проверки на момент фиксации

- Linux Rust 1.75 и stable, Windows Rust 1.75 и stable — success.
- macOS Rust 1.75 и stable — queued; результат неизвестен.
- ARM64 Android cross-check, JNI bridge, native adapters — success.
- Linux stable: 42 теста прошли, 0 ошибок (17 unit + 24 integration + 1 benchmark smoke). FFI отдельно: 1 тест прошёл.
- Прежний JavaScript engine smoke — success.
- Vulkan software: llvmpipe (CPU), 129 значений проверено. Не аппаратный GPU-тест.
- JNI артефакт oe-rust-android-arm64 собран; не APK и не запуск на планшете.

## Full benchmark, Linux stable

Артефакт [benchmark-full-linux-stable](https://github.com/RayZenGreallyzzz/OE/actions/runs/46691679661/artifacts/15511565909), CSV прочитан из скачанного ZIP.
Linux x86_64, 4 доступных логических CPU, release (debug_assertions=false), 1 прогрев и 11 замеров. Модель CPU и RAM хоста в данном benchmark не записаны.

```csv
case,units_per_sample,samples,min_ns,median_ns,p95_ns,max_ns
ecs_query_update,32768,11,1701160,1711245,1726809,1726809
cpu_saxpy,262144,11,22353,23054,24195,24195
tensor_matmul,2097152,11,1171565,1176283,1484799,1484799
jobs_roundtrip,32,11,16455,21612,30005,30005
cpu_render,65536,11,109893,110254,129923,129923
```

Лог: All benchmark correctness checks passed.
Пример simulation: entities=100, sum=4970.00.
Пример learn_xor: BCE 0.78217 -> 0.00132.
Пример hybrid: 8 ticks, failures=0.

Измерения не означают FPS реальной игры, пропускную способность LLM, производительность аппаратного GPU или Android. P95 при 11 замерах равен максимуму по выбранной методике. CI-хосты не являются контролируемым оборудованием; не сравнивать разные машины как регрессию.

## Вывод и следующий шаг

На проверенных платформах код Stage 1–5 проходит проверки; macOS и реальное Android-устройство остаются непроверенными. Базовые измерения сохранены, можно проектировать ограниченный планировщик приоритетов, не обещая ускорения без повторных сопоставимых замеров. Главную ветку не сливать до завершения проверки и решения владельца.
