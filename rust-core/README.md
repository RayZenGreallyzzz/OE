# OE Universal Core 0.4

Независимое вычислительное ядро Orvetra Engine на Rust 1.75+.
Android-редактор Java/C++ и браузерный прототип не изменены.
Базовый пакет oe-core не имеет внешних зависимостей и запрещает unsafe.
Дополнительные адаптеры собираются отдельно; GPU использует wgpu 0.19.4.

## Запуск из корня OE

```sh
cargo test --manifest-path rust-core/Cargo.toml --all-targets
cargo run --manifest-path rust-core/Cargo.toml --example hybrid
cargo run --manifest-path rust-core/Cargo.toml --example simulation
cargo run --manifest-path rust-core/Cargo.toml --example learn_xor
cargo run --manifest-path rust-core/Cargo.toml --example render_scene -- scene.ppm
```

## Подсистемы

| Модуль | Возможности |
| --- | --- |
| runtime | Lifecycle, стадии, приоритеты, типизированные ресурсы, события |
| ecs | Сущности с поколениями и ID мира, компоненты, запросы, удаление |
| jobs | Пул CPU-потоков, ограниченная очередь, polling, получение результата |
| budget | Атомарное резервирование байтов, автоматический возврат при drop |
| resources | Профили Game/Assistant/Hybrid/Headless, общий бюджет и JobPool |
| fixed_step | Фиксированный шаг с ограничением догоняющих тиков |
| compute | Интерфейс вычислительного бэкенда, CPU-реализация SAXPY |
| math | Vec2, Vec3, Quat, Mat4, Transform |
| buffer | f32 CPU-буферы с резервированием бюджета |
| tensor | Плотные f32 тензоры, add, ReLU, rank-2 matmul |
| render | Извлечение видимых объектов ECS в ограниченный список Draw |
| profile | Агрегированные тайминги с ограниченным числом имён |
| adapters/gpu | wgpu compute, WGSL SAXPY, буферы и readback |
| adapters/ffi | C ABI, staticlib/cdylib, числовые дескрипторы |
| scene / camera | Иерархия TRS, перспективная и ортографическая камеры |
| assets | Меши, RGBA8-текстуры, материалы, бюджет памяти |
| software / tilemap | CPU-растеризация треугольников и 2D-тайлы |
| neural | Двухслойный бинарный классификатор, BCE, SGD |
| autograd | Ограниченный скалярный reverse-mode tape |
| adapters/android | Java/JNI и отдельная CMake-сборка ARM64 |

World доступен непосредственно через Context. AppBuilder::with_world_limit
ограничивает число слотов. Query возвращает компоненты по индексу слота.
ID сущностей не предназначены для сохранений. Хранилище BTreeMap — базовый
вариант ECS, пока без оптимизированных архетипов и SIMD.

Для фоновой работы передавайте снимки данных или самостоятельно синхронизируемые
данные в JobPool; результаты возвращайте в основной тик. Не блокируйте
рендер-поток через Job::wait. Переполнение очереди возвращает SubmitError::Full.
Закрытие пула на хосте дожидается принятых задач. Задачи должны завершаться.
Panic внутри фоновой задачи перехватывается при unwind; panic в runtime-системе
не перехватывается.

### Task Controller (этап 0.5)

Старый JobPool::submit сохранён. Новый submit_controlled(deadline, closure)
принимает Option<Instant> и closure FnOnce(&JobContext) -> Result<T, JobError>.
Контекст проверяет отмену и абсолютный wall-clock дедлайн перед началом работы,
между порциями (явный checkpoint) и после успешного возврата closure.
Время ожидания в очереди входит в дедлайн. Отмена имеет приоритет, если
оба условия обнаружены одновременно. Ошибка самой closure или panic
возвращается без замены на отмену. Между последней проверкой и публикацией
результата возможна гонка: отмена не гарантирует отзыв результата.
ControlledJob предоставляет cancel, token, try_take и wait. Копия CancelToken
может использоваться другим потоком; drop handle/token не отменяет задачу.
Отменённая ожидающая задача занимает слот до извлечения worker.
Нет принудительного прерывания, отмены блокирующего I/O, вытеснения,
отката побочных эффектов или автоматической отмены при shutdown.
FIFO остаётся режимом по умолчанию; опциональный Priority Scheduler описан ниже.

```rust
use oe_core::jobs::JobPool;
use std::time::{Duration, Instant};
let pool = JobPool::new(2, 8).unwrap();
let job = pool.submit_controlled(Some(Instant::now() + Duration::from_secs(2)), |ctx| {
    let mut result = 0u64;
    for i in 0..1000 {
        ctx.checkpoint()?;
        result += i;
    }
    Ok(result)
}).unwrap();
// В UI используйте try_take(), а не wait().
let _ = job.wait();
```

Примеры simulation и learn_xor используют общий контроллер для игровой
симуляции и обучения небольшой сети. Это не LLM и не GPU training.
Добавлены тесты отмены, дедлайна, очереди и сохранения старого поведения.
Прохождение CI пока не подтверждено. Внешним клиентам с исчерпывающим
match по JobError нужно учесть новые варианты Cancelled/DeadlineExceeded.

Budget учитывает только явно зарезервированные байты, не RSS, не VRAM и
не реальные аллокации. Удерживайте Reservation до освобождения ресурса.
FixedStep отбрасывает лишние шаги после длинной паузы; dropped отражает
отброшенное время (с насыщением при переполнении Duration).
В рамках этапа 0.5 очередь Events ограничена: по умолчанию 4096
событий на буфер, суммарно по всем типам. Настройка:
`AppBuilder::new().with_event_limit(n)`; ноль запрещает отправку.
`Events::send` теперь возвращает Result: при переполнении возвращается
Error::EventCapacity, новое событие отбрасывается, принятые сохраняются.
Обрабатывайте ошибку явно либо используйте `ctx.events.send(value)?`,
если отказ должен прервать выполнение системы. События tick N читаются
в tick N+1. Два буфера могут одновременно содержать до 2*n событий;
это не ограничение байтов, поскольку payload может владеть аллокациями.
Методы current_len, pending_len, accepted и rejected показывают длины
и накопительные насыщаемые счётчики. Тесты добавлены; прохождение CI
для нового этапа ещё не подтверждено.

## Resource Controller (этап 0.5)

Модуль resources объединяет Budget, JobPool, ECS/events и RuntimeProfile.
Четыре стартовых профиля: Game, Assistant, Hybrid и Headless. Это
настраиваемые политики, а не готовые игровые жанры или LLM-модули.

| Профиль | Максимум фоновых workers | Очередь | ECS slots | События/тик |
| --- | ---: | ---: | ---: | ---: |
| Game | 4 | 64 | 32768 | 4096 |
| Assistant | 8 | 32 | 1024 | 1024 |
| Hybrid | 6 | 64 | 16384 | 4096 |
| Headless | 16 | 128 | 65536 | 8192 |

for_host использует available_parallelism как подсказку; for_workload
принимает число логических CPU от хоста. Первые три профиля стараются
оставить один логический CPU для хоста, минимум один worker. Это не
привязка потоков к ядрам и не гарантия производительности. Объём памяти
задаёт хост вручную; реальные RAM, VRAM и температура не измеряются.

```rust
use oe_core::resources::{ResourceController, ResourceLimits, Workload};
let limits = ResourceLimits::for_host(Workload::Hybrid, 64 * 1024 * 1024);
let controller = ResourceController::new(limits).unwrap();
let mut app = controller.app_builder().unwrap().build();
app.start().unwrap();
let task = controller.submit(1024, None, |ctx| {
    ctx.checkpoint()?;
    Ok(42)
}).unwrap();
assert_eq!(task.wait().unwrap(), 42); // CLI only; UI uses try_take
assert!(app.shutdown().is_empty());
```

app_builder создаёт отдельные лимиты ECS и событий на приложение, а
Budget разделяется между приложениями и задачами контроллера. Профили
включают RuntimeProfile; нулевой profile_systems отключает его.
submit резервирует заявленные временные байты до помещения в очередь
и освобождает их при отказе, отмене или завершении/панике. Не учитывать
одни и те же буферы дважды: если они уже владеют Reservation, передать
только дополнительные рабочие байты. Для возвращаемых и других
долгоживущих объектов необходима отдельная резервация на весь срок жизни.
Отмена ожидающей задачи освобождает слот и резерв при извлечении worker.
Закрытие контроллера дожидается задач; не делать это на UI-потоке.
Лимиты кооперативные, не общий allocator, не глобальная песочница и не
адаптивный scheduler. Отдельные контроллеры имеют отдельные бюджеты.
Старые AppBuilder и JobPool доступны без изменений. Примеры simulation
и learn_xor используют этот модуль. Тесты добавлены; результаты CI
ещё не подтверждены.

## Priority Scheduler (этап 0.5, Stage 6)

