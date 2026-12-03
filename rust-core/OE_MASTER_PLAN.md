# OE Universal Core — мастер-план

Дата фиксации: 2026-12-01. Базовая версия: 0.4.
Ветка разработки: rust-universal-core. Базовый коммит: 349b24e53a38a67c34e5eff1277b3a7c87fe21e5.

## 1. Цель проекта

Orvetra Engine (OE) — универсальное модульное вычислительное ядро для игр всех жанров и ИИ-ассистентов. Игровые и ИИ-подсистемы используют общий runtime, но могут работать независимо. Гибридный режим объединяет их в одном приложении, например для голосового ассистента с персонажем в интерактивном 3D-мире.

Цель — не монолит и не обязательная зависимость игры от LLM. Текстовый ассистент должен работать без графики, а обычная игра — без языковой модели.

## 2. Архитектура

```text
Host: Android / Windows / Linux / macOS
              |
      Platform adapters (JNI / C ABI / Rust)
              |
      OE shared runtime
      ECS | Events | Jobs | Clock | Budgets | Diagnostics
              |
      Math | CPU compute | GPU compute | Assets
              |
    +---------+-------------------+
    |                             |
 Game modules                 AI modules
 2D/3D render                 Tensor / model execution
 Physics / animation          Training / inference
 Audio / navigation           Memory / language / vision / speech
 World streaming / network    Agents / tools / permissions
    |                             |
    +-------- Hybrid mode --------+
```

Модули сверху — целевая архитектура, не заявление о текущей реализации.

Принципы:
- Rust как основа. Сохранить безопасное ядро без внешних зависимостей, если это практически возможно; платформенные и сторонние зависимости изолировать в отдельных пакетах.
- CPU fallback; GPU — опциональное ускорение. Отдельные интерфейсы графических и вычислительных задач.
- Подключение только необходимых модулей, независимые профили Game, AI, Hybrid и Headless.
- Ограниченные очереди, память и время работы; измерять реальные ресурсы отдельно от логических резервирований.
- Не блокировать UI/рендер-поток длительными операциями; поддерживать отмену и завершение.
- Версионировать ABI, форматы сцен и чекпойнтов; сохранять стабильные идентификаторы отдельно от ECS handle.
- Локальный режим без сети; сетевые возможности явно включаются.
- Инструменты агентов ограничены разрешениями; чувствительные действия требуют подтверждения, память ассистента доступна для просмотра и удаления.
- Существующий Android-редактор Java/C++ и браузерный прототип не заменять до проверки нового ядра.

## 3. Фактическое состояние 0.4

Источник: [README ядра](README.md) и код базового коммита.

| Подсистема | Состояние |
|---|---|
| Runtime / ECS / Events | Последовательные стадии, типизированные ресурсы и события следующего тика, ECS с поколениями; события не ограничены |
| Jobs / Budget / FixedStep | Ограниченная очередь CPU; нет отмены и дедлайнов; логический бюджет байтов |
| Math / Scene / Camera / Assets | TRS, иерархия, камеры, меши и текстуры |
| Render / Software / TileMap | CPU reference-растеризатор и извлечение Draw; нет интерактивного GPU renderer |
| Tensor / Neural / Autograd | f32 операции, небольшой бинарный классификатор, независимый скалярный tape |
| GPU adapter | wgpu 0.19.4, SAXPY и синхронный readback; нет GPU tensor training |
| FFI / JNI | Числовые дескрипторы, create/tick/frame/destroy, отдельный ARM64-мост; в APK не подключён |
| CI | Настроены проверки Rust 1.75/stable, desktop OS, ARM64, FFI/JNI и software Vulkan; успешные результаты на момент фиксации не подтверждены |

Нет полноценной физики, LLM, сетевого игрового runtime и песочницы плагинов. Не выдавать наличие прототипа или теста за готовность к production.

## 4. Дорожная карта (предложение, версии уточняются по результатам тестов)

| Этап | Общая платформа | Game | AI | Критерий завершения |
|---|---|---|---|---|
| 0.5 | Ограничение событий, метрики, тесты нагрузки, отмена задач, ARM64 bridge | Тестовый Android host | Headless host | CI проходит; lifecycle и лимиты проверены; APK smoke на устройстве |
| 0.6 | Форматы ресурсов, стабильные ID, CPU/GPU buffers | GPU graphics pipeline, GLB/PNG, 2D/3D сцена | Интерфейс вычислительного бэкенда | Воспроизводимый рендер сцены; реальные замеры на устройстве |
| 0.7 | Планировщик зависимостей и профили устройств | Коллизии, физика, анимация, навигация, звук | Тензорные операции и чекпойнты | Маленькая игровая сцена с фиксированным шагом; тест сохранения модели |
| 0.8 | Версионирование и ресурсы приложений | Стриминг мира, LOD, игровой сетевой адаптер | Tensor autodiff, GPU kernels, интерфейс inference | CPU/GPU parity с допусками; нагрузочные тесты |
| 0.9 | Права доступа, аудит, интеграционные тесты | Примеры разных жанров | Локальный LLM-бэкенд, память, инструменты, речь/зрение через адаптеры | Независимый текстовый ассистент и гибридная сцена; проверка изоляции |
| 1.0 | Стабильные публичные интерфейсы и документация | Подтверждённые SDK и примеры | Подтверждённый assistant SDK | Регрессионные, платформенные, ресурсные и security-тесты |

Все жанры — долгосрочная цель. RPG/MMORPG, FPS/TPS, RTS, гонки, симуляторы, sandbox, 2D, open world и VR/AR требуют отдельных подсистем и тестов. Не обещать их поддержку до реализации.

## 5. Ближайший этап 0.5: порядок работ