`JobPool::new_prioritized(workers, queue_capacity)` и
`ResourceController::new_prioritized(limits)` включают ограниченную
очередь с тремя классами: Interactive, Normal, Background.
`submit_controlled_priority` и `submit_priority` принимают класс;
старые submit/submit_controlled используют Normal.
При заполнении всех классов выбирается 4:2:1 по числу извлечённых задач,
FIFO внутри класса. Пустые классы пропускаются. Очередь общая: Interactive
не вытесняет уже принятые задачи. Это справедливость по dispatch, не по
CPU-времени, дедлайну или порядку завершения при нескольких workers.
Работающие задачи не прерываются, поэтому длительные вычисления
следует разбивать на порции. Приоритет OS-потока не меняется.
Ёмкость prioritized-очереди должна быть больше нуля; старый FIFO
поддерживает rendezvous при нуле. Ненормальный приоритет в FIFO
возвращает SubmitError::PriorityUnsupported (учесть в exhaustive match).
Резервы памяти, отмена и дедлайны работают по прежним правилам.

```rust
use oe_core::{jobs::Priority, resources::{ResourceController, ResourceLimits, Workload}};
let controller = ResourceController::new_prioritized(
    ResourceLimits::for_host(Workload::Hybrid, 64 * 1024 * 1024)
).unwrap();
let job = controller.submit_priority(Priority::Interactive, 1024, None, |ctx| {
    ctx.checkpoint()?;
    Ok(42)
}).unwrap();
assert_eq!(job.wait(), Ok(42)); // CLI; UI использует try_take
```

Применение: Interactive — подготовка ответа/реакция на ввод;
Normal — игровые и ассистентские задачи обычной важности;
Background — обучение, стриминг ресурсов, индексация памяти.
Это классификация хостом, не автоматическая адаптация и не hard real-time.

### Смешанный benchmark планировщика

```sh
cargo run --release --manifest-path rust-core/Cargo.toml --example priority_benchmark -- --smoke
cargo run --release --manifest-path rust-core/Cargo.toml --example priority_benchmark
```

Одинаковые 14 задач в FIFO и weighted: 2 фоновые matmul, 4 обычные
SAXPY, 8 интерактивных ECS. Сначала все workers заняты блокерами, затем
очередь заполняется от Background к Interactive и одновременно
разрешается работа. Один и два workers; 2 или 11 повторов, прогрев,
порядок политик чередуется. CSV содержит класс, ID, наблюдаемый
порядок старта и время до начала/завершения от общего release gate.
При двух workers порядок наблюдаемых стартов не равен гарантированному
порядку извлечения. При одном worker проверяется точный FIFO/4:2:1
порядок и FIFO внутри класса. Проверяются результаты работы всех задач,
возврат логического бюджета. CI сохраняет исходные CSV, не устанавливает
порогов времени. Это синтетический burst-test, не FPS, не LLM latency,
не длительная нагрузка и не доказательство аппаратного ускорения.
Результаты нового CI пока не подтверждены.

## Adaptive Performance (этап 0.5, Stage 8)

Опциональный host-driven AdaptivePolicy из модуля adaptive ограничивает
приём **новых** Background-задач, отправленных через policy.submit.
observe_controller берёт снимки ожидающей очереди prioritized JobPool и
логического Budget; хост передаёт измеренную задержку (например,
app.runtime_profile().unwrap().tick().timing.last после tick).
Снимки не атомарны между собой. FIFO не предоставляет queue_snapshot.

Стартовая политика (пороги — предварительная эвристика, не
оптимизированные параметры):
- Normal: до 4 новых фоновых задач за интервал наблюдения.
- Constrained: до 1 после двух наблюдений >=80% очереди/памяти
  или задержки >= заданной цели.
- Critical: 0 немедленно при >=95% очереди/памяти либо >=2x цели.
- Восстановление ступенчатое, 4 последовательных наблюдения <=50%
  очереди/памяти и <= половины цели на ступень. При отсутствии
  задержки восстановление определяется ресурсами.

Квота обновляется вызовом observe, который хост делает один раз за
интервал. Настройка latency_target и квот через PolicyConfig.
Interactive и Normal не ограничены этой квотой, но могут получить
отказ общего бюджета/очереди. Deferred требует обработки хостом;
нет внутренней очереди повторов. Принятые задачи не прерываются.
Прямой submit_priority минует политику. Не измеряет CPU/GPU load,
физическую RAM, температуру; не меняет качество графики, число
потоков или частоты. При постоянном Critical новые фоновые работы
могут откладываться неопределённо долго.

```rust
use oe_core::{adaptive::{AdaptivePolicy, PolicyConfig}, jobs::Priority,
    resources::{ResourceController, ResourceLimits, Workload}};
use std::time::Duration;
let c = ResourceController::new_prioritized(
    ResourceLimits::for_host(Workload::Hybrid, 64 * 1024 * 1024)
).unwrap();
let mut policy = AdaptivePolicy::new(PolicyConfig::new(Duration::from_millis(16))).unwrap();
policy.observe_controller(&c, Some(Duration::from_millis(10))).unwrap();
let job = policy.submit(&c, Priority::Background, 1024, None, |ctx| {
    ctx.checkpoint()?;
    Ok(42)
}).unwrap();
assert_eq!(job.wait(), Ok(42)); // CLI; UI использует try_take
```

Проверки переходов, гистерезиса и интеграции добавлены; новый CI
ещё не подтверждён.

## Performance Benchmark (этап 0.5)

```sh
cargo test --manifest-path rust-core/Cargo.toml --all-targets
cargo run --release --manifest-path rust-core/Cargo.toml --example benchmark -- --smoke
cargo run --release --manifest-path rust-core/Cargo.toml --example benchmark
```

Пример benchmark измеряет пять CPU-нагрузок: ECS query/update, SAXPY,
матричное умножение f32, отправку и получение фоновых задач (2 worker),
отрисовку одного куба CPU reference renderer. Каждая нагрузка имеет
один прогрев и 3 (smoke) или 11 (full) замеров. CSV: название, единицы
работы на замер, число замеров, min/median/p95/max в наносекундах.
P95 — nearest rank; при таком малом числе замеров это ориентир, не
надёжная оценка хвостов задержек. В stderr выводятся параметры профиля,
ОС, архитектура, доступные логические CPU и режим debug_assertions.
Полный профиль: 32768 сущностей, 262144 f32, matmul 128x128, 32 задачи,
кадр 256x256. Smoke: 256 сущностей, 4096 f32, matmul 16x16, 8 задач,
кадр 64x64. Матрицы выделяются и проверяются в измеряемом участке;
проверки результата остальных сценариев частично вне замеров.
Утверждения проверяют результаты и возврат логического бюджета.
Замеры wall-clock не являются FPS реальной игры, LLM tokens/s, RSS,
VRAM, температурой или сравнением GPU. Не устанавливать пороги CI
по времени до накопления baseline на сопоставимом оборудовании.

CI запускает cargo test --all-targets, release smoke на Linux/Windows/macOS
и Rust 1.75/stable, полный benchmark на Linux stable и сохраняет CSV.
Подтверждённые результаты Stage 1–5 и реальный CSV: [QA baseline](QA_BASELINE_0_5.md).
Новый Stage 6 проверяется отдельно; не переносить старый результат на новый код.
ARM64 cross-check не заменяет запуск на физическом Android-устройстве.

## GPU (отдельный пакет, stable Rust)

```sh
cargo check --manifest-path rust-core/adapters/gpu/Cargo.toml --all-targets
cargo run --manifest-path rust-core/adapters/gpu/Cargo.toml --example smoke
```

На Linux с Mesa Vulkan можно проверить software adapter, добавив
`-- --software` к последней команде. Он не доказывает ускорение на GPU.
Используется фиксированная версия API wgpu 0.19.4 для этого прототипа,
не актуальная ветка библиотеки; перед релизом нужно обновить и проверить
зависимости, зафиксировать lockfile адаптера и провести аудит.
SAXPY выполняет y = alpha*x + y на выбранном устройстве.
Временные GPU/host буферы резервируют логические байты, проверяются
лимиты устройства. Синхронный readback блокирует вызывающий поток;
не запускать на UI/рендер-потоке. Нет постоянных GPU-тензоров,
переиспользования буферов, асинхронной очереди или графического pipeline.

Математика: праворукая система координат, column-major матрицы,
столбцовые векторы и глубина 0..1. Для текущего OpenGL ES редактора
нужна адаптация диапазона глубины. Transform хранит локальные TRS;
world_matrix принимает матрицу родителя. SceneGraph хранит связи отдельно
от ECS, запрещает циклы; после despawn вызывайте prune. Ограничение глубины
проверяется при вычислении матрицы (перепривязка предка может увеличить глубину).
render::extract_scene формирует Draw с мировыми матрицами.
Тензоры: row-major, f32, rank 0..8, без нулевых размерностей,
broadcasting, градиентов, GPU matmul и оптимизированных kernels.
Существующий ручной profile::Profiler сохранён. На этапе 0.5 добавлен
опциональный автоматический RuntimeProfile:
`AppBuilder::new().with_runtime_profile(128)`. Без этого вызова
профилирование выключено и runtime не вызывает Instant для замеров.
`app.runtime_profile()` предоставляет агрегаты систем (startup/update/
shutdown и остальные стадии), число вызовов, ошибок Result, суммарное,
максимальное и последнее время, а также отдельный агрегат целых тиков.
Лимит задаёт максимальное число уникальных записей систем; при нуле
сохраняется только время тиков, пропуски учитываются отдельно.
`app.reset_runtime_profile()` сбрасывает агрегаты. Нет истории кадров,
замеров GPU, RSS, температуры или прерывания задач по времени.
Измеряется wall-clock, включая ожидания, а не CPU time; время симуляции
Clock не изменяется. Паники не перехватываются, невалидные вызовы tick
до запуска/после остановки не измеряются. Тесты не зависят от конкретных
значений времени. Пример hybrid выводит фактические измерения при запуске.
Прохождение CI для этапа пока не подтверждено.

## C ABI

```sh
cargo test --manifest-path rust-core/adapters/ffi/Cargo.toml
cargo build --manifest-path rust-core/adapters/ffi/Cargo.toml --release
```

Заголовок: `adapters/ffi/include/oe_core.h`.
API версии 1: create, tick, frame, destroy. До 16 приложений и до
миллиона слотов на экземпляр; шаг не более секунды. Handle 0 означает
ошибку create, status -1 означает ошибку, frame UINT64_MAX — ошибка.
Экземпляры пока пустые: нет загрузки сцены или управления объектами.
Нет передачи сырых указателей через ABI. Реестр сериализует обращения.
Java/JNI/CMake-мост добавлен отдельно; в текущий APK пока не встроен.

## Android ARM64

```sh
rustup target add aarch64-linux-android
cargo check --manifest-path rust-core/Cargo.toml --target aarch64-linux-android
cargo check --manifest-path rust-core/adapters/ffi/Cargo.toml --target aarch64-linux-android
```

Это проверка типов и совместимости целевой платформы, не сборка APK.
CI также настроен на сборку Rust staticlib и линковку JNI через NDK,
с артефактом liboe_rust_bridge.so. Результаты пока не подтверждены.
Для подключения к APK потребуется включить Java-класс
adapters/android/java/game/oe/core/RustRuntime.java, упаковать .so
для arm64-v8a и связать lifecycle с EditorActivity. Сейчас мост только
создаёт пустой runtime, тикает, читает номер кадра и уничтожает runtime.

## Android Smoke APK (Stage 9)

Отдельное приложение game.oe.smoke, arm64-v8a, Android 8.0+ (API 26),
target API 35, без сетевых разрешений. Не заменяет редактор.
Сборка использует существующий JNI .so, javac/d8/aapt2/zipalign/apksigner
и SDK 35/build-tools 35.0.0; Gradle не нужен.

После сборки JNI (см. android-bridge CI):

```sh
bash rust-core/adapters/android/smoke/build-apk.sh /tmp/oe-bridge/liboe_rust_bridge.so /tmp/oe-smoke-apk
adb install /tmp/oe-smoke-apk/oe-core-smoke-arm64.apk
adb shell am start -n game.oe.smoke/.SmokeActivity
```

CI публикует только debug-подписанный APK, не ключ. CI ключ эфемерный:
следующий APK может потребовать удаления предыдущего game.oe.smoke
(теряются данные только этого диагностического приложения). Для локальной
сборки сохраняйте keystore и не коммитьте его.
Проверка на устройстве: дождаться PASS, проверить рост Frame, Pause/Resume,
Home/возврат, Recreate, поворот экрана, закрытие и повторный запуск.
Все операции JNI происходят на HandlerThread; один запланированный тик.
Тик фиксированный 16 мс каждые примерно 100 мс, счётчик не является FPS.
Реальный workload проверяется отдельно в oe_smoke_test: 128 сущностей,
10 тиков, matmul 2x2, фоновая задача и возврат бюджета. Это не LLM
или графическая игра. APK-сборка и устройство пока не подтверждены;
16 KB zip alignment не подтверждает совместимость ELF с 16 KB pages.

## Повторная hybrid-нагрузка (регрессионный тест)

```sh
cargo test --manifest-path rust-core/Cargo.toml --test hybrid_stress -- --nocapture
```

100 циклов по 16 тиков, 128 ECS-сущностей, события следующего тика,
два worker и логический бюджет 1 MiB. Резервы 85%/96% и освобождение
моделируют переходы Normal/Constrained/Critical и восстановление.
Ожидаются 1600 тиков, 2900 фоновых tensor-задач, 5100 отложенных
попыток и 1600 интерактивных задач. Проверяются точные результаты,
порядок событий, пустая очередь, отсутствие ошибок тика и возврат
резервов после каждого шага. Не измеряет RSS, длительный нагрев или FPS.
Тест выполняется существующим cargo test --all-targets; результат
нового CI ещё не подтверждён.

APK CI #125: JNI .so и 2 FFI теста успешны, упаковка остановилась на
sdkmanager: command not found. Исправлен поиск SDK, настроена проверка
ELF AArch64/16 KiB и отсутствие зависимости от libc++_shared.so.
Повторная сборка и установка на физическом устройстве не подтверждены.

## CPU-рендер 2D/3D

Пример render_scene создаёт текстурированный куб и сохраняет PPM 256x256.
Растеризатор поддерживает отсечение в homogeneous clip space, depth buffer,
перспективно-корректную интерполяцию UV и nearest sampling. Цвет материала
умножается на текстуру. Quad и TileMap используют тот же треугольный pipeline.
Нет окна, PBR, освещения, прозрачного смешивания, загрузчиков GLB/PNG,
GPU-рендера, пакетирования тайлов и оптимизации больших сцен.
Framebuffer ограничен 4096x4096, учитываются 8 байт на пиксель;
лимит треугольников задаётся вызывающим кодом. Это reference-реализация,
а не гарантия интерактивной частоты кадров на планшете.

## Обучение ИИ

BinaryNet: вход -> dense -> tanh -> dense -> logit -> sigmoid.
Обучение SGD по одному примеру, стабильная BCE, аналитические градиенты,
проверка конечности чисел до обновления весов. Параметры можно прочитать
и загрузить из массива f32; формат файлов чекпойнтов пока отсутствует.
Пример learn_xor обучается 3000 эпохам на четырёх примерах с фиксированным seed.
Отдельный Tape поддерживает scalar add/mul/tanh и обратное распространение;
не интегрирован в Tensor или BinaryNet. Нет LLM, GPU training,
общего тензорного autograd, Adam и загрузки внешних моделей.

## Границы версии

Runtime-системы пока последовательны; параллельны только независимые фоновые
задачи. GPU-адаптер поддерживает только SAXPY; графика 0.4 работает на CPU.
Демонстрационный игровой агент работает по правилам; отдельно есть BinaryNet.
Нет физики, LLM, сети и песочницы плагинов.
CI настроен на Rust 1.75/stable для ядра, XOR, PPM, Android ARM64,
сборку C ABI/JNI и Vulkan software smoke. Результаты ещё не подтверждены.
Компилятор в среде подготовки недоступен.

## Следующие этапы

1. Ограничение событий, профилирование, нагрузочные тесты, планирование задач
   с зависимостями и бюджетами времени.
2. Подключение JNI-моста к Android APK, формат сцен и испытание на планшете.
3. GPU graphics pipeline, постоянные GPU-буферы, физика, GLB/PNG.
4. Модельные интерфейсы, тензорный autodiff, чекпойнты и LLM-бэкенд.
5. Память ассистента, инструменты с разрешениями, изолированные агенты.

## Stable resource identity (0.6, Stage 1)

Модуль identity: StableId — ненулевой u128, строка из ровно 32
строчных hex-цифр, 16 байт big endian. Идентификатор задаёт хост
или проект; генератор UUID, файловый формат и миграция старых ID
не реализованы. Catalog<T> ограничивает число записей, сортирует
по ID, не перезаписывает запись молча. insert/replace при отказе
возвращают входное значение. remove/replace возвращают прежнее
значение, включая возможные Budget reservations. Раздельные каталоги
имеют раздельные пространства ключей; хост обеспечивает уникальность
между ними при необходимости. ECS Entity остаётся временным handle;
после загрузки проекта привязка StableId к Entity создаётся заново.

```rust
use oe_core::identity::{StableId, Catalog};
let key = StableId::new(1).unwrap();
let mut catalog = Catalog::new(16);
catalog.insert(key, "mesh or model reference").unwrap();
assert_eq!(catalog.get(key), Some(&"mesh or model reference"));
```