- [ ] Проверить фактические результаты существующего CI на базовом коммите. Исправлять сборочные ошибки до расширения функциональности.
- [x] Реализовать bounded Events (код и тесты добавлены; прохождение CI ещё не подтверждено). Лимит 4096 по умолчанию, настройка with_event_limit, явная ошибка EventCapacity, сохранена семантика tick N -> N+1. Два буфера ограничены по количеству, не по байтам.
- [x] Добавить метрики событий и опциональное автоматическое профилирование runtime (код и тесты добавлены, CI не подтверждён). Ограничены записи систем, есть агрегаты целых тиков, счётчики вызовов/ошибок и пропусков; нет истории кадров.
- [x] Реализовать кооперативную отмену и дедлайны JobPool (код и тесты добавлены, CI не подтверждён). CancelToken, JobContext, ControlledJob; проверка до работы, в checkpoint и после успешной работы. Нет принудительного прерывания или приоритетов. Примеры simulation и learn_xor используют один API.
- [x] Добавить ResourceController и настраиваемые профили Game/Assistant/Hybrid/Headless: общие Budget и JobPool, лимиты ECS/events/profile, резервирование временных байтов задач (код и тесты добавлены, CI не подтверждён). Не измеряет реальные RAM/VRAM, нагрев и не меняет приоритеты.
- [x] Добавить воспроизводимый benchmark ECS/CPU SAXPY/Tensor/Jobs/CPU Render, smoke correctness test и запуск через CI (код и конфигурация добавлены).
- [x] Получить первый реальный Linux release CSV baseline: [QA_BASELINE_0_5.md](QA_BASELINE_0_5.md). 42 теста на Linux stable, 0 ошибок; Windows/Linux 1.75/stable, C ABI, software Vulkan и Android ARM64/JNI успешны. macOS на момент фиксации в очереди; физический Android не проверен.
- [x] Реализовать опциональный Priority Scheduler: три класса, weighted round robin 4:2:1 по числу dispatch, FIFO внутри класса, общая ёмкость; интеграция с Budget/Task Controller. Добавлены четыре теста; новый CI ещё не подтверждён.
- [x] Добавить mixed priority benchmark FIFO/weighted (ECS/SAXPY/Tensor, 1 и 2 workers, 14 задач, CSV latency, проверка порядка для одного worker). Настроен CI smoke/full.
- [x] Подтвердить Rust CI Stage 6–7 на Linux/Windows 1.75/stable, ARM64/JNI и native adapters; Linux stable 47 тестов, 0 ошибок. Mixed benchmark: [QA_MIXED_0_5.md](QA_MIXED_0_5.md). macOS ещё в очереди.
- [x] Stage 8: добавить opt-in AdaptivePolicy (гистерезис, три состояния, фоновые квоты, реальные snapshots очереди и Budget, latency от хоста), пять тестов. Пороги предварительные, не автоматический контроль GPU/нагрева.
- [x] Stage 8: Linux/Windows 1.75/stable и Android ARM64 cross-check успешны, Linux stable 52 теста, 0 ошибок ([CI #106](https://github.com/RayZenGreallyzzz/OE/actions/runs/46700768793)). macOS в очереди.
- [x] Добавить повторяемый hybrid regression: 1600 тиков, 100 циклов изменения логического бюджета, ECS/events, 2 workers, Tensor, приоритет и адаптивные квоты. CI #132: тест успешно пройден.
- [ ] Проверить длительную нагрузку и подобрать адаптивную политику на реальном устройстве.
- [x] Stage 9: добавить отдельный Android smoke host game.oe.smoke, JNI diagnostic ECS/Tensor/Jobs/Adaptive, HandlerThread lifecycle, ARM64 debug APK build/verify в CI. Существующий редактор не меняется.
- [x] Stage 9 CI #125: Linux/Windows 1.75/stable, macOS 1.75, ARM64 cross-check и native adapters успешны; 2 FFI теста, включая shared_core_smoke, успешны. macOS stable отменён. JNI .so собран; APK блокирован отсутствием sdkmanager в PATH.
- [x] Исправить обнаружение SDK в CI: использовать уже установленные пакеты, искать sdkmanager по абсолютному пути при необходимости; включить static STL и проверку ARM64 ELF/16K alignment.
- [x] CI #132: APK успешно собран, v2/v3 подпись и ELF 16 KiB проверены, Linux stable 53 теста, 0 ошибок; Windows/Linux 1.75/stable, macOS 1.75, Android ARM64 и native adapters успешны. macOS stable отменён, общий CI не зелёный. [APK artifact](https://github.com/RayZenGreallyzzz/OE/actions/runs/46729402932/artifacts/15531083917).
- [ ] Испытать ABI и lifecycle на физическом arm64-v8a Android (PASS, pause/resume, reset, поворот, повторный запуск).
- [ ] Документировать результаты, ограничения и следующий шаг. Не менять основной редактор до отдельного решения.

Прогресс этапа 0.5: bounded Events реализован, счётчики accepted/rejected и текущая/ожидающая длина добавлены; пример hybrid и runtime-тесты мигрированы на Result. RuntimeProfile добавлен: opt-in, ограничение имён, wall-clock систем и целых тиков, тесты и вывод в hybrid. Task Controller добавлен; старый submit сохранён, новый submit_controlled применён в игровой симуляции и обучении сети. Resource Controller добавлен; simulation и learn_xor используют профили с общим учётом памяти. Performance Benchmark добавлен: 5 сценариев, smoke/full, CSV, CI matrix. Подтверждённый baseline Stage 1–5 сохранён отдельно. Stage 6: Priority Scheduler и mixed priority benchmark добавлены. Stage 6–7 подтверждены на Linux/Windows, измерения сохранены. Stage 8: Linux/Windows CI подтверждён. Stage 9: независимый smoke APK и расширенная диагностика JNI добавлены; требуется результат сборки и проверка на устройстве. Версия пакета остаётся 0.4.0 до завершения этапа.

## 6. Начало работ 0.6 (параллельно проверке 0.5 на устройстве)

- [x] Stage 1: StableId — ненулевой 128-битный ID, канонический текст/байты, bounded Catalog<T>, пять тестов. Независим от ECS handle; назначение ID и сохранение данных остаются ответственностью хоста. CI нового кода ещё не подтверждён.
- [x] Stage 2: OERF v1 — оболочка ресурсов (StableId, kind, сортированные ссылки, payload, CRC32, лимиты, Budget при encode, borrowed decode), семь тестов. Не семантический декодер или криптографическая защита. CI ещё не подтверждён.
- [x] Stage 1–2: CI #145 Linux/Windows 1.75/stable, Android ARM64, APK и native adapters успешны; Linux stable 65 тестов, 0 ошибок. macOS на момент проверки в очереди.
- [x] Stage 3: ResourceManager — ограниченный in-memory каталог OERF, проверка существования зависимостей, неизменяемые пакеты, счётчики зависимых ресурсов, явная выгрузка и Budget; шесть тестов. CI Stage 3 ещё не подтверждён.
- [x] Stage 3: CI #152 полностью success (9 заданий, все desktop Rust 1.75/stable, ARM64, APK, native adapters); Linux stable 71 тест, 0 ошибок. Физический Android не проверен.
- [ ] Типизированные форматы payload по потребности, отдельно файловое сохранение, миграции и фоновая загрузка.
- [x] Stage 4: BufferBackend + CpuStorage и persistent GpuBuffer, синхронные частичные f32 transfers, проверка границ/владельца, логический Budget для storage/staging/scratch. Три CPU-теста и расширение software Vulkan smoke; новый CI не подтверждён.
- [x] Stage 4: CI #163 success, все 9 заданий, Linux stable 74 теста и 2 FFI теста; persistent transfers проверены через llvmpipe, не физический GPU.
- [x] Stage 5: PersistentCompute + CPU/GPU SAXPY на существующих f32 buffers, четыре последовательных dispatch без промежуточного readback, общий тест паритета, два CPU-теста, GPU smoke. Синхронные команды; CI нового кода ещё не подтверждён.
- [x] Stage 5–6: Linux/Windows 1.75/stable, ARM64/JNI и native adapters CI #187 успешны; persistent SAXPY/matmul проверены на llvmpipe, 79 тестов core и 2 FFI. macOS в очереди.
- [x] Stage 6: MatrixCompute CPU/GPU, проверяемые row-major прямоугольные матрицы, WGSL 8x8, цепочка matmul без промежуточного readback, три CPU-теста и GPU smoke. Benchmark CPU/wgpu с отдельным upload/kernel/download/total, CSV CI. Результат Stage 6 ещё не подтверждён.
- [x] Matrix benchmark CSV #187: CPU 1.587628 ms total median, software wgpu 2.674269 ms, 128x96 × 96x160, 11 замеров; аппаратный GPU не измерен.
- [x] Stage 7: отдельный offscreen GPU flat renderer (Assets/Draw/Mat4, indexed triangles, RGBA8 + depth, Budget, readback с row padding), render_smoke и PPM artifact в CI. Код не подтверждён тестами.
- [x] Stage 7: CI #199 native adapters подтверждает offscreen graphics/depth/readback; Linux/Windows и ARM64/APK успешны.
- [x] Stage 8: GPU RGBA8 textures, UV, nearest clamp, integer tint, opaque-only; Budget для texture/staging, один core-тест и расширенный render_smoke (6 texel, alpha rejection, textured cube PPM). Новый код не подтверждён CI.
- [x] Stage 8: CI #213 Linux/Windows 1.75/stable, ARM64/APK, native adapters успешны, Linux stable 80 core tests, Vulkan texture smoke успешно; macOS в очереди. [PPM artifact](https://github.com/RayZenGreallyzzz/OE/actions/runs/46897856111/artifacts/15615016681).
- [x] Stage 9: GraphicsResources — явный неизменяемый снимок mesh/material/texture, дедупликация, retained pipeline, Budget, повторные кадры без повторного upload ресурсов. Расширен render_smoke; новый CI не подтверждён.
- [x] Stage 9–10: CI #229 Linux/Windows 1.75/stable, ARM64/APK, native adapters успешны; resident graphics regression и benchmark с совпадающими кадрами пройдены. macOS в очереди.
- [x] Stage 10: graphics_benchmark — 36 анимированных кубов, 11 парных замеров temporary/persistent, 2 прогрева, чередование порядка, точное сравнение RGBA, отдельные prepare/frame/total и логические резервы, CSV artifact. Новый CI ещё не подтверждён; не FPS окна и не измерение VRAM.
- [x] Stage 10 baseline: [CSV #229](https://github.com/RayZenGreallyzzz/OE/actions/runs/46900022505/artifacts/15612104214), temporary/persistent median total 3.692739/1.601358 ms (2.306x), resident 262768 bytes. Software Vulkan, не физический GPU.
- [x] Stage 11: отдельный oe-import, PNG 0.18.1, bounded static PNG->RGBA8, Assets integration, chunk CRC/limits/APNG rejection, шесть тестов, desktop stable и ARM64 check в CI. Новый CI не подтверждён.
- [x] Stage 11: CI #238 Linux/Windows, ARM64/APK и native adapters успешны; 80 core + 6 PNG tests Linux stable, macOS в очереди.
- [x] Stage 12: ограниченный GLB 2.0 geometry importer (selected TRIANGLES primitive, float POSITION/UV, u8/u16/u32 или sequential indices, checked ranges, Budget, Assets). Семь новых тестов, включая GLB+PNG CPU render. CI публикует resolved Cargo.lock для последующей фиксации. Новый код ещё не подтверждён.
- [x] Stage 12: CI #252 80 core + 13 importer tests, Linux/Windows, ARM64/APK, native adapters success; macOS queued. Importer Cargo.lock из artifact 15618577550 сохранён, standalone CI --locked.
- [x] Stage 13: import_scene example генерирует GLB+PNG, импортирует файлы в Assets, ECS extraction, CPU/GPU front quadrant checks, resident rotated frame, budget release. CI публикует исходные файлы и три PPM. Новый код не подтверждён. GPU example разрешает зависимости в своём lockfile отдельно.
- [x] Stage 13: CI #265 native adapters прошёл импорт GLB+PNG и CPU/GPU render; Linux/Windows, ARM64/APK success, macOS queued. [Артефакт сцены](https://github.com/RayZenGreallyzzz/OE/actions/runs/46907929159/artifacts/15618069907) получен и просмотрен; lockfile сверён с CI #252.
- [x] Stage 14: import_opaque_primitive — выбранный mesh/primitive, baseColorFactor, embedded PNG через bufferView, непрозрачный упрощённый материал, rollback новых Assets при обычной ошибке; пять новых тестов. Не PBR, sampler и другие каналы не импортируются. CI ещё не подтверждён.
- [x] Stage 14: CI #274 Linux stable 80 core + 18 importer tests, Windows stable и ARM64/APK успешно; macOS pending.
- [x] Stage 15: reusable FrameTarget (color/depth, Budget, owner/validity), render_to_target без обязательного readback, read_target отдельно. Совместимый render_prepared сохранён. Embedded GLB+PNG scene smoke и отдельный CI artifact, проверки повторного кадра/бюджета. Новый CI не подтверждён.
- [x] Stage 15: CI #283 native adapters passed both separate and embedded GLB+PNG scenes, reusable targets; Linux/Windows and ARM64/APK success, macOS queued. [Embedded scene artifact](https://github.com/RayZenGreallyzzz/OE/actions/runs/46910049635/artifacts/15622445380).
- [x] Stage 16: SurfacePresenter, surface-compatible adapter, fullscreen GPU presentation of FrameTarget, FIFO, format handling, resize/suspend/lost/outdated/timeout/OOM paths; separate oe-desktop winit 0.29.15 demo. CI desktop stable build matrix and Linux Xvfb presentation smoke, one surface format unit test. New code not verified; synchronous demo only, no Android surface.
- [ ] Stage 16: CI #300 native-adapters и Windows desktop failed E0616 (FrameTarget.owner private). Исправлено внутренней видимостью поля в 49c4cd53257f3c0a1e57a63b911813a270dd216e; повторный CI ещё не подтверждён. Зафиксировать desktop lockfile и проверить физический GPU.
- [x] Stage 17: отдельный Android NativeActivity Vulkan adapter, texture cube, SurfacePresenter, Resumed/Suspended lifecycle, focus/resize, 128 MiB logical Budget, logcat. ARM64 API26/target35 отдельный debug APK, CI NDK link/16 KiB ELF/entry symbol/signature validation и lockfile artifact. Новый код не подтверждён, APK ещё не получен.
- [x] Stage 17 build QA: [CI #318](https://github.com/RayZenGreallyzzz/OE/actions/runs/46918787699) android-gpu success; [APK artifact](https://github.com/RayZenGreallyzzz/OE/actions/runs/46918787699/artifacts/15627147339), ARM64, NativeActivity symbol, four LOAD segments aligned 16 KiB, v2/v3 verified. APK 8212930 bytes, SHA-256 cba0eaa9bcfe639db215a554be1cb5f519a9c8dabde49f074a2ef76aa3c49210. ZIP integrity and ELF architecture rechecked after extraction. Windows desktop compile passed after E0616 fix. Linux desktop surface smoke and native adapters still running; macOS queued.
- [x] Stage 16 follow-up: CI #318 native-adapters, Windows desktop compile and Linux Xvfb surface smoke passed (4 presented frames, resize/suspension, llvmpipe); macOS queued. Lockfiles pending.
- [x] Stage 17 physical Android basic QA: user confirmed rotating textured cube, portrait and landscape screenshots. Fast rotation screenshot shows overlapping transition frame; compositor animation vs renderer defect not established. No device model, driver log or measured FPS provided.
- [ ] Stage 17 remaining QA: Home/resume, repeat rotation outside transition, logcat and Budget release; pin android-gpu/desktop lockfiles. No assumption of full lifecycle success.
- [x] Stage 18: core OrbitInput (2 bounded contacts, drag quaternion, pinch distance clamp, idle rotation, cancel/reset), FrameMeter (successful present cadence and mean/max synchronous work), 5 tests. Android v2 touch integration, focus/resize cancellation, logcat telemetry. New CI/device verification pending; no HUD, no asynchronous render scheduling.
- [ ] Confirm Stage 18 gesture tests and Android touch interaction; initial CI lookup returned no registered runs.
- [x] Stage 19: bounded HudText bitmap glyphs (144-byte uniform), GPU surface-only overlay, optional present_with_hud, Android v3 FPS/mean work ms display, desktop smoke exercises overlay, two encoding tests. No new dependencies. CI/device verification pending.
- [x] Stage 18–19 build QA: [CI #337](https://github.com/RayZenGreallyzzz/OE/actions/runs/46923590828), Linux stable 85 core + 18 importer tests, native adapters, Linux Xvfb presentation, Windows desktop build, Android ARM64 GPU APK success, macOS queued. [Interactive HUD APK v3](https://github.com/RayZenGreallyzzz/OE/actions/runs/46923590828/artifacts/15631131567), 8221122 bytes, SHA-256 74bbe32a20f19861578e1ddc66e5d065d2e50b6c4147a20e6876dfd800358c21. Device gesture/HUD test pending.
- [x] Stage 20: validated DirectionalLight, GPU optional ambient+Lambert diffuse with viewer-facing world-space geometric normals, 160-byte draw uniform, unlit compatibility path, Android v4 lighting, two core tests and lit GPU scene regression/artifact. CPU scalar reference only, no CPU raster integration/PBR/shadows. New CI unverified.
- [x] Stage 20 QA extension: GPU smoke checks switching lit/unlit on the same target, preservation after invalid projective model or exhausted uniform budget, and rotated nonuniformly scaled quad against CPU Lambert reference (one-channel-step tolerance). Commit 1d84ca05d7cf93ada33e8d1c98f20ee56cebe13d. Tests not yet executed.
- [ ] Confirm Stage 20: previous and QA-extension heads returned no CI runs; v4 APK and lit/unlit images unavailable. User reported checking v3 Interactive HUD; individual gestures/FPS/logcat not documented. Confirm GPU regression before further graphics changes.
- [x] Stage 21: independent physics foundation, SphereBody + ECS Transform, fixed-step semi-implicit Euler gravity, static horizontal plane, restitution and low-speed bounce suppression, bounded scratch Budget, checked transactional step. Six unit tests and 32-sphere/800-step smoke in CI. No inter-body collisions, mass, friction, angular dynamics or CCD yet. New CI pending.
- [ ] Confirm Stage 21 tests; CI run still absent at inspection.
- [x] Stage 22: SphereBody positive finite mass, optional step_collisions, 1..8 sequential passes, bounded all-pairs checks, f64 intermediate math, restitution/mass-weighted correction, plane constraint, transactional ECS update; six new tests and 16-sphere analytic collision smoke. Legacy floor-only step retained. No spatial broad phase, friction/angular dynamics/CCD/stack convergence guarantee. New CI pending.
- [x] Stage 20 initial build QA: [CI #350](https://github.com/RayZenGreallyzzz/OE/actions/runs/46933069414) all 13 jobs successful including macOS, native adapters lighting smoke, Android GPU APK. [v4 APK artifact](https://github.com/RayZenGreallyzzz/OE/actions/runs/46933069414/artifacts/15636021155) 8225218 bytes SHA-256 40007c62bbd74a8ce3ff52ad16ff3427682c6c0c63bf87082f9c5cea710699a8, ZIP integrity checked. [Unlit/lit frames](https://github.com/RayZenGreallyzzz/OE/actions/runs/46933069414/artifacts/15636935063) decoded 129x97 images. Physical lighting validation pending; subsequent QA extension and physics CI not yet confirmed.
- [x] Stage 23: step_spatial sweep-and-prune using longest AABB extent axis, deterministic tie-break, fresh bounds each pass, separate scan and narrow-phase limits, transactional ECS, Budget scratch, no candidate list. Five tests and 256 sparse sphere smoke expect 1020 scans/0 narrow calls versus 130560 exhaustive checks; not measured timing. Dense worst case quadratic, new contacts may wait for next pass. New CI pending.
- [ ] Confirm Stage 20 QA extension and Stage 21–23; no registered CI at inspection. Physical v4 QA remains pending.
- [x] Stage 24: shared Playground (12 spheres, 13 draws, procedural UV sphere, floor, fixed-step spatial collisions, bounded catch-up, periodic restart), Android v5 default physics mode with orbit/pinch and HUD-tap cube toggle, three core tests, GPU initial/after 200 steps PPM smoke and CI artifact. New CI/APK/device execution not confirmed. No walls, user forces, friction or full rigid-body dynamics.
- [ ] Confirm Stage 20 QA extension and Stage 21–24; no CI run returned for recent heads at inspection; v5 APK/frames not available.
- [x] Stage 25: perspective Ray and analytic sphere intersection, nearest sphere selection with floor occlusion, validated J/m impulse, bounded demo kick, single-contact TapTracker, Android v6 tap-to-kick using last presented camera, five tests. No new dependencies. New CI/device verification pending.
- [x] Stage 21–24 QA: [CI #380](https://github.com/RayZenGreallyzzz/OE/actions/runs/46942852373) all 13 jobs successful. Linux stable 107 core + 18 importer tests, physics smoke 32 spheres/800 steps/20739 floor contacts, collision 16 spheres/240 checks, sparse 256 spheres/1020 scans/0 narrow calls. GPU physics scene 12 spheres/200 steps/529 floor contacts/102 sphere contact visits. [APK v5](https://github.com/RayZenGreallyzzz/OE/actions/runs/46942852373/artifacts/15638184166), extracted 8315330 bytes SHA-256 983d36b9db08ac250bb73615cd67064b9a400dd523f377b8961ff7c5a78af098, archive/APK ZIP integrity verified, ARM64 library path. [Frames](https://github.com/RayZenGreallyzzz/OE/actions/runs/46942852373/artifacts/15639798669) decoded at 320x240. Physical v5 test pending; Stage 25 not yet verified.
- [x] Stage 26: bounded digital Actions mapping device-scoped controls to action IDs, many-to-many bindings, held/pressed/released edges, release_device/all, Budget, four core tests; Desktop Space/P pause and R reset, repeat/focus handling. No analog/controller/agent authorization integration yet. New CI pending.
- [x] Stage 25–26 build QA: [CI #394](https://github.com/RayZenGreallyzzz/OE/actions/runs/46950430894), 11 successful jobs, two macOS core jobs queued; Linux stable 116 core + 18 importer tests, Android GPU/native adapters/desktop builds passed. [APK v6](https://github.com/RayZenGreallyzzz/OE/actions/runs/46950430894/artifacts/15643780885), 8323522 bytes SHA-256 9f07ff4dde79bbb6f9b19b359b7cf85ec87910cfafc73d610b857cc7b7c6d0bf; archive/APK integrity and ELF AArch64 verified; CI v2/v3 signatures verified. Physical v6 pending.
- [x] Stage 27: bounded host-polled TaskRuntime over ResourceController, monotonic local IDs, priority/deadline/cancel, scan and delivery caps, retained output Budget, no join on group drop, six unit tests and eight-job generational ECS completion smoke. New CI pending. No async GPU or Future executor; controller shutdown still blocking.
- [x] Stage 27 QA: CI #407 (46955393052), Linux stable 122 core + 18 importer tests; six task runtime tests passed, smoke 8 completions/7 applied/1 stale rejected/27 host polls, budget released. Ten jobs successful, three macOS jobs queued at inspection.
- [x] Stage 28 code: opt-in ContactConfig (uniform Coulomb friction 0..1, optional four arena walls), step_spatial_contacts, ContactReport with wall-body visits; normal-impulse-limited tangent correction, mass-weighted pair friction, static contact constraints after each solver pass. Existing APIs keep zero friction/no walls. Five added unit tests (floor friction/no reversal, pair momentum/energy, arena corner bounce, invalid settings/oversized sphere rollback, limit rollback), 16-body/500-step contact arena smoke wired into core CI. New CI pending. Discrete translational model only; no angular inertia/rolling/static-vs-kinetic distinction, ceiling, CCD or stacking guarantee. Playground remains on prior API; Stage 28 not yet connected to Studio controls.
- [x] Stage 28 core QA: CI #563 all 17 jobs successful; all five tests and 16-body/500-step arena smoke passed. Playground and Studio contact controls added in V9; integration CI/device QA pending.
- [x] V9 integration CI #573: all 17 jobs successful.
- [ ] Physical V9 launch and permanent signing upgrade test.
- [x] Stage 29.1 code: bounded local transform animation clips and player; seven unit tests and 64-entity smoke wired into core CI.
- [ ] Stage 29.1 QA, separate animation preview and interactive Studio timeline; skeletal animation/clip import follow.
- [ ] Remaining macOS checks for current head and physical v6 interactions remain open.

Версия 0.5 не считается завершённой до проверки на физическом Android (macOS stable уже успешно проверен в CI #152); версия пакета пока 0.4.0. Не сливать в main.

## 7. OE Studio Foundation и Universal Format Support (требование от 2026-12-02)

OE Studio — отдельная модульная оболочка над Rust Core для Game, Assistant и Hybrid проектов. Начать с диагностического viewport, project browser, иерархии, инспектора, Play/Pause/Stop и консоли. UI и кодеки не должны становиться обязательными зависимостями headless runtime. Существующий Android-редактор сохраняется; технология UI и совместимые версии зависимостей выбираются отдельно.

Цель Universal Format Support — максимально широкий охват открытых и распространённых форматов игр и AI через расширяемые адаптеры. Не обещать поддержку буквально всех существующих, закрытых, зашифрованных или будущих форматов. Учитывать лицензии, спецификации, доступность кодеков и целевую платформу. Ниже целевой список, не реализованный набор.

| Категория | Целевые форматы / экосистемы |
|---|---|
| 3D, сцены, анимация | GLB/glTF, OBJ, FBX, STL, PLY, DAE, USD/USDZ, BVH; Blender через экспорт/адаптер |
| Изображения | PNG, JPEG, WebP, AVIF, BMP, TIFF, GIF, TGA, HDR, EXR, SVG |
| GPU-текстуры | DDS, KTX/KTX2, Basis Universal; выбор подходящего формата сжатия по устройству |
| Звук, видео | WAV, MP3, OGG/Vorbis, Opus, FLAC, AAC; MP4, WebM, MKV, MOV (контейнер и кодеки проверяются отдельно) |
| Шрифты, карты, ландшафты | TTF/OTF/WOFF/WOFF2, TMX/TSX, GeoTIFF, RAW heightmaps |
| AI-модели и веса | GGUF, SafeTensors, ONNX, TFLite; PyTorch/TensorFlow через безопасные адаптеры/конвертацию; LoRA/QLoRA как методы адаптации, не самостоятельные универсальные форматы |
| Токенизаторы и датасеты | tokenizer.json, SentencePiece, JSONL, CSV, Parquet, Arrow |
| Документы, знания, конфигурации | TXT, Markdown, HTML, XML, JSON, YAML, TOML, PDF, DOCX, XLSX, PPTX, ODT, EPUB |
| Память и хранилища | SQLite, JSON, версионированные векторные индексы |
| Архивы | ZIP, TAR, GZIP, 7Z |

Архитектурные требования:
- FormatRegistry с явными идентификаторами форматов/версий и возможностями: detect, inspect, import, export, convert, stream, execute. Возможности декодера, контейнера, архитектуры модели и устройства не смешивать. Распознавание по содержимому и метаданным, расширение только подсказка.
- Независимые адаптеры/feature flags; оригинальный файл и метаданные сохраняются по политике проекта; нормализация в типизированные внутренние ресурсы OE с StableId, зависимостями и версионированным OERF. Не конвертировать все данные в один непрозрачный формат и не обещать lossless round-trip для несовместимых схем.
- Фоновые задачи через TaskRuntime/ResourceController, лимиты размера/сложности/распаковки, отмена, прогресс, безопасная обработка ошибок, отсутствие длительного блокирования UI; учитывать рабочую память и резидентные результаты. Для крупных моделей/миров — частичная загрузка, потоковый доступ и кэш по мере реализации.
- Недоверенные данные не исполняются автоматически. В частности, pickle/PyTorch .pt/.pth и скрипты требуют отдельного безопасного маршрута; не загружать произвольный код при импорте модели. Проверки архивов (traversal, expansion), внешних ссылок, повреждённых файлов и разрешений сети/файлов; изоляция сложных декодеров по возможности.
- Матрица совместимости по версии формата, конкретным возможностям, платформе и тестовым образцам. Для AI отдельно проверять архитектуру, операторы, квантование, токенизатор, требования памяти и inference backend. Для игровых ресурсов отдельно проверять материалы, skinning, animation, координаты, единицы, цветовые пространства и корректность экспорта.

Порядок работ (параллельное направление, не замена Stage 28+):
- [x] UI-01/UI-02 foundation: separate oe-studio Rust adapter, eframe 0.27.2/wgpu, angular INFERNO theme, approved concept identified by SHA-256 in [Studio README](adapters/studio/README.md). Native desktop panels, workspace switching, live bounded CPU physics preview, selection/read-only inspector, play/pause/stop, honest logical budget telemetry, two UI state tests; Linux/Windows/macOS CI check and Linux smoke configured. New CI pending. Exact dragon/logo artwork, decorative frame, asset thumbnails, localized text and pixel-level visual comparison pending.
- [x] UI-02.1: CI #420 Windows x64 release artifact 15647893520 verified ZIP and PE architecture; Linux compile/2 state tests passed but launch failed missing libxkbcommon-x11.so, macOS queued. Embedded approved dragon/wordmark JPEG crop (Git blob matches local rendition), retained texture, reference-aligned panel order and angular viewport border; fixed X11 dependencies, added actual-window screenshot smoke and asset checksum verification. New build/visual QA pending. Full-resolution decorations, locale and real GPU viewport not complete.
- [ ] UI-03/UI-04: inspect actual screenshot against approved concept, improve artwork fidelity/layout/localization, movable/dockable panels, GPU viewport integration without readback, asynchronous scheduling, Android/tablet adaptive layout.
- [ ] UI-05+: project browser, editable inspector, resource registry, real monitoring, assistant backend and permissions.
- [ ] Universal Format Registry: интерфейсы, capability matrix, подключение текущих ограниченных GLB/PNG декодеров, тесты отказа и лимитов.
- [ ] Game asset packs: glTF расширения, OBJ, основные растровые форматы, аудио и анимация по мере готовности подсистем; GPU textures и более сложные адаптеры позже.
- [ ] AI asset packs: безопасные метаданные/веса SafeTensors и GGUF, tokenizer/data, документы, затем ONNX и модельные backends; чтение не равно выполнению модели.
- [ ] Export/convert, streaming, migration, cross-platform fixtures, malformed-input tests и диагностика неподдерживаемых возможностей.

Текущий подтверждённый импорт ограничен PNG и выбранными непрозрачными GLB-примитивами. Остальной перечень — план. Не считать универсальную совместимость достигнутой до тестов конкретного адаптера.

## 8. Дисциплина разработки

Каждое изменение: небольшие коммиты, тесты, документация ограничений; main остаётся стабильной. Новые зависимости фиксируются и проверяются. Непроверенные предположения отмечаются как таковые. Для GPU smoke на software Vulkan не заявлять аппаратное ускорение.

Обновлять этот документ при изменении архитектуры или завершении этапа. Техническое состояние сверять с кодом, CI и тестами устройств, а не с историей чата.

## 9. Платформенный комплект OE Studio — Android-first

Требование пользователя: рабочая среда должна быть доступна непосредственно на мобильном устройстве без обязательного ПК. Общие проекты, ресурсы, Rust Core и INFERNO design system; платформенные хосты и компоновки отдельные. Не обещать один бинарник для всех ОС или равную производительность/полную функциональность на любом железе.

| Платформа | Целевой пакет | Состояние |
|---|---|---|
| Android phone/tablet ARM64 | APK, API 26+, Vulkan для первого прототипа | UI-02.2 код/CI, сборка не подтверждена |
| Windows x64 | EXE/ZIP | UI-02.1 build CI #436 success |
| Linux x64 | native executable/ZIP | UI-02.1 build/live Xvfb CI #436 success |
| macOS Intel/Apple Silicon | подписанный app bundle по мере готовности | проверка сборки macOS в очереди |
| iPhone/iPad | отдельный iOS host, Metal, подпись/distribution | исследование, не реализовано |
| Web / Chromebook | WebAssembly/WebGPU, совместимый облегчённый профиль | исследование, не реализовано |
| Windows/Linux ARM64, другие Android ABI | отдельные сборки по потребности | запланировано, не проверено |

UI-02.2: общее приложение в studio/src/lib.rs, thin desktop entry и Android NativeActivity entry, отдельный пакет game.oe.studio, manifest/API26, aapt2/NDK ARM64/16KiB/signature CI. Compact layout при ширине <1100 logical points, touch pages Scene/Objects/Inspect/Assets/AI, крупные нижние кнопки; широкий layout сохраняется. CI #446 (46973118310) queued at inspection. Android lifecycle, system insets, touch, low-memory behavior, installation and orientation need physical QA. GPU UI, preview still bounded CPU raster; no native file picker/project saving, full format registry, iOS or web implementation yet. Android-first next: successful APK, physical launch/resize/resume, landscape/portrait screenshot comparisons, safe mobile file import/export and project persistence. Maintain independent game/AI/headless runtime and existing editor.

UI-02.1 QA: CI #436 (46966329123) Linux/Windows Studio success, macOS queued. Linux brand checksum and 3 tests passed; actual Xvfb screenshot 1536x864, 30538 colors, 13 live draws. Screenshot artifact 15652313757 downloaded, ZIP integrity and PNG verified. Actual screenshot demonstrates basic INFERNO composition but differs substantially from approved concept: low-resolution wordmark, missing detailed icons and ornament, sparse assets/inspector, unlit CPU scene and English-only UI. Do not claim visual parity.

### UI-02.3: Android compatibility correction and responsive QA

CI #446/#449: Android Studio cross-build failed E0560 because eframe 0.27.2 NativeOptions has no android_app field; Windows/Linux Studio passed. Verified upstream eframe 0.27.2 epi.rs/native/run.rs and wgpu lifecycle code. NativeActivity now supplies AndroidApp through event_loop_builder FnOnce and winit EventLoopBuilderExtAndroid::with_android_app (commit a048b4357456a579455fbd98ef552fef5c909127). No dependency upgrade. Cross-build, signing and device launch remain unconfirmed.
Compact layout triggers at width <1100 or height <560 logical points, enlarged playback controls, reduced compact header/status, wrapped viewport labels. Added breakpoint test and real desktop Xvfb screenshot runs for wide, portrait 390x844 and landscape 844x390; compact screenshots are desktop simulations, not Android device proof. New CI pending. Keep Android APK delivery and on-device QA ahead of additional editor functionality. No changes to main/editor/core.

## UI-02.4 — ECO / A523 tablet reference

First Android Studio APK verified in CI #451 (46978306141), artifact
15660235160. game.oe.studio versionCode 1, 0.1-inferno-preview, ARM64,
API26+, target35, Vulkan required. ZIP archive and APK integrity checked,
ELF AArch64 verified, CI signatures v2/v3 true. Extracted 12681661 bytes,
SHA-256 b883dad73e1947a47c531aa4b6c178ed934184caa12f105bb427237efa84a5a0.
Linux/Windows Studio passed, macOS queued. On-device launch pending.

User-confirmed reference device: 12-inch Android 15 tablet, Allwinner
A523, 4 GB RAM, 128 GB storage. Exact GPU driver, display resolution,
available RAM and thermal limits not measured. Use ECO by default on Android,
Balanced on desktop; Settings permits switching. ECO diagnostic CPU viewport
256x144, 80 ms update interval (nominal 12.5 updates/s); Balanced 384x216,
50 ms (nominal 20 updates/s). Same 16:9 camera/picking coordinates, native
UI resolution and brand assets. ECO reduces preview pixel count by 55.6%;
not a measured speedup or UI FPS cap. Profile change replaces Frame and
texture, resets fixed-step accumulator. Logical preview Budget remains 8 MiB,
not total process RAM. No claim of 128 MiB total limit, real thermal control,
GPU viewport or worker pool integration yet.

Preview simulation/render and periodic repaint stop while the diagnostic
viewport is hidden, a non-scene workspace is selected, or focus is lost.
Reentry resets time; gaps >250 ms discard accumulated elapsed time. Playback
state is retained. This is diagnostic behavior, not general game scheduling.
Tablet layout at >=800x560 logical points in landscape (wide at >=1100x700),
no redundant navigation sidebar, narrower hierarchy/inspector and shorter
bottom dock; compact pages for phones and smaller portrait screens. User
controls remain available; pixel density matters more than screen diagonal.
Xvfb tablet 960x600 ECO smoke added alongside wide/portrait/landscape,
plus profile/layout/visibility test. Android APK versionCode 2
0.1-inferno-eco. New CI and physical A523 testing pending. No visual parity
with approved concept yet. Next: device launch/rotation/focus feedback,
measured CPU/RAM/frame times, better tablet artwork/layout, then GPU viewport
and file/project workflow. Core/old editor/main untouched.

## UI-02.5 — English / Русский localization

User requested explicit English/Russian selection on all Studio hosts.
Settings / Настройки → Language / Язык → English or Русский. English is
fallback on first launch. Changes apply on repaint without restarting,
changing the scene, selection, playback or performance profile.
Offline locale catalog, no new dependencies; covers existing workspace
names, menus, controls, hierarchy, inspector, resource dock, status,
compact navigation and visible module placeholders. Original brand,
English subtitle in top workspace tabs (reference design), asset/object
names, raw diagnostic logs and technical identifiers remain unchanged.
Persist en/ru in app-private internal storage on Android and user config
folder on desktop, with bounded read, fallback and temp-file replacement.
No language setting is stored during smoke runs. Added preference roundtrip,
translation and Cyrillic glyph coverage tests, Russian tablet/phone captures.
Android versionCode 3, 0.1-inferno-eco-i18n. CI/device verification pending;
no claim of complete visual fidelity or translated future modules.

Physical QA: user provided a screenshot of first INFERNO APK running on
A523 Android 15 tablet (1280x800 screenshot, Profiler placeholder workspace,
selected Sphere_03 inspector, bottom dock). This confirms app launch and
basic UI display, not sustained FPS, thermal performance, lifecycle or
ECO v2/v3. User also supplied approved concept for comparison; visual
fidelity remains a priority. Core/main and old editor unchanged.

## UI-02.6 — INFERNO Visual Overhaul, pass 1

Compared approved Russian INFERNO concept and user's 1280x800 real
A523 capture. Actual UI was too flat, missing pictograms and metal-like
angular trim. Added shared vector icon painter, darkened panel tokens,
angular two-line workspace tabs with persistent orange Game / violet AI /
amber Hybrid accents, double borders, corner header trim, decorative
accent stripes, custom play/pause/stop controls and selected scene rows.
Existing resource entries now have selectable cards with symbolic vector
pictograms and real asset labels, NOT fabricated thumbnails or imports.
Both EN/RU use the same UI components, labels clipped/tooltip available.
No blur pass or animated glow; no added image/font dependency. This is a
visual foundation pass, not full reference fidelity. Original brand still
uses 390x41 JPEG. Detailed original ornaments, actual mesh thumbnails,
assistant avatar, full asset tree and PBR scenery remain pending. Custom
controls use pointer interactions; keyboard/accessibility work remains.
Android versionCode 4 (0.1-inferno-visual); new CI unconfirmed. Last checked
#487 bilingual and #473 ECO queued. #461 Android responsive v1 and desktop
Linux/Windows succeeded. Do not present v1 as the latest visual build.
Main, existing editor and core untouched. Next verify screenshot and APK
of the newest changes on A523 before further fidelity work.

## UI-02.7 — resident asset thumbnails and verified localization

CI #487 (46982174817): Android ARM64 APK v3 0.1-inferno-eco-i18n,
artifact 15664185859, v2/v3 signatures passed, Windows/Linux builds passed,
8 Studio tests and 6 live Xvfb layout/language captures passed, macOS queued.
Downloaded APK: 12726717 bytes, SHA-256
c77fcbbbfdc23d463ff27ceadbbb8f680912b297b2ae84ba9cea24fdfe6e6a36.
Outer ZIP and APK CRC verified, ELF AArch64 verified locally. Screenshot
artifact 15663613135: all six PNGs decoded, Russian tablet 960x600 inspected.
User device v3 not yet verified. Debug signing keys are ephemeral; upgrades
may require uninstall (deletes private app data). No release key committed.

Visual pass 2: cache real sphere and floor mesh CPU reference thumbnails
(96x64, unlit) and 4 actual material color swatches once during startup,
using existing resident asset store and one 49,152-byte budgeted scratch
frame. Three RGBA images total 73,728 bytes before UI/driver overhead;
UI texture allocations are not charged to core Budget. No per-frame
thumbnail work. Fall back to pictograms on raster failure; smoke requires
all thumbnails. Test checks dimensions, distinct/nonempty output, actual
palette and scratch budget release. Existing asset cards use these images.
Center live viewport inside available space, preserve picking mapping;
add diagonal metallic inspector trim and violet brain pictogram for AI
placeholder. No fake assistant backend, no canyon scene, no high-resolution
brand replacement yet. APK versionCode 5 0.1-inferno-assets. New CI pending;
visual pass 1 v4 still awaiting result at last inspection. Core/main/editor
unchanged. Next: verify v5 and refine reference artwork after actual capture.

## UI-02.8 — Original-dragon launcher icon and measured preview profiler

The user explicitly requires keeping the approved dragon art unchanged.
The original 1672x941 concept remains the visual target. Extracted the
exact original dragon header crop x=[0,165), y=[0,80) as lossless PNG
(pixel equality verified), SHA-256
6637efa60fc2138ffb7902c5864bde6bda9ec651131c9068309d710958fa2413.
The OE mark crop is x=[165,291), y=[8,70). Composed a separate 512x512
launcher master by proportionally resizing these original crops onto a
dark square, no generative redraw, no changes to source artwork. Master
PNG and original crops delivered separately as a brand asset ZIP.
The repository contains a 192x192 JPEG launcher derivative (5436 bytes),
base64 text asset, Git blob verified against local original derivative:
f6d58e7876ddebffeca0371e2114d4313bb4b5ca, SHA-256
c3e5fed7261bd2ae541fa359dd4bbd2d5e3053561f170fe778e28d71f3491953.
This is a resized/compressed derivative, not a lossless master. Packaging
decodes and checks SHA-256, compiles drawable-nodpi through aapt2, sets
application icon and roundIcon in manifest, checks APK resource presence
and badging. Legacy launcher icon, adaptive masking on actual device
still to be checked. Header art unchanged in this pass. VersionCode 6,
0.1-inferno-brand. V6 build and device QA pending.

PreviewMetrics stores last 64 successful diagnostic preview CPU update
times in a fixed ring (no dynamic history allocations); mean, max, total
updates, sparkline and core logical budget progress in real Profiler
workspace, localized English/Russian. Includes physics/raster/CPU texture
preparation, not GPU completion, display FPS, process RAM or OS CPU/GPU
utilization. History reset when profile changes, preserved when leaving
viewport. No polling or additional simulation when hidden. Unit test for
ring wrap and order, smoke assertion for measured samples. CI pending.
No fabricated system telemetry; core/main/editor unaffected.

QA: CI #501 V4 Android, Linux, Windows succeeded; macOS queued.
CI #511 V5 Android succeeded (15666365613), signed v2/v3, ARM64,
versionCode 5 0.1-inferno-assets. Downloaded outer ZIP and APK CRC passed,
ELF AArch64 verified. APK 12755389 bytes, SHA-256
d1fde4fbfd1a5cb4acdc24c69ff4f400996fd421b621af3517f44768381d42e0.
V5 desktop and device QA pending at inspection; this APK predates the
launcher icon and profiler. Next check V6 build, launcher masking and
screenshots on A523; improve original header art quality and complete
reference ornament/layout. Never claim complete reference parity yet.

## UI-02.9 — tablet fit and actual profiler QA

CI #511 V5 Linux/Windows/Android success (macOS queued); Linux 9 Studio
tests, all six responsive EN/RU Xvfb captures passed. Inspected the genuine
960x600 Russian tablet capture from artifact 15665018098: icon-first
visual pass and resident thumbnails visible, but bottom card labels are
clipped at default dock height and workspace tabs require scrolling.
V7 changes: fit ten workspace tabs to available logical width where
possible (86-point minimum, scroll fallback, stacked pictogram/label
when narrower than 125 points). Compact resource cards 64 points high,
tablet dock 136-point default, skip redundant asset title on Tablet,
share actual resident preview cards with compact Assets page. Header
uses the existing approved brand texture at a smaller maximum displayed
size to reduce magnification; no redraw, no new original high-resolution
header texture incorporated yet. Exact original dragon artwork remains
unchanged. Existing 192px launcher derivative from V6 retained.
Added --smoke-profiler mode (1280x800, ECO, Russian capture via CI):
render scene for a second, switch to Profiler and assert measured history,
retain previous smoke checks; seven capture modes total. APK versionCode
7, 0.1-inferno-tablet. V6 CI #528 still queued at last inspection; V7
new code/CI not confirmed. Physical tablet feedback remains necessary.
Core/main/editor untouched. No claim of exact reference visual parity.

## UI-02.10 — verified V7 and metallic interface pass

CI #528 V6 and #542 V7 Studio Android, Linux, Windows and macOS check
all successful. V7 Linux 10 tests, seven real Xvfb captures including
1280x800 Russian profiler. Verified actual screenshot composition.
V7 APK artifact 15667518897, extracted 12,780,049 bytes, SHA-256
9d0b9d8a7a465e7dcf1294cc79d6c37cbd2a8018cee063070823a7a705c0a1cd.
Outer ZIP and APK CRC valid, native ELF AArch64 checked. CI APK
v2/v3 signatures, API 35 build, icon resource 192x192 JPEG verified
against original derivative SHA-256. Seven PNGs decoded from
15669261198. All files actual CI output, not generated concepts.
Physical V7 launch/performance still unconfirmed.

V8 adds static two-triangle metal gradients to tabs and headers,
angular icon-bearing scrollable dock tabs, collapsible inspector
sections, compact XYZ value chips, actual selected mesh thumbnail
and triangle count, actual material ID and RGBA swatch, physical
properties. Values are read-only. Narrow inspector stacks XYZ fields.
Playback label reports suspended preview when hidden/unfocused.
Smoke selects real Sphere_03 to exercise inspector display.
English/Russian new labels. Android versionCode 8, 0.1-inferno-metal.
No new shader/blur pass, same ECO preview profile. New CI pending.
No higher-resolution header integrated yet: original lossless source
preserved separately, existing header and launcher assets unchanged.
Need actual V8 screenshots/device validation before claiming visual
improvement or performance. Main and core untouched.

## UI-02.10 QA — V8 confirmed on CI

CI #554 (47071839743), head c9328eb9e5eff341a83e29ede99d9450a87414b2: 13 of 17 jobs successful, four macOS jobs queued. Studio Linux 10 tests and seven live layout captures successful; Windows and Android succeeded. V8 APK artifact 15703127663, 12833297 bytes, SHA-256 7a559953272a9a6378f85ba81dab00627ddcc2c78fb9874bcaa7946a427ee103. ZIP/APK CRC and AArch64 ELF checked locally. CI signature v2/v3 true, launcher icon checksum matches previous derivative. All seven PNGs from artifact 15702288037 decoded. Physical V8 validation pending. Return to Stage 28 core roadmap in parallel with Studio visual fidelity work. Original dragon and existing editor preserved; main untouched.

## Stage 28 QA and UI-02.11 — interactive contact physics

CI #563 (47075936833), head 7f7e2bbb78a59c2cf707c694cea7595d0d8b2821:
all 17 Rust jobs completed successfully, including macOS, Windows, Linux,
Android core/GPU/Studio and native adapters. Five new contact tests passed.
Linux stable core suite 127 tests (100+6+1+6+5+7+1+1) and 18 importer
tests. Arena smoke: 16 spheres, 500 steps, 5877 floor body visits,
1326 wall body visits, 14032 sphere contact visits; scratch budget released
each step. Counts are visits, not unique contacts over the whole run.

Playground now exposes validated opt-in contact settings and a fixed
6x6 logical arena, plus a capped impulse for a selected dynamic sphere.
Legacy Playground defaults remain frictionless/no walls for existing hosts.
Studio enables friction 0.35 and arena by default for its diagnostic scene.
Physics menu in both languages exposes friction 0..1, arena checkbox,
selected sphere impulse and last simulation batch contact counts.
Walls are logical constraints, not rendered wall meshes. Settings apply
on next step and are retained through demo reset, not across app restarts.
No new graphics assets or dependencies; existing ECO resolution/cadence,
original dragon and existing editor retained. New playground regression
checks validation, kick selection, wall hit, bounds, budget and reset;
Studio smoke exercises selected impulse and checks contact defaults.
Android versionCode 9 (0.1-inferno-physics). New integration CI and physical
device QA pending; Stage 29 animation remains next core milestone.


## Stage 29.1 — bounded transform animation foundation

Added core animation module: immutable budgeted Clip with 2..65536 strictly
increasing time keys starting at zero; validated finite local translation
and scale (signed/zero scale accepted), unit quaternion rotations; Step or
Linear interpolation per clip, f64 translation/scale interpolation and
shortest-arc spherical rotation (near-parallel nlerp). Binary-search
sampling, no sampling allocation; key storage charged to logical Budget.
Borrowed Player has independent cursor, Once/Loop, play/pause/stop/seek,
integer nanosecond wrap/clamp even for huge elapsed time. ECS application
checks live Transform before advancing; stale/missing target leaves
cursor/world unchanged. Host owns time and writer ordering (do not
animate dynamic physics-owned transforms without an explicit policy).
Seven unit tests for endpoints, interpolation, antipodal quaternion,
validation, budget release, large finite values, playback boundaries,
stale entities. New animation_smoke uses one clip, 64 independent
players, 300 fixed 10ms updates (19200 poses), ECS draw extraction and
logical clip budget release; wired into existing core CI.
No dependencies added. New CI pending; no local Rust toolchain available.
Stage 29.1 is local object animation, not skeletal animation, skinning,
blend trees, animation events, import/export or Studio timeline yet.
Next verify CI, then integrate a dedicated non-physics animation preview
and timeline with scrubbing, followed by skeletal/clip import.
V9 CI #573 (47081147297) queued at inspection; no V9 APK claim.
Core main and existing editor untouched; INFERNO brand unchanged.

## Release signing and workspace completion gate (user request 2026-12-03)

V9 integration CI #573 (47081147297) all 17 jobs succeeded. Stage 29.1 CI
#580 (47081931647): at inspection 13 jobs succeeded, four macOS jobs not
complete; all seven animation tests and 64-entity/300-step/19200-pose smoke
passed on Linux stable. V8 and V9 APKs have the same game.oe.studio package
but distinct debug certificate fingerprints. Neither debug signature can
be replaced in place by an unrelated key. Existing debug installs require
one-time removal (private app data lost) before installing permanent-key
release. Keep game.oe.studio and monotonically increasing versionCode.

Created and validated a password-encrypted RSA3072 PKCS12 signing key,
alias oe-studio, certificate valid until 2066-12-03. Public SHA256 pin:
d514e4735518c938244319e6a41897767439a6e1f0c1458f387fcfec21d95a28.
Private keystore and password provided separately to the project owner,
NOT committed. Owner must configure repository Actions secrets
OE_STUDIO_KEYSTORE_B64 (base64 of PKCS12 bytes) and OE_STUDIO_KEY_PASSWORD.
GitHub integration cannot create secrets. On trusted branch pushes/manual
runs, CI signs release using secrets, verifies single signer and pin,
uploads only APK, cleans temporary key. Without both secrets, only
explicitly named debug-smoke artifact is available; partial secret setup
fails. Never deliver debug-smoke artifact as an upgrade. New signing CI
and actual two-version Android update test pending. Key backup and password
must remain private and recoverable; no secrets in logs/artifacts/git.
For production distribution reassess owner-controlled signing custody.

User notes many incomplete tabs. Stop adding placeholder workspaces;
complete existing tabs in vertical slices through real core APIs, with
EN/RU, touch/desktop layout and CI/device checks. Keep approved INFERNO
artwork, original dragon, ECO, main and existing editor unchanged.

| Workspace | Current actual function | Next acceptance gate |
|---|---|---|
| Game | Bounded CPU physics scene, read-only inspector; V11 demo slots implemented, CI pending | General project model, editable scene and external resource persistence |
| Hybrid | Same physics preview, no combined AI runtime | Real game/agent integration with explicit permissions |
| Profiler | CPU preview times and logical budget | Measured process/GPU telemetry where supported |
| Assets | V14 CI verified; V15 scene references and GLB insertion committed, CI pending | Verify V15 and physical SAF, project portability and background scene loading |
| Animation / Timeline | V10 timeline and V11 local persistence committed; CI pending | Verify signed upgrade, arbitrary key editing and general project integration |
| Materials | Inspector swatch only; workspace placeholder | Edit real material, preview and save |
| Audio | Workspace placeholder | Stage 30 playback/mixer and asset integration |
| AI | Placeholder; backend not connected | Safe model registry, real local backend, permissions/tools |
| Code | Placeholder | Project text editing, validation and explicit execution policy |
| Nodes | Placeholder | Typed graph, validation and bounded execution |

Priority: verify permanent signing and upgrade; Stage 29.2 Animation/Timeline,
then project/assets/inspector/material workflow, Stage 30 audio, Stage 31
navigation, and AI/code/nodes/hybrid integration as dependencies permit.
Core and editor work proceed in dependency order; do not mark placeholder
tabs complete merely because they display a panel.

## Stage 29.2 — INFERNO V10 animation workspace

Owner reports installing the permanently signed V9 APK. Treat this as
installation feedback, not a measured upgrade test. Preserve package
game.oe.studio, versionCode 10, pinned signing certificate and private
key custody. No debug APK is an upgrade. V10 must be built and signed
with the same key before device upgrade verification.

Reused the existing dedicated timeline module rather than duplicating it.
Integrated the Animation workspace with its own core Clip/Player cursor,
Play/Pause/Stop transport, looping and scrubbing. Five fixed-time demo
keys are selectable and editable in translation XYZ, scale XYZ and
rotation Z; linear/step interpolation selectable. Rebuilding a clip is
transactional and budgeted; failed edits retain the previous clip.
Animation preview reuses the CPU raster buffer and existing mesh assets
but has a separate texture, and never modifies physics transforms.
Physics simulation is suspended in the animation workspace. Full central
workspace with scroll on phones/tablets; the bottom Timeline dock opens
it. Both languages, existing dragon, ECO profile and original editor
retained. No new placeholder tab. New test checks key edits, budget
rollback and release, existing timeline test checks playback boundaries.
Added Russian 1280x800 animation smoke capture and asserted real renders.
V10 0.1-inferno-animation source committed; CI/device QA not yet confirmed.
Fixed-time demo keys only; no arbitrary key insertion/deletion, project
persistence, skeletal animation or imported clips. Next: verify CI and
signed update over V9, then project save/load and assets as planned.

## Stage 29.3 / UI-02.12 — V11 local project persistence foundation

V10 CI #602 (47096013904) not yet complete: at inspection Android core
and Windows Rust 1.75 tests passed; Studio Android and Linux UI still
queued. Permanent V9 installation reported by owner. No debug APK
distributed as an upgrade; key file available in current local session,
not in repository. V10/V11 signed upgrade still needs actual build/device QA.

Added DemoSnapshot in core playground: stable ordered positions and
velocities of 12 demo spheres, friction and arena flag, finite/range
validation and reconstruction of a fresh scene. No serialized ECS handles.
V11 Studio uses three local slots (project-1.oep through project-3.oep)
in projects/ under app-private data on Android and user config on desktop.
Versioned OEPROJ01 fixed 447-byte little-endian format, exact-size read,
strict boolean/float bounds, FNV-1a corruption checksum (not authentication).
Saves use a process-specific exclusive temp file, sync and rename;
failed validation/write does not intentionally replace existing slot.
A crash may leave an unused temporary file. No general project archive,
arbitrary scene graph, external asset path, user scripts or format migration.
Load constructs both validated scene and budgeted animation clip before
swapping either; clears selection and pauses simulation, returns to Game.
Saves current sphere positions/velocities, contact settings, five fixed
animation key poses (XYZ position/scale, Z rotation), interpolation and
looping. Does not save simulation clock, playback cursor, imported assets
or project UI state. New demo, save, load with confirmation; EN/RU labels
and status. No automatic save or external file picker. Three slots are
private to installation; uninstall deletes them. UI still needs device QA.
Added five tests covering core scene restoration, key reconstruction,
codec corruption/truncation, slot replacement/failure and integrated
real scene + animation file roundtrip. Android versionCode 11,
0.1-inferno-projects, same package and certificate policy. No new
dependencies or placeholder workspaces. New CI pending. Next verify
V10/V11 and permanent-key update; then general project/resource model,
import/export via platform file picker, Assets and editable inspector.

## UI-02.13 — V12 batch resource import, Android multi-select

V10 CI #602 (47096013904) all 17 jobs succeeded; V11 CI #620
(47098068153) 16 successful, macOS Rust 1.75 cancelled, no failed jobs.
V11 Linux Studio 16 tests and eight real layout captures (including
animation) passed; Android and Windows succeeded. V11 debug smoke artifact
15716266320 downloaded and re-signed locally with the owner's permanent
key, pin d514e4735518c938244319e6a41897767439a6e1f0c1458f387fcfec21d95a28.
V11 release APK 13046090 bytes, SHA-256
0668f7a0bec7cdcf6347bed87f332c67b9aaf0c73382819f9f1fc6b5891ce4e6.
Local APK v2/v3 cryptographic verification, same certificate, ZIP CRC,
AArch64 and 16KiB native library alignment, unchanged non-signature
payload and original icon verified. Official apksigner not available in
local environment; Android in-place update over V9 still unconfirmed.
CI signing secrets remain unconfigured; never distribute debug as update.

V12 adds a content-based PNG/GLB registry in optional oe-import adapter;
actual bounded decoding with a single worker, a 64-record session queue
(includes successful and failed entries), per-file result, cancellation
of waiting files, clear resident assets, PNG preview and GLB vertex/index
geometry retained with triangle count. Desktop batch paths and dropped
files. Android NativeActivity subclass offers ACTION_OPEN_DOCUMENT with
EXTRA_ALLOW_MULTIPLE via JNI, user-authorized content URIs only, background
copy to app-private staging then atomic ready-batch directory. No broad
storage permission. Cap 64 selected files, 4 MiB per input, 64 MiB
staged batch, 32 MiB logical import budget, PNG dimensions <=1024,
GLB <=50000 vertices and <=150000 indices, first primitive of first mesh.
These are conservative initial A523 limits, not total process memory.
UI labels EN/RU, provider/copy and decoder diagnostics may be technical
or bilingual. Files larger than limit and unsupported formats rejected,
not falsely recognized as imported. Cancel stops waiting decoder jobs,
not the current decoder or Java provider copy. Staging copies deleted
after queue drains; originals untouched. A crash can leave temporary
staging; cleanup/recovery still needs QA. Imported data session-only:
project references, original-file persistence, actual GLB model viewport
and scene insertion remain open. V12 adds JNI and existing import adapter
dependencies only to Studio (core remains dependency-free). Same package,
versionCode 12, permanent signing policy, approved icon and ECO profile.
Added registry detection test, queue capacity and real mixed PNG/GLB/error
batch regression. V12 source committed; build and physical Android SAF
multi-select/permission/lifecycle QA pending. Next: verify build; implement
resource persistence, preview and scene insertion, expand formats in
dependency order, then inspector/material editing. Do not add placeholders.

## V12 QA / V13 import test limits (owner request)

CI #642 (47132646511): Android Studio, Linux Studio and Windows Studio
successful; Linux Studio 18 tests and eight layout captures passed,
including mixed PNG/GLB queue and invalid-file continuation. Remaining
native/macOS jobs not complete at inspection. V12 Android debug artifact
15740860834 re-signed locally using the pinned owner's certificate.
APK 13394331 bytes SHA256
1300131073821c781847ac3b855ba56644fdebb62b3ddd39c11b5bd0f1550497.
Both v2/v3 signatures cryptographically verified, ZIP payload unchanged
except signature metadata, classes.dex and AArch64 library checked.
Official apksigner unavailable locally. V12 still has old test limits;
physical SAF and in-place upgrade not yet verified.

Owner requests removing import limits for testing. V13 removes fixed
64-file count, 4 MiB file limit, 64 MiB staging batch cap, desktop drop
65-item truncation, and old fixed geometry/1024px thresholds. Android
stages user-authorized documents with a 128 MiB free-space reserve.
Decoder reads actual file size under shared 256 MiB cooperative logical
budget (formerly 32 MiB); allocation failure/insufficient budget becomes
per-file error. PNG max dimension remains the implementation ceiling
16384, pixel count constrained by available budget; GLB JSON capped at
16 MiB with 32 MiB logical parser allowance; mesh counts budget-derived.
Texture preview downsampled to <=512px for UI only, full decoded pixels
retained. No claim of unlimited file size or actual RSS bound; streaming,
persistent assets, paging and memory eviction remain needed for very large
libraries. No new format support, original dragon unchanged. Tests changed
to queue 1024 paths and decode a valid GLB >5 MiB, reject insufficient
budget and verify release. V13 versionCode 13, same package/key policy.
New CI and device QA pending. Resume resource persistence, model preview
and insertion after validating V13.

## XR — обязательное направление универсального OE (требование владельца 2026-12-03)

Поддержка AR/VR/MR не ограничивается текущим тестовым планшетом A523.
Владелец допускает обновление устройства. Не исключать возможности из
архитектуры из-за отсутствия датчиков/совместимого runtime на текущем
устройстве. XR является отдельным опциональным направлением, не заменяет
текущую работу над ресурсами, проектами, рендерингом, инспектором и
материалами. Не добавлять пустую XR-вкладку в Studio до появления рабочего
инструментария. Ниже требования и критерии будущей реализации, не готовые функции.

- [ ] XR-01: платформенно-независимые типы поз, пространств координат,
  времени кадра, view/projection, tracking validity, capabilities,
  session lifecycle, события подключения/потери tracking и mock backend.
  Headless-тесты и проверка отказа unsupported без аварий.
- [ ] XR-02: стереоскопические камеры, независимые проекции глаз,
  масштаб мира в метрах, согласованный frame timing, GPU swapchain
  adapter; offscreen stereo smoke. Multiview/foveation optional by capability.
- [ ] XR-03: OpenXR adapter (Android/desktop where runtime supports it),
  runtime discovery, session/frame loop, composition layers, 3DoF/6DoF,
  action bindings, controllers, haptics, recenter; actual headset tests.
- [ ] XR-04: Android ARCore and Apple ARKit optional adapters where
  supported; camera permission and lifecycle, motion tracking, plane
  detection, hit testing, anchors, camera background, light estimation;
  depth/occlusion and spatial mesh only when backend exposes capability.
- [ ] XR-05: MR/passthrough, hand tracking, gaze where supported,
  spatial UI, locomotion/teleport, comfort settings, interaction and
  spatial audio; no claim all runtimes expose all extensions.
- [ ] XR-06: XR scene/project configuration and export profiles,
  Studio preview/simulator, reusable spatial objects and AI assistant
  integration with explicit camera/microphone/data permissions.
  Validate project compatibility and explain unsupported capabilities.
- [ ] XR-07: cross-platform device matrix and real-device acceptance:
  session start/stop/resume, tracking loss, rendering both eyes,
  input, anchors, frame pacing and resource measurements. Distinguish
  mock tests, emulator/desktop checks, and verified physical XR devices.

Keep Rust core dependency-free; SDK/runtime integrations live in optional
adapters. Feature/capability detection at runtime, not hardcoded device
model gates. No XR permissions or background camera/IMU work in ordinary
non-XR projects. Preserve portable package/signing policy, ECO and EN/RU.
OpenXR, ARCore and ARKit are intended integration targets, not a guarantee
of every headset/phone feature. Prioritize XR foundations once shared
scene/resource and camera/renderer interfaces are ready; test with mock
backend before claiming hardware compatibility.

## V13 QA / V14 — persistent asset library and model preview

V13 CI #654 (47140862780) 13 successful jobs, four macOS jobs queued
at inspection; all 19 Studio tests passed, including 1024 paths and
valid GLB >5 MiB. Android artifact 15744094429 re-signed locally with
the pinned permanent certificate. V13 release APK 13394725 bytes,
SHA256 27eac86b9e1857c207521f6ee3fad68b694dcb38451042b518e04dd76787f569.
Local v2/v3 cryptographic verification, identical non-signature payload,
ZIP integrity, AArch64 and 16KiB native library alignment verified.
Official local apksigner unavailable; actual upgrade and SAF QA pending.

V14 retains V13 import test limits. Successfully decoded PNG and GLB
original bytes now persist under app-private library/ (desktop user
config equivalent); copy is synced and renamed from exclusive temporary
file, with unique sanitized filenames. Failed decode or save is reported;
partial files excluded. Source paths not used as destinations. Browser
lists saved assets on opening Assets when idle, with 64 visible rows per
page (not a count cap). Reopen through the existing background queue,
without copying a second original; no automatic decoding of entire
library at startup. Clear imported assets frees session geometry/pixels,
not saved originals. New tests cover exact-byte persistence, unique names,
restart scan, ignored partial files and reopening after source deletion.
GLB selection displays actual sampled triangle edges in rotatable
orthographic wireframe with yaw/pitch/zoom and drag. Max 3000 preview
triangles, not a mesh import limit. Sample-based fitting; no filled
materials, scene insertion or original glTF hierarchy yet. Test checks
finite projected geometry of imported fixture. Library scan currently
synchronous when idle, metadata resident; further indexing, paging of
session results, deduplication, deletion/export, crash recovery, free
space preflight on persistent copy and project asset references remain
open. V14 versionCode 14, same package/signing policy, no new dependency,
original brand and ECO retained. New CI and physical QA pending.
Next V15: general scene model and stable resource references, insert,
delete/duplicate objects, save scene with resource IDs. Then inspector
and materials. XR requirements retained in master plan.

## V14 QA / V15 — editable static scene and project V2

V14 CI #675 (47147318560): 13 jobs successful, four macOS queued at
inspection. Linux Studio 21 tests passed, eight live layout captures;
Windows and Android Studio successful. Artifact 15750092731 re-signed
locally with permanent certificate pin
d514e4735518c938244319e6a41897767439a6e1f0c1458f387fcfec21d95a28.
V14 release APK 13385341 bytes SHA256
9d94a11d57e2bd918a82737777c096921f9adc6dbc100a9dcd7668b976f22299.
Verified v2/v3 cryptographically, identical non-signature ZIP payload,
CRC, dex and aligned AArch64 library. Official apksigner unavailable
locally; in-place device update still unconfirmed.

V15 adds an editable static ECS world in Game, independent of the existing
auto-reset physics demo. Actual imported first-primitive GLB geometry
and procedural cubes can be inserted; duplicate instances share a mesh
inside the editor; delete releases unused scene meshes. Stable local
object IDs and sanitized library basenames, not serialized ECS handles
or external paths. Scene owns full render meshes under the existing
256 MiB import budget; copying or restoring may fail safely for
insufficient memory. Object list, XYZ position/scale and Y-axis rotation,
CPU unlit 320x180 preview refreshed on edits, EN/RU. CPU preview refuses
over 60000 triangles rather than truncating geometry; this is not an
import limit. ECS slot capacity 4096 objects. Static scene does not yet
support physics, arbitrary parent hierarchy, mesh picking, editor gizmos,
full glTF materials or lighting. Global physics transport hidden while
editing. Separate preview not yet GPU accelerated.

Single atomic OEPROJ02 file embeds V1 demo data plus scene mode and
validated object records; backwards reads OEPROJ01. Both new scene and
old demo/timeline rebuilt before replacement. Scene load reads referenced
GLB originals from library, missing/invalid resource rejects load;
synchronous restoration can take time and temporarily require double
memory. References remain local to installed library, not portable
archives. No resource duplication when reopening library originals.
Four new tests: create/duplicate/delete/restore, reject path/missing
asset, V2 roundtrip and old-format compatibility/corruption, and real
GLB insertion/shared mesh/restoration. V15 versionCode 15, unchanged
package, signing and artwork. Source committed; new CI/device QA pending.
Next: verify, improve inspector transforms/picking/scene hierarchy,
material editing, project portability and background loading. XR remains
mandatory optional direction; no new placeholder workspaces.

## V16 — PNG sprites and practical scene workflow (owner device feedback)

Owner tested V14 and reports seeing animations/spheres and imported PNGs
without useful editing actions. Uploaded APK inspected: ZIP CRC valid,
AArch64 native library, certificate SHA256 pin matches both signing
schemes, native text confirms scene insertion pending. V15 source already
implements static GLB/cube scene editor and project V2; CI #693 queued
at inspection, not yet certified. Prioritize actual resource usage over
new formats or workspaces.

V16 connects existing saved PNG resources to real core texture/material/
quad assets and ECS entities. Aspect-correct sprite quad, initial scale
3, translation and scale XYZ, Z-axis rotation for PNG (GLB/cube retain Y
rotation), duplicate/delete and shared mesh/texture resources. Original
pixels stored in texture under shared import budget; source file remains
unchanged. Restore PNG references from library using existing OEPROJ02
record layout (new PNG records require V16+; V1/V2 GLB records retain
meaning). Opt-in CPU alpha cutout: alpha below 128 skips color/depth,
remaining pixels opaque. No smooth alpha blending or arbitrary material
assignment yet. Existing opaque draw API unchanged. Scene camera
distance control, viewport above object list, obvious resource insertion
buttons, selected asset label, auto-select reopened assets, shortcut back
to library. Normal startup and New Project now open editable blank scene,
physics demo remains accessible; old demo smoke behavior retained.
New regressions for cutout depth, imported sprite render/shared texture/
restore, PNG project record roundtrip and unsafe paths. Static editor
only, no general gameplay, sprite animation, material assignment to
arbitrary meshes, or scene picking gizmos yet. VersionCode 16, same
package and certificate policy. Original brand and existing batch test
limits retained. V16 compilation and physical device QA pending. Signing
private key not mounted in current execution session; do not regenerate
or distribute debug APK as upgrade. Use original key or configured CI
secrets when available. Next: verify V16 and real user resource workflow;
then editable materials, texture assignment and animation of project
objects before expanding formats. XR requirements preserved.

## Owner feedback — provider-neutral AI and rendering quality

AI integration is a mandatory provider-neutral extension architecture, not
an OpenAI-only client. Requirements (not implemented yet):
- [ ] AI-01: common request/result, streaming, cancellation, timeout,
  capability discovery and model selection contracts; mock tests.
- [ ] AI-02: configurable base URL, model, authentication, OpenAI-compatible
  adapter, distinct Gemini/Anthropic protocol adapters, DeepSeek/OpenRouter,
  Ollama/LM Studio and local/remote self-hosted endpoints. Provider capabilities
  vary; never promise arbitrary protocol compatibility without an adapter.
- [ ] AI-03: user-defined adapter configuration for endpoint, headers,
  request/response mappings and streaming dialect; validate schemas, explicit
  network permission, HTTPS by default, opt-in private/local endpoints,
  isolate credentials per provider, no secret forwarding on redirects.
- [ ] AI-04: provider connection test, chat/model selection, image/audio/tool
  capability flags, bounded history, explicit consent for project data,
  tool actions and cost-bearing requests. Store credentials in platform
  secure storage, never project files/logs; no hardcoded API keys.
- [ ] AI-05: local inference adapters and hybrid game/agent/XR integration
  after provider contracts and editor tools are verified.

Owner reports sphere image quality degraded relative to the earlier rotating
cube. Current Studio physics viewport uses CPU unlit rasterization at
256x144 ECO or 384x216 Balanced, not the earlier GPU demo path. Added High
640x360 and Ultra 960x540 options; Balanced now default on all hosts,
ECO still selectable. Editable scene uses same selected resolution; timeline
already shares physics framebuffer. Preview-only logical budget raised to
24 MiB for transactional resolution switches; no eager allocation of budget.
High/Ultra preview intervals 80/100 ms, not measured FPS guarantees.
This is a clarity improvement only, no lighting/MSAA or GPU acceleration
claim. Source changes require CI and physical verification. Prioritize
GPU scene viewport using existing native renderer, correct lighting/normals,
depth, texture sampling, alpha, antialiasing and adjustable render scale.
Compare actual cube/sphere/sprite captures and measured frame pacing before
claiming quality parity. Keep CPU reference as fallback, user-selectable
quality separate from runtime capabilities. No fixed device model restriction.