Пять тестов добавлены; CI 0.6 Stage 1 ещё не подтверждён. APK 0.5
собран и проверен в [CI #132](https://github.com/RayZenGreallyzzz/OE/actions/runs/46729402932), физическое устройство не проверено.

## OERF resource envelope (0.6, Stage 2)

OERF v1 — бинарная оболочка одного ресурса; не декодер GLB, PNG,
сцены или модели. Виды Mesh, Texture, Material, Scene, Audio, Tensor,
Model, AssistantMemory и Opaque. Все числа big endian.

| Offset | Bytes | Field |
| ---: | ---: | --- |
| 0 | 4 | Magic OERF |
| 4 | 2 | Version = 1 |
| 6 | 2 | ResourceKind |
| 8 | 16 | StableId |
| 24 | 8 | Payload length |
| 32 | 4 | Reference count |
| 36 | 4 | CRC-32/ISO-HDLC |
| 40 | 16 * count | StableId references |
| following | payload length | Opaque payload |

CRC покрывает байты 0..36 и 40..end. Ссылки строго возрастают,
без нулей, повторов и ссылки на собственный ID. Не проверяются
существование ресурсов, циклы между ними или семантика payload.
Декодирование возвращает borrowed ResourceView без аллокаций,
проверяет версию, вид, длины, лимиты, CRC и ссылки; лишние байты
запрещены. По умолчанию 64 MiB payload и 4096 ссылок, хост задаёт
меньшие/большие лимиты по потребности. Кодирование резервирует размер
выхода в Budget до аллокации, возвращает EncodedResource с резервом
на срок жизни. Это не ограничение физической RAM; входные буферы
и метаданные allocator не учитываются. CRC не криптографическая
подпись и не шифрование, особенно для приватной памяти ассистента.
Нет файлового I/O, атомарной записи, компрессии, миграции версий,
проверки содержимого payload. Данные будущих форматов читаются только
после добавления соответствующих декодеров. Семь тестов добавлены,
новый CI пока не подтверждён.

```rust
use oe_core::{budget::Budget, identity::StableId,
    resource_format::{encode, decode, ResourceKind, FormatLimits}};
let budget = Budget::new(1024);
let limits = FormatLimits::default();
let key = StableId::new(10).unwrap();
let encoded = encode(key, ResourceKind::Opaque, &[], b"data", limits, &budget).unwrap();
let view = decode(encoded.as_bytes(), limits).unwrap();
assert_eq!(view.id(), key);
assert_eq!(view.payload(), b"data");
```

## Universal Resource Manager (0.6, Stage 3)

Модуль resource_manager загружает проверенные OERF v1 пакеты в общий
каталог, ограниченный числом записей и логическим Budget. Зависимости
должны быть загружены раньше ресурса, который на них ссылается.
Пакеты неизменяемы; такой порядок исключает циклы в загруженном графе.
Повторный ID отклоняется. При ошибке валидации, лимита, зависимости,
резерва или выделения буфера каталог и счётчики не изменяются.
Менеджер владеет копией пакета и резервом её размера; входные буферы
и метаданные BTreeMap учитываются отдельно либо не учитываются.
view возвращает borrowed ResourceView, packet_bytes — исходный пакет.
unload отклоняет выгрузку при наличии зависимых записей; сначала нужно
выгрузить потребителей. clear удаляет весь каталог и освобождает его
резервы, не затрагивая внешние резервы. Borrowing предотвращает
изменение каталога при использовании заимствованного представления.

```rust
use oe_core::{budget::Budget, identity::StableId,
    resource_format::{encode, FormatLimits, ResourceKind},
    resource_manager::ResourceManager};
let budget = Budget::new(4096);
let limits = FormatLimits::default();
let key = StableId::new(1).unwrap();
let packet = encode(key, ResourceKind::Texture, &[], b"opaque", limits, &budget).unwrap();
let mut manager = ResourceManager::new(16, limits, budget.clone());
manager.load(packet.as_bytes()).unwrap();
drop(packet);
assert_eq!(manager.view(key).unwrap().payload(), b"opaque");
manager.unload(key).unwrap();
assert_eq!(budget.used(), 0);
```

Нет файлового I/O, автоматического стриминга, кеширования, hot reload,
декодирования payload, фоновой загрузки или GPU residency. Пока только
синхронное управление уже предоставленными пакетами в памяти. Шесть
тестов добавлены; результат CI Stage 3 ещё не подтверждён.

## Persistent CPU/GPU buffers (0.6, Stage 4)

Модуль device_buffer определяет BufferBackend с собственным типом
владеющего буфера: allocate, buffer_len, upload и download. Единицы
измерения offset/len — элементы f32 (4 байта), не байты. Пустая
аллокация запрещена, пустой перенос внутри границ допустим. Новая
память инициализируется нулями; частичные операции сохраняют остальные
элементы. Ошибки размера, границ и бюджета проверяются до операций.
CpuStorage использует существующий FloatBuffer; прежние CPU ComputeBackend
и FloatBuffer API сохранены. Gpu реализует тот же контракт с постоянным
wgpu Buffer и логическим резервом на время жизни. Буферы разных
экземпляров GPU не взаимозаменяемы; CPU буферы переносимы между CPU Storage.
GPU upload учитывает временные байты staging, download — staging и
хостовый scratch, выходной массив меняется после успешного чтения.
Синхронные операции выполняются на рабочем потоке, не UI. Нет гарантии
восстановления состояния GPU при потере устройства. Резервы не измеряют
физическую RAM/VRAM и не включают накладные расходы драйвера.

```rust
use oe_core::{budget::Budget, device_buffer::{BufferBackend, CpuStorage}};
let storage = CpuStorage::new(Budget::new(4096));
let mut b = storage.allocate(8).unwrap();
storage.upload(&mut b, 2, &[1.0, 2.0]).unwrap();
let mut out = [0.0; 2];
storage.download(&b, 2, &mut out).unwrap();
assert_eq!(out, [1.0, 2.0]);
```

Gpu реализует тот же интерфейс, но остаётся отдельным пакетом. Общий
verify_transfers проверяет нули, частичные записи/чтения, границы и
сохранение данных. Добавлены три CPU-теста, расширен существующий
Vulkan software smoke (включая бюджет и чужие GPU handles).
Пока нет persistent-buffer kernels, GPU render pipeline, index/byte
buffers, асинхронных transfers или автоматической миграции CPU/GPU.
Прежний SAXPY ещё использует временные буферы. Новый CI не подтверждён.

## Persistent Compute (0.6, Stage 5)

PersistentCompute extends BufferBackend with saxpy_buffer(alpha, x, y):
y[i] += alpha * x[i] on equally sized existing f32 buffers. CPU operates
on FloatBuffer directly; GPU reuses the existing WGSL SAXPY pipeline and
binds the existing storage buffers. No intermediate host upload or readback
is needed between calls. Each GPU call still creates a 16-byte uniform,
bind group and command encoder, submits work and waits for completion.
This is synchronous compute, not a command graph or asynchronous batching.
The logical budget accounts for the uniform while dispatch is in flight;
driver overhead is excluded. Foreign GPU handles, unequal lengths,
device limits and insufficient budget are rejected before dispatch.
Device failures after dispatch do not guarantee rollback. Floating-point
results may differ across hardware for non-exact inputs.

```rust
use oe_core::{budget::Budget, device_buffer::{BufferBackend, CpuStorage, PersistentCompute}};
let storage = CpuStorage::new(Budget::new(4096));
let mut x = storage.allocate(4).unwrap();
let mut y = storage.allocate(4).unwrap();
storage.upload(&mut x, 0, &[1.0, 2.0, 3.0, 4.0]).unwrap();
storage.saxpy_buffer(2.0, &x, &mut y).unwrap();
storage.saxpy_buffer(-0.5, &x, &mut y).unwrap();
let mut result = [0.0; 4];
storage.download(&y, 0, &mut result).unwrap();
assert_eq!(result, [1.5, 3.0, 4.5, 6.0]);
```

Shared correctness protocol checks 129 elements, four consecutive dispatches,
unchanged source, mismatch rejection and budget release. Two CPU tests
and extended software Vulkan smoke added. Stage 4 CI #163 passed all nine
jobs, 74 core tests and 2 FFI tests; Stage 5 is independently unverified.
No hardware speedup measurement, graphics pipeline or GPU tensor matmul yet.

## Matrix Compute (0.6, Stage 6)

MatrixCompute — отдельное расширение BufferBackend: matmul_buffer(shape,
A, B, C), где MatmulShape {m,k,n} задаёт A[m,k] × B[k,n] = C[m,n].
Непрерывные row-major f32; все размеры положительны, длины точные.
C перезаписывается, A/B сохраняются. Проверяются переполнения размеров,
владельцы GPU-буферов, device limits и 16-byte uniform budget.
CPU reference и WGSL kernel (8x8 workgroup, один invocation на элемент C)
работают на постоянных буферах; результат можно передать следующему
kernel без промежуточной передачи на CPU. Синхронное выполнение, без
tiling/shared-memory оптимизаций, SIMD, batching или аппаратных замеров.
Не менять соглашение существующего column-major Mat4: этот API использует
отдельное row-major представление.

Три CPU-теста и расширенный software Vulkan smoke: 9x7 × 7x11,
последующая 9x11 × 11x7, проверка точных малых целочисленных значений,
неизменности входов, размеров и бюджета. Для произвольных f32 возможны
различия округления. На ошибке после dispatch rollback не гарантируется.

```sh
cargo run --release --manifest-path rust-core/adapters/gpu/Cargo.toml --example matrix_benchmark -- --software
```

Benchmark: 128x96 × 96x160, один прогрев, 11 повторов, median wall-clock
upload, kernel (включая submit/wait), download и total отдельно; выделение
основных буферов и сравнение результата вне замера. --smoke: 9x7 × 7x11,
3 повтора. CI сохраняет matrix-benchmark-software-linux CSV. Сравнение CPU
reference и программного wgpu не является сравнением физических CPU/GPU.
Новый Stage 6 CI ещё не подтверждён.

## GPU Graphics Pipeline (0.6, Stage 7)

`oe_gpu::Gpu::render_offscreen` принимает Assets, извлечённый список Draw,
view-projection Mat4, размер и цвет фона. Отдельный graphics.rs и WGSL
flat_render.wgsl реализуют indexed triangle list, column-major MVP,
RGBA8Unorm color attachment, Depth32Float, depth compare Less, без culling.
Результат — RenderedImage с плотно упакованным RGBA и резервом Budget.
Валидация до dispatch: размеры 1..min(4096,device limit), предел числа
Draw/треугольников, наличие mesh/material, конечная MVP, размеры буферов,
бюджет. Текстурированные и полупрозрачные материалы явно отклоняются.
Бюджет учитывает запрошенные байты color/depth/readback (с 256-byte pitch),
выходной массив, vertex/index/uniform и временную упаковку позиций;
не учитывает служебные структуры и память драйвера. Синхронный readback
удаляет padding строк. Pipeline и mesh buffers создаются на кадр;
это reference renderer, не готовый realtime renderer. Нет swapchain,
текстур, света, PBR, теней, blending, persistent mesh cache, Android GPU
integration. Вызов вне UI. Прежний software renderer не меняется.

```sh
cargo run --manifest-path rust-core/adapters/gpu/Cargo.toml --example render_smoke -- --software gpu-scene.ppm
```

CI проверяет цвет центрального пикселя перекрывающихся quad в обоих
порядках Draw, фон, odd-width 129x97, лимиты/бюджет и видимую геометрию
куба. PPM публикуется как gpu-scene-software-linux. Новый код не проверен.

Stage 6 CI #187: 79 core tests, 2 FFI tests, Linux/Windows и ARM64/JNI,
software Vulkan успешно; macOS pending при фиксации. Матрицы 128x96 ×
96x160, 11 repeats: CPU median total 1.587628 ms; llvmpipe 2.674269 ms.
Это software backend, не сравнение физических CPU/GPU.
[CSV artifact](https://github.com/RayZenGreallyzzz/OE/actions/runs/46895148179/artifacts/15612150940).

## GPU Texture & Material Engine (0.6, Stage 8)

Offscreen renderer now supports opaque RGBA8 textures from Assets, position
+ UV vertex attributes, perspective-correct interpolation, clamped nearest
texel lookup with the same coordinate convention as CPU Texture::sample
(round(uv*(size-1)), top-left origin), and integer material tint (channel
product / 255, truncated). A white 1x1 texture represents flat materials.
No sRGB conversion, mipmaps, filtering modes, blending or alpha testing.
Nonopaque material/texture alpha is rejected before allocation. Texture
sizes checked against device limits; logical Budget includes texture bytes
and conservative 256-byte aligned upload staging per draw. Actual driver
allocations may differ. Textures and meshes still created for each draw;
no persistent graphics cache, window or Android GPU surface.

One core test covers immutable Texture getters; render_smoke adds asymmetric
3x2 texture, six exact pixel checks (orientation, nearest lookup, tint),
alpha rejection, budget release and textured cube PPM output. Existing
flat-color/depth checks retained. CI Stage 7 still pending at time of edit;
Stage 8 not yet verified. CPU/GPU floating-point edge coverage can differ.

## Persistent Graphics Resources (0.6, Stage 9)

Gpu::prepare_graphics(assets, draws, limits) builds an immutable owning
GraphicsResources snapshot: one vertex/index pair per distinct mesh ID,
one texture per distinct TextureId (and shared white fallback if needed),
material metadata and a retained graphics pipeline. IDs are scoped to this
snapshot; assets can be changed or dropped after preparation. Rebuild the
snapshot explicitly to reflect changes. No automatic invalidation or eviction.
Preparation checks draw/triangle count, references, alpha, device limits
and budget. Reservations cover resident vertex/index/RGBA bytes; temporary
vertex packing and aligned texture upload are separately reserved and released.
Map/pipeline/driver overhead is not counted. Resource counts and resident_bytes
are available for diagnostics. render_prepared checks owner, dimensions,
references, transforms, draw/triangle limits and per-frame budget. Transforms
and draw order may change; all mesh/material IDs must already be present.
Per-frame uniforms, bind groups, render targets, staging and host readback
are still created. render_offscreen remains a compatibility convenience that
prepares a temporary snapshot. All work synchronous; use a worker thread.

```rust,ignore
let resources = gpu.prepare_graphics(&assets, &draws, limits)?;
let image = gpu.render_prepared(&resources, &draws, vp, 129, 97, [18,24,36,255], limits)?;
// Reuse resources for subsequent frames, with updated Draw transforms.
```

Stage 8 CI #213: Linux/Windows 1.75/stable, ARM64, APK and native adapters
passed; Linux stable 80 core tests; textured smoke passed on llvmpipe.
[Real textured PPM artifact](https://github.com/RayZenGreallyzzz/OE/actions/runs/46897856111/artifacts/15615016681).
Stage 9 extends render_smoke with two materials sharing one texture and mesh,
three repeated frames after dropping CPU assets, transform changes, invalid
IDs, foreign GPU rejection and budget accounting. New CI is unverified.
No measured FPS gain or hardware GPU validation yet. No GPU surface or GLB/PNG
import yet. Resident snapshots are not yet connected to the OERF manager.

## Graphics Performance Benchmark (0.6, Stage 10)

```sh
cargo run --release --manifest-path rust-core/adapters/gpu/Cargo.toml --example graphics_benchmark -- --software
```

36 вращающихся кубов (432 треугольника), 257x193 RGBA8 target,
один mesh и material, общая checkerboard texture 256x256. Два прогрева,
11 парных измерений, порядок temporary/persistent чередуется. --smoke:
4 куба, 129x97, текстура 16x16 и 3 пары. Одинаковые Draw transforms,
камера и backend для обеих политик; точное сравнение RGBA каждого кадра
и checksum вне измерений, проверка видимых пикселей и возврата резервов.
CSV: отдельный initial_persistent_prepare_ns (однократная холодная
подготовка, повторён для контекста, не суммировать по строкам), prepare_ns
(0 для persistent), frame_ns (render_prepared, включая sync/readback),
total_ns (с подготовкой/освобождением temporary snapshot). Время создания
адаптера, Assets, ECS, трансформаций и сравнения результата исключено.
resident_bytes и output_bytes проверены по Budget; retained_between_frames_bytes
показывает логическую память снимка между кадрами (0 для temporary),
не peak, RSS или VRAM. Постоянный снимок остаётся жив при обоих путях,
его резерв и сравниваемый кадр исключаются из дельт; достаточный общий
бюджет 32 MiB. Скрытые кеши драйвера могут влиять на результаты.
CI публикует graphics-benchmark-software-linux CSV. Не измеряет FPS окна,
ввод/вывод дисплея или физический GPU. Не задан порог ускорения.
Stage 9 CI #222: Linux stable 80 core tests, 0 ошибок; GPU regression
ещё выполняется при записи. Stage 10 пока не подтверждён CI.

## Asset Import / PNG (0.6, Stage 11)

Отдельный пакет adapters/import (oe-import, png =0.18.1) сохраняет ядро
без внешних зависимостей. decode_png(bytes, PngLimits, &Budget) возвращает
ImportedImage с RGBA8, шириной/высотой и резервом на срок жизни.
import_png копирует изображение в Assets под заданным TextureId;
при отказе временные резервы освобождаются. Входной буфер принадлежит
хосту. PNG envelope проверяет подпись, IHDR, границы chunk, CRC всех
chunk, IDAT, IEND без хвоста, отвергает APNG. Декодер png проверяет
формат изображения, EXPAND/STRIP_16 нормализуют RGB/RGBA, grayscale,
palette/tRNS и 16-bit до 8-bit. Без цветового управления, gamma/sRGB
конверсии; текст/ICC не декодируются. Alpha сохраняется, но существующий
GPU renderer пока только opaque. Нет файлового I/O/GLB/JPEG и нет
автоматического импорта в OERF. По умолчанию input 16 MiB, dimension
4096, pixels 4 Mi, decoder_bytes 16 MiB; жёсткий предел dimension 16384
соответствует Assets. Логический Budget резервирует decoder allowance,
RGBA output и временный decoded buffer; внутренние лимиты png best-effort,
не гарантия физического RSS. Assets insertion может потребовать второй
RGBA буфер; для общей отчётности передавать тот же Budget.

```sh
cargo test --manifest-path rust-core/adapters/import/Cargo.toml
```

Шесть тестов: RGB/RGBA, grayscale alpha/16-bit, palette transparency,
обрезка/CRC/хвост/APNG, limits/budget, Assets duplicate/capacity.
CI проверяет пакет на desktop stable и ARM64 cross-check. MSRV 1.75
относится к oe-core, не к новому адаптеру. Транзитивные зависимости
пока не зафиксированы lockfile; CI ещё не подтверждён.

Graphics baseline CI #229 (llvmpipe, 11 пар, 36 cubes): median total
3692739 ns temporary vs 1601358 ns persistent (2.306x, ~56.6% reduction),
median prepare 1202077 ns temporary, initial persistent 1702702 ns;
median frame 2505542 vs 1601174 ns. Retained logical bytes 262768,
output 198404 bytes. Identical RGBA pairs, all reservations released.
[CSV](https://github.com/RayZenGreallyzzz/OE/actions/runs/46900022505/artifacts/15612104214).
Не аппаратный GPU benchmark и не FPS окна.

## GLB geometry import (0.6, Stage 12)

Optional oe-import::glb (serde_json =1.0.145) reads one explicitly selected
mesh/primitive from GLB 2.0 bytes, JSON + embedded BIN only. TRIANGLES,
POSITION float32 VEC3, optional TEXCOORD_0 float32 VEC2, packed or strided
vertex views, unsigned 8/16/32-bit indices or generated sequential indices.
Output is local-coordinate Vertex/u32 arrays; import_glb inserts them under
caller-supplied MeshId into Assets. No axis conversion, UV flip or node
transforms. Absent UV becomes zero. Selected geometry only: materials,
images, normals, skinning, animation and other attributes are not imported.
External buffers, sparse/normalized accessors, required extensions,
selected mesh/primitive/accessor/view extensions and morph targets rejected.
Not a full glTF validator; standalone .gltf not supported.

Defaults: input 64 MiB, JSON 1 MiB, 1M vertices, 3M indices, logical JSON
allowance 16 MiB. Checked chunk sizes, declared buffer length, alignment,
stride, accessor ranges, finite floats, index range and triangle count.
Budget covers logical JSON allowance and output arrays; JSON parsing itself
is not hard memory-capped. Host input and allocator overhead excluded.
Assets insertion copies mesh; use common Budget for consistent accounting.
Seven GLB tests include GLB+PNG CPU render. PNG CI #238 passed six tests,
Linux/Windows and ARM64 checks; macOS pending. New GLB code not yet verified.
CI publishes resolved importer Cargo.lock for review and subsequent pinning;
transitive versions not locked in repository yet.

## Imported GPU scene (0.6, Stage 13)

```sh
cargo run --manifest-path rust-core/adapters/gpu/Cargo.toml --example import_scene -- --software --output imported-scene
```

Deterministic diagnostic fixture: model.glb (8 interleaved vertices,
36 u16 indices, 12 triangles, local-coordinate rectangular prism) and
texture.png (2x2 opaque RGBA, asymmetric colors). Example generates these
files, then reads them with byte limits and uses the actual oe-import
APIs, Assets, ECS extraction, CPU Frame and resident GPU snapshot. Output
directory is for generated diagnostics; files of the same name overwritten.
CPU/GPU front views verify four interior texture quadrants and clear pixel;
no claim of exact edge rasterization parity. CPU assets dropped before GPU
render; second frame changes transform, checks visible geometry, all four
colors and memory release. Artifacts: model.glb, texture.png, cpu-front.ppm,
gpu-front.ppm, gpu-rotated.ppm. This is a generated test model, not a
Blender-exported production asset. No full scene/node/material import,
interactive window, or physical GPU verification. oe-import is a dev
dependency of oe-gpu only; its own Cargo.lock from CI #252 committed and
--locked used for standalone tests/ARM64 checks. Cargo resolves GPU example
transitive dependencies under GPU package separately; core remains std-only.
Stage 12 CI #252: 80 core + 13 importer tests passed, Linux/Windows,
ARM64/APK and native adapters successful; macOS queued at review.
Stage 13 code not yet verified in CI.

## Embedded GLB base color (0.6, Stage 14)

`oe_import::glb::import_opaque_primitive` imports one selected primitive,
its simplified base-color material and optional embedded PNG into Assets.
Caller supplies PrimitiveIds (mesh/material/optional texture ID), input
bytes, selected mesh/primitive, GlbLimits, PngLimits and shared Budget.
Default material is white; baseColorFactor is directly quantized to RGBA8.
Only OPAQUE, alpha factor 1 and fully opaque embedded PNG are supported;
baseColorTexture must use TEXCOORD_0 and bufferView image/png in the BIN.
No external URI, JPEG, additional UV set or selected material extensions.
This is an OE base-color approximation, not full glTF PBR: sampler state,
other material channels, lighting and color-space conversion are not used.
Geometry and material metadata are parsed separately; JSON allowance is
reserved for each parse, PNG decoding uses existing limits. Caller input
and parser allocator overhead excluded. Asset insertion copies the payloads.
On ordinary insertion error, newly added entries are rolled back; preexisting
IDs are never overwritten. Use one Budget for unified accounting.
Five additional tests cover embedded PNG, flat/default color, duplicate and
capacity rollback, texture budget failure and invalid/unsupported image or
material. Stage 14 CI not yet verified. Stage 13 source and CI setup were
committed before Stage 14; CI #265 was still running at time of writing.
The standalone importer Cargo.lock blob matches CI #252 artifact byte-for-byte.

## GPU Scene Runtime / reusable frame target (0.6, Stage 15)

`Gpu::create_frame_target(width,height)` creates persistent RGBA8Unorm
color and Depth32Float attachments (8 logical bytes/pixel). The target owns
its reservation, device identity and validity flag; create a new target to
resize. `render_to_target` uses an existing GraphicsResources snapshot,
clears both attachments and synchronously submits/waits, without staging
or host image allocation. Per-draw uniform/bind group creation remains.
`read_target` explicitly allocates readback staging and an owning RGBA
image, removes padded rows and returns it. It can be repeated, and a
failed readback does not consume the frame. Unrendered/foreign targets
are rejected; preflight render errors preserve the previous valid frame,
backend errors invalidate it. No rollback guarantee on device loss.
Compatibility render_prepared uses a temporary target and explicit readback.
The split changes its timing/budget peaks, so do not compare new benchmark
numbers directly against Stage 10 without noting this change.
No window, surface, swapchain, asynchronous presentation or Android GPU yet.

```sh
cargo run --manifest-path rust-core/adapters/gpu/Cargo.toml --example import_scene -- --software --embedded --output embedded-scene
```

The existing example also runs without --embedded (separate GLB and PNG).
Embedded mode generates one GLB with PNG in BIN bufferView and imports the
opaque material through import_opaque_primitive. Both modes verify CPU/GPU
front quadrants and rotated frame, retained targets, repeated readback,
render with only uniform budget available, readback rejection, preserving
prior frame after invalid draw, and reservation release. CI archives both
scene directories, including original fixture files and PPM output.
Stage 13 CI #265 passed software Vulkan scene validation; artifact
15618069907 contains real images. Stage 14 CI #274 Linux stable passed
80 core + 18 importer tests; Windows stable and ARM64 also passed. New
Stage 15 code has not yet been verified by CI. Hardware GPU and Android
runtime validation remain pending.

## Desktop Window Engine (0.6, Stage 16)

Optional adapters/desktop (oe-desktop) uses winit =0.29.15 and wgpu
=0.19.4. The core remains std-only. Gpu::from_adapter shares the existing
compute initialization; SurfacePresenter::new selects a surface-compatible
adapter and returns the corresponding Gpu and presenter. FrameTarget's
RGBA8 color texture now supports TEXTURE_BINDING. A fullscreen triangle
reads it on the GPU and presents to the acquired surface image; no host
readback/upload. The renderer's encoded RGB convention is preserved for
sRGB attachments via shader conversion, not full color management.
Supported surface formats: RGBA8/BGRA8 UNORM or sRGB, FIFO presentation.
Zero extent suspends acquisition; resize reconfigures and recreates frame
targets, keeping meshes/pipeline. Lost/Outdated reconfigures and skips one
frame, Timeout skips, surface OOM returns a terminal error. Device ownership,
frame validity and matching extent checked. The demo uses explicit errors
(panics on fatal setup/render errors), not production device recovery.
Driver swapchain memory is excluded from logical Budget. Frame attachments
are still bounded by device limits and 4096; submission/wait remains
synchronous on the event loop in this desktop diagnostic, not production
UI scheduling. No Android surface or input subsystem yet.

```sh
cargo run --manifest-path rust-core/adapters/desktop/Cargo.toml
# Linux X11 software diagnostic (requires Xvfb and Mesa Vulkan):
xvfb-run -a cargo run --manifest-path rust-core/adapters/desktop/Cargo.toml -- --software --smoke
```

The demo rotates a resident cube and presents it in a native window.
Linux uses X11 (including XWayland), not native Wayland; Windows and macOS
are compile targets. New CI desktop-window matrix checks stable builds,
Linux additionally presents at least four frames and exercises resize and
zero-size suspension under Xvfb. No pixel capture of the window or hardware
GPU validation yet. CI archives the resolved desktop Cargo.lock; direct
new dependency pinned, transitive dependencies not yet locked in repository.
Stage 15 CI #283 passed separate and embedded GLB/PNG scene tests, retained
frame targets, Linux/Windows and ARM64/APK; macOS queued. Stage 16 unverified.

## Android GPU Engine (0.6, Stage 17)

Separate adapters/android-gpu (oe-android-gpu) NativeActivity cdylib uses
winit 0.29.15 android-native-activity + rwh_06, wgpu 0.19.4 Vulkan, and
android_logger 0.14.1 with log. NativeActivity glue owns the entry point;
no Java/Dex or unsafe handle conversion in the adapter. The exported
android_main symbol is the sole exception to the unsafe-code lint (no
unsafe blocks). On Resumed create the window, compatible GPU, surface,
resident textured cube and frame target. On Suspended drop the target,
resources, presenter, device and window before returning to the event loop;
log the logical Budget after release. Focus loss stops scheduled redraw;
physical resize recreates the target; zero extent suspends acquisition.
Time-based rotation, redraw requests spaced ~33 ms, not measured FPS.
Synchronous native event-thread diagnostic; no automatic device-loss
recovery, touch controls, editor integration or production UI scheduling.
Vulkan device/driver and surface support are required. 128 MiB logical
budget excludes swapchain, allocator and driver memory. Android 8+,
ARM64, target SDK 35. Requires Vulkan-capable device with supported limits.
Package game.oe.gpu.smoke is separate from game.oe.smoke and the editor.
CI android-gpu builds with NDK clang/API26, checks AArch64, NativeActivity
entry symbol, ELF LOAD alignment >=16 KiB and no libc++_shared dependency,
then aapt2/zipalign/apksigner debug APK; archives lockfile and APK.
No device/emulator run yet. New dependencies' transitive lockfile pending.

Device verification once a CI APK exists: launch OE GPU Smoke, check
rotating colored cube, rotate screen, Home and reopen repeatedly. With
ADB: `adb logcat -s OE-GPU` should show resumed, presented frames,
resize and released scene (logical bytes=0). Debug key is ephemeral in CI;
upgrades may require uninstalling only game.oe.gpu.smoke first.
Stage 16 CI #300 queued at first inspection; Stage 17 not yet verified.

## Interactive 3D Engine (0.6, Stage 18)

Core input::OrbitInput keeps two active pointer IDs in fixed storage;
Start/Move/End/Cancel use physical positions normalized to the shorter
viewport axis. Drag applies yaw/pitch via normalized quaternion composition.
Two active pointers change object distance by pinch ratio, clamped to
1.6..10; coincident contacts do not zoom. Extra contacts, duplicate starts,
unknown moves and invalid coordinates rejected. No transition jump when
returning from pinch to drag. Idle rotation pauses while touching and
resumes on release, clamping time gaps to 100 ms. cancel_all preserves
rotation/distance; reset restores defaults. No platform dependencies.
FrameMeter uses constant storage and reports successful presentation count,
wall-time rate and mean/max synchronous work time about once per second.
Skipped presentations contribute time but not count; focus/resize resets
measurement. This is submission cadence, not display scanout or GPU timing.
Five core tests exercise drag, pinch, limits, pause gap and telemetry.
Android diagnostic v2 routes winit touch events into OrbitInput, applies
rotation/distance to the demo model, clears stale gestures and meter on
focus loss/resize. View resets if NativeActivity scene is destroyed.
Logcat tag OE-GPU reports present_fps, mean_work_ms, max_work_ms and
logical_bytes. No on-screen FPS HUD yet. Redraw request interval remains
33 ms; no claim of maximum throughput. Same package game.oe.gpu.smoke;
new CI debug signature may require uninstalling v1 before installing v2.

Device QA v1 (CI #318 APK): user confirmed rotating textured cube on
physical Android and supplied portrait/landscape screenshots. Fast rotation
screenshot contains an overlapping transition image; Android compositor
animation versus renderer issue not determined. No device model, logcat,
Home/resume or measured FPS evidence yet. Linux Xvfb CI #318 confirmed four
presented frames, resize and suspension; Windows desktop build passed.
Stage 18 source is new and pending CI/device verification.

## GPU diagnostics HUD (0.6, Stage 19)

Optional HudText encodes two rows of at most sixteen 4x6 glyphs in a
144-byte uniform. No font dependency. SurfacePresenter::present_with_hud
composites the dark panel and diagnostic glyphs during the existing GPU
fullscreen presentation pass; the scene FrameTarget and readback remain
unchanged. The old present API uses a disabled HUD. Both paths reserve
144 transient logical bytes. Android v3 displays FPS (successful present
cadence, not display scanout) and MS (mean synchronous frame work), using
the previous completed measurement interval; placeholders until a report
and after resize/focus reset. The desktop diagnostic presents placeholders
to exercise the shader in its Xvfb smoke. Two HUD encoding tests. No native
UI controls, font system or lighting implementation yet. The overlay uses
physical pixels with scale clamped 1..4 and may clip on tiny windows.
Stage 18 CI not registered at the latest initial inspection; Stage 19
new shader, APK and device verification pending. Do not infer performance
from requested redraw interval. Existing Android v1 remains the only
physically confirmed GPU demo so far.

## Directional lighting (0.6, Stage 20)

Core lighting::DirectionalLight validates and normalizes a world-space
toward-light vector and ambient brightness in [0,1]. brightness provides
a CPU scalar reference for ambient+(1-ambient)*max(dot(N,L),0), not an
integration into the CPU rasterizer. GPU render_to_target_lit accepts
Option<DirectionalLight>; the existing render_to_target/render_prepared
and render_offscreen paths stay unlit. Shader derives a viewer-facing
geometric normal per triangle from world-position derivatives (two-sided
flat shading, no authored vertex normals), with ambient fallback for
degenerate derivatives. Lit models must be finite affine transforms.
Nonuniform scale is handled by deriving the normal after transformation.
Applies brightness directly to encoded RGB after existing texture tint;
not physically linear shading, PBR, shadows, point lights or normal maps.
Per-draw uniform now 160 bytes in both paths (80 previously); import smoke
budget test uses DRAW_UNIFORM_BYTES. Mesh/texture resident sizes unchanged.
Two new core tests and GPU smoke exact front/back quad brightness, lit
textured cube darkening and budget release. CI archives unlit and lit PPM.
Android v4 uses directional lighting on the rotating interactive cube.
Stage 20 has not yet been verified by CI/device.

Stage 18–19 build QA: CI #337 Linux stable 85 core + 18 importer tests,
Linux Xvfb four presented frames/resize/suspension, Windows desktop build,
Android ARM64 GPU APK and native adapters passed; macOS queued. APK v3
0.6-interactive-hud, 8221122 bytes, SHA-256
74bbe32a20f19861578e1ddc66e5d065d2e50b6c4147a20e6876dfd800358c21,
[artifact 15631131567](https://github.com/RayZenGreallyzzz/OE/actions/runs/46923590828/artifacts/15631131567).
v2/v3 signatures verified in CI; archive integrity checked on extraction.
Physical gesture/HUD validation remains pending.

## Physics foundation (0.6, Stage 21)

Dependency-free physics::SphereBody and physics::step integrate ECS
Transform translations with semi-implicit Euler, gravity and one infinite
horizontal static plane. Collision radius is in world units independent of
visual scale. Plane penetration correction and restitution [0,1], low-speed
bounce suppression (default 0.5 units/s), no friction. Use existing FixedStep
with e.g. 10 ms and bounded catch-up; step rejects zero or >100 ms. Body
count limited by caller config (default 1024); temporary pending records
are reserved in Budget and checked before any ECS mutation. Errors leave
positions/velocities unchanged. No angular dynamics, mass, sphere/sphere
collision, broad phase, constraints, CCD, arbitrary colliders or GPU
physics yet. Fixed-step ordering is deterministic for the same input on
the same implementation, not a cross-platform bitwise guarantee. Large
steps may create resting bounce when gravity exceeds the threshold.
Six unit tests and headless physics_smoke (32 spheres, 800 steps) wired
into desktop CI. New code not verified by CI; no new dependencies.
User reported checking Interactive HUD v3; no individual gesture results,
FPS values or logcat provided. Lighting v4 CI/artifact still unavailable
at inspection. Physics is independent of the pending GPU checks.

## Collision engine (0.6, Stage 22)

SphereBody::with_mass adds positive finite mass; existing new defaults to
1.0. physics::step remains floor-only. step_collisions optionally performs
1..8 sequential solver passes after integration, in deterministic ECS slot
order, with a caller-set max_pair_checks (default 32768 across four passes).
The bound n*(n-1)/2*iterations is checked before allocation or mutation.
Each pair uses cheap axis rejection then exact sphere distance, f64
intermediates, inverse-mass-weighted separation and normal impulse;
restitution is min of the two bodies, suppressed below bounce_threshold.
Separating bodies receive no impulse; coincident centers use +X normal.
Floor constraint reapplied after each pass. All proposed states checked
before ECS commit. Report counts pair checks, contact visits (not unique
pairs) and distinct floor-contact bodies. Scratch records use Budget.
No spatial broad phase yet: O(n^2 * iterations), intended for small scenes.
No friction, angular response, static sphere bodies, CCD or guaranteed
stack convergence. Discrete stepping can tunnel at high velocity; numerical
results not promised bitwise identical across architectures.
Six additional unit tests, including elastic momentum/energy, overlap,
coincident centers, pair limit and old API; physics_smoke now also checks
eight independent unequal-mass pairs (16 spheres, 240 checks). CI pending.
Stage 20–21 runs were still absent at inspection; no new APK or measured
physics performance available. Core remains dependency-free.

## Spatial collision engine (0.6, Stage 23)

physics::step_spatial uses sweep-and-prune with f64 sphere AABBs rebuilt
from proposed positions at each iteration. Chooses the longest extent axis,
sorts by minimum endpoint with slot index tie-break, stops scanning when
intervals separate, rejects non-overlapping other axes, then invokes the
existing mass-weighted sphere solver. No candidate list is allocated.
SpatialConfig separately limits total sweep comparisons (including the
terminating comparison) and narrow-phase calls across 1..8 passes.
Budget covers pending records plus one AABB per sphere. Exceeding either
limit aborts without committing any ECS mutation. Original all-pairs and
floor-only APIs remain. Sorting and body traversal are additional work
bounded by body count, not counted as pair checks. Dense scenes remain
quadratic; correction-created contacts may wait until the next pass;
no guarantee of complete resolution in the final pass. Five new unit tests
and a 256-sphere sparse smoke expect 1020 sweep checks and zero narrow-phase
calls over four passes, versus 130560 exhaustive pair calls; these are
algorithmic expected counts, not measured speedup. New CI pending.

Stage 20 initial CI #350 passed all 13 jobs, including macOS, Windows,
Linux software Vulkan directional-light checks and Android GPU build.
APK v4 artifact 15636021155 extracted (8225218 bytes, SHA-256
40007c62bbd74a8ce3ff52ad16ff3427682c6c0c63bf87082f9c5cea710699a8),
archive and APK ZIP integrity checked. Actual 129x97 unlit/lit PPMs from
artifact 15636935063 extracted and decoded. Physical v4 lighting check,
Stage 20 QA extension and Stage 21–23 CI remain pending.

## Physics playground (0.6, Stage 24)

Shared playground::Playground builds 12 spheres with three colors, varying
radii/masses, and a visual floor. UV sphere mesh is fixed at 273 vertices,
440 triangles; all spheres share one resident mesh. The world uses the
spatial solver, 10 ms steps, at most eight steps per frame and four solver
passes (264 sweep/narrow checks each per step). Every 700 successful steps
restarts the demo; the physical ground is infinite, visual floor finite.
No side walls or user forces. Scene state is independent of the renderer.
Android v5 starts in physics mode, drag orbits camera, pinch changes camera
distance; tap FPS panel to switch to the existing lit cube and back.
Switch/focus/resize resets gesture and fixed-step accumulator; scene
recreated after suspension. Physics pauses while cube mode is active.
Logcat prints physics work/contact counts and existing FPS/work metrics.
The three core tests check sphere mesh, simulation/restart and catch-up.
GPU physics_scene smoke uses the same scene and archives initial and
post-200-step frames, checks actual visible color and changes, collision
counts and logical budget release. New code/CI/APK not confirmed. Earlier
Stage 20 initial CI passed; Stage 21–23 runs not available at inspection.

## Physics interaction (0.6, Stage 25)

picking::Ray builds a normalized world-space ray from a centered perspective
camera and top-left physical pixel coordinates, rejecting invalid/off-axis
projections. Analytic sphere intersections use f64 intermediates and a
caller-provided distance bound. Playground::pick selects the nearest sphere
(up to 100 world units), with visible floor occlusion for cameras above
its surface; no GPU readback, mesh-exact picking or general collision query.
SphereBody::apply_impulse applies J/m to velocity only and rejects nonfinite
or overflowing results without mutation. The demo kick uses an upward
impulse plus horizontal ray direction, rejecting kicks above speed 8.
TapTracker distinguishes a short single-contact tap (<=300 ms, travel
within 1.5% of shorter viewport dimension from the start) from drag/hold;
cancel on another pointer, focus loss, resize or rejected pointer event.
Android v6 uses the last successfully presented physics camera; invalidates
picking if presentation skipped or scene changes. Tap a visible sphere to
kick it; drag/pinch still controls the camera. HUD tap switches scenes.
Five new unit tests cover rays, hit/miss, impulse mass and overflow, nearest
sphere/velocity-only kick, tap vs drag/hold. New code not verified. Stage
21–24 CI still unavailable at initial inspection, no v5/v6 APK confirmed.

## Universal digital actions (0.6, Stage 26)

Core actions::Actions maps device-scoped Control IDs to ActionIds using
immutable sorted bindings and bounded storage, reserved in Budget. One
control may drive several actions; multiple controls may hold one action.
ActionState exposes held, pressed, released; duplicate state updates are
idempotent. begin_frame clears edges only; a short pulse can set both
edges in one interval. release_device/release_all clear held controls;
focus loss discards pending desktop commands. No allocations on update.
Action mapping is digital only; analog axes, configurable bindings, actual
controller adapter and agent authorization/injection are not implemented.
Desktop cube binds physical Space/P to pause/resume, R to reset rotation;
key repeat ignored, focus loss releases controls. Four core unit tests.
New code and keyboard interaction not yet CI/device verified.

Stage 21–24 QA: CI #380 (46942852373), all 13 jobs successful, Linux
stable 107 core + 18 importer tests. Physics smoke: 32 spheres/800 steps,
20739 floor-contact visits; eight elastic pairs/240 checks; sparse 256
spheres/1020 sweep comparisons/zero narrow-phase calls. GPU software Vulkan
physics scene: 12 spheres, 200 steps, 529 floor contacts, 102 sphere contact
visits, two 320x240 frames. APK v5 from artifact 15638184166, extracted
8315330 bytes, SHA-256 983d36b9db08ac250bb73615cd67064b9a400dd523f377b8961ff7c5a78af098;
archive and APK ZIP integrity checked, ARM64 library path confirmed.
Frame artifact 15639798669 decoded. Physical v5 test and Stage 25/26 CI pending.

## Asynchronous task runtime (Stage 27)

TaskRuntime<T> borrows an existing ResourceController and maintains a fixed
number of in-flight and completed-but-undelivered tasks. Local monotonic IDs,
priority dispatch, cooperative deadline/cancellation, bounded round-robin
poll(max_scan,max_results) and host-thread completion callbacks. No waiting
for worker results or allocating a completion list in poll. Callback cost
is caller-controlled. Cancel suppresses undelivered success; slot stays
occupied until completion. Dropping the group requests cancellation without
joining workers; controller shutdown still drains and can block. Budget
accounts for slot storage, declared work and result bytes; TaskValue retains
result reservation until dropped. Actual heap size not enforced, callers
must separately account for cloned/extracted allocations. Not a Future
executor or async GPU scheduler. Six tests and task_runtime_smoke (eight
jobs, seven valid ECS updates, one stale generational handle rejected) wired
into desktop CI. New Stage 27 tests not yet verified.

Stage 25–26 CI #394 (46950430894): eleven successful jobs, two macOS core
jobs queued. Linux stable 116 core + 18 importer tests; native adapters,
Android GPU and desktop builds successful. Android v6 APK from artifact
15643780885, 8323522 bytes, SHA-256
9f07ff4dde79bbb6f9b19b359b7cf85ec87910cfafc73d610b857cc7b7c6d0bf.
Archive and APK ZIP integrity, ELF AArch64 confirmed after extraction;
CI v2/v3 signatures verified. Physical v6 interaction remains pending.
